//! Client-only Fluent catalogs. IDs/arguments are stable; gameplay/save data is never translated.
use bevy::{prelude::*, text::FontSource};
use fluent_bundle::{FluentArgs, FluentResource, FluentValue, concurrent::FluentBundle};
use fluent_syntax::ast;
use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
    sync::Mutex,
};
use unic_langid::LanguageIdentifier;
const MANIFEST: &str = include_str!("../assets/locales/manifest.json");
const EN_UI: &str = include_str!("../assets/locales/en-US/ui.ftl");
const ZH_UI: &str = include_str!("../assets/locales/zh-CN/ui.ftl");
const EN_VITALS: &str = include_str!("../assets/locales/en-US/vitals.ftl");
const ZH_VITALS: &str = include_str!("../assets/locales/zh-CN/vitals.ftl");
const EN_ITEMS: &str = include_str!("../assets/locales/en-US/items.ftl");
const ZH_ITEMS: &str = include_str!("../assets/locales/zh-CN/items.ftl");
type Schema = BTreeMap<String, BTreeSet<String>>;
struct Catalog {
    bundle: FluentBundle<FluentResource>,
    schema: Schema,
}
fn inline(e: &ast::InlineExpression<&str>, out: &mut BTreeSet<String>) {
    match e {
        ast::InlineExpression::VariableReference { id } => {
            out.insert(id.name.to_owned());
        }
        ast::InlineExpression::Placeable { expression } => expression_vars(expression, out),
        ast::InlineExpression::FunctionReference { arguments, .. } => {
            arguments_vars(arguments, out)
        }
        ast::InlineExpression::TermReference {
            arguments: Some(arguments),
            ..
        } => arguments_vars(arguments, out),
        _ => {}
    }
}
fn arguments_vars(a: &ast::CallArguments<&str>, out: &mut BTreeSet<String>) {
    for e in &a.positional {
        inline(e, out);
    }
    for a in &a.named {
        inline(&a.value, out);
    }
}
fn pattern_vars(p: &ast::Pattern<&str>, out: &mut BTreeSet<String>) {
    for e in &p.elements {
        if let ast::PatternElement::Placeable { expression } = e {
            expression_vars(expression, out);
        }
    }
}
fn expression_vars(e: &ast::Expression<&str>, out: &mut BTreeSet<String>) {
    match e {
        ast::Expression::Inline(e) => inline(e, out),
        ast::Expression::Select { selector, variants } => {
            inline(selector, out);
            for v in variants {
                pattern_vars(&v.value, out);
            }
        }
    }
}
fn catalog(locale: &str, resources: &[&str]) -> Result<Catalog, String> {
    let id: LanguageIdentifier = locale
        .parse()
        .map_err(|e| format!("Invalid locale {locale}: {e}"))?;
    let mut bundle = FluentBundle::new_concurrent(vec![id]);
    let mut schema = Schema::new();
    for source in resources {
        let resource = FluentResource::try_new((*source).to_owned())
            .map_err(|(_, e)| format!("Invalid {locale} Fluent resource: {e:?}"))?;
        for entry in resource.entries() {
            if let ast::Entry::Message(message) = entry {
                let mut args = BTreeSet::new();
                if let Some(value) = &message.value {
                    pattern_vars(value, &mut args);
                }
                for a in &message.attributes {
                    pattern_vars(&a.value, &mut args);
                }
                if schema.insert(message.id.name.to_owned(), args).is_some() {
                    return Err(format!("Duplicate {locale} message: {}", message.id.name));
                }
            }
        }
        bundle
            .add_resource(resource)
            .map_err(|e| format!("Duplicate {locale} Fluent resource: {e:?}"))?;
    }
    Ok(Catalog { bundle, schema })
}
fn resolve(requested: &str) -> Result<&'static str, String> {
    let id: LanguageIdentifier = requested
        .parse()
        .map_err(|e| format!("Invalid locale: {e}"))?;
    if id.language == "en" {
        return Ok("en-US");
    }
    if id.language == "zh"
        && id.script.as_ref().is_none_or(|s| *s != "Hant")
        && id
            .region
            .as_ref()
            .is_none_or(|r| *r != "TW" && *r != "HK" && *r != "MO")
    {
        return Ok("zh-CN");
    }
    Ok("en-US")
}
#[derive(Resource)]
pub struct I18n {
    current: &'static str,
    requested: String,
    catalogs: BTreeMap<&'static str, Catalog>,
    warnings: Mutex<BTreeSet<String>>,
    preference: Option<PathBuf>,
    fonts: BTreeMap<String, String>,
}
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Preferences {
    version: u32,
    locale: String,
}
impl I18n {
    pub fn mode_name(&self, mode: crate::world_rules::Mode) -> String {
        self.text(&format!("ui-mode-{}", mode.name().to_ascii_lowercase()))
    }
    pub fn mode_description(&self, mode: crate::world_rules::Mode) -> String {
        self.text(&format!(
            "ui-mode-{}-description",
            mode.name().to_ascii_lowercase()
        ))
    }
    pub fn new(requested: Option<&str>, preference: Option<&Path>) -> Result<Self, String> {
        let saved = preference
            .and_then(|p| std::fs::read(p).ok())
            .and_then(|b| serde_json::from_slice::<Preferences>(&b).ok())
            .filter(|p| p.version == 1 && resolve(&p.locale).is_ok());
        let requested = requested
            .or_else(|| saved.as_ref().map(|p| p.locale.as_str()))
            .unwrap_or("en-US");
        let current = resolve(requested)?;
        let catalogs = BTreeMap::from([
            ("en-US", catalog("en-US", &[EN_UI, EN_ITEMS, EN_VITALS])?),
            ("zh-CN", catalog("zh-CN", &[ZH_UI, ZH_ITEMS, ZH_VITALS])?),
        ]);
        let manifest: serde_json::Value =
            serde_json::from_str(MANIFEST).map_err(|e| e.to_string())?;
        if manifest["schema_version"] != 1 || manifest["source_locale"] != "en-US" {
            return Err("Unsupported localization manifest".into());
        }
        let mut fonts = BTreeMap::new();
        for locale in manifest["locales"].as_array().ok_or("Missing locales")? {
            let id = locale["id"].as_str().ok_or("Missing locale ID")?;
            let font = locale["unicode_font"]
                .as_str()
                .ok_or("Missing locale font")?;
            if !catalogs.contains_key(id) || fonts.insert(id.to_owned(), font.to_owned()).is_some()
            {
                return Err(format!("Unregistered or duplicate locale: {id}"));
            }
        }
        if fonts.len() != catalogs.len() {
            return Err("Locale manifest/catalog registry mismatch".into());
        }
        let reference = &catalogs["en-US"].schema;
        for (key, args) in reference.iter().filter(|(k, _)| k.starts_with("ui-")) {
            if catalogs["zh-CN"].schema.get(key) != Some(args) {
                return Err(format!(
                    "Missing or inconsistent zh-CN UI message arguments: {key}"
                ));
            }
        }
        for (key, args) in &catalogs["zh-CN"].schema {
            if reference.get(key) != Some(args) {
                return Err(format!("Unknown or inconsistent zh-CN message: {key}"));
            }
        }
        Ok(Self {
            current,
            requested: requested.to_owned(),
            catalogs,
            warnings: Mutex::new(BTreeSet::new()),
            preference: preference.map(Path::to_owned),
            fonts,
        })
    }
    pub fn code(&self) -> &str {
        self.current
    }
    pub fn unicode_font(&self) -> &str {
        &self.fonts[self.current]
    }
    fn warn_once(&self, key: &str, error: &str) {
        if self
            .warnings
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .insert(key.to_owned())
        {
            warn!("Localization {key}: {error}");
        }
    }
    fn in_catalog(
        &self,
        locale: &str,
        key: &str,
        args: Option<&FluentArgs>,
    ) -> Option<Result<String, String>> {
        let bundle = &self.catalogs[locale].bundle;
        let msg = bundle.get_message(key)?;
        let pattern = msg.value()?;
        let mut errors = Vec::new();
        let value = bundle
            .format_pattern(pattern, args, &mut errors)
            .into_owned();
        Some(if errors.is_empty() {
            Ok(value)
        } else {
            Err(format!("{errors:?}"))
        })
    }
    pub fn try_format(&self, key: &str, args: Option<&FluentArgs>) -> Option<String> {
        for locale in [self.current, "en-US"] {
            match self.in_catalog(locale, key, args) {
                Some(Ok(value)) => return Some(value),
                Some(Err(error)) => self.warn_once(key, &error),
                None => {}
            }
            if locale == "en-US" {
                break;
            }
        }
        None
    }
    pub fn text(&self, key: &str) -> String {
        self.format(key, None)
    }
    pub fn format(&self, key: &str, args: Option<&FluentArgs>) -> String {
        self.try_format(key, args).unwrap_or_else(|| {
            self.warn_once(
                key,
                "missing message or formatting error in the fallback chain",
            );
            format!("[{key}]")
        })
    }
    pub fn item_name(&self, value: u32, fallback: &str) -> String {
        let unlit = value & !0x3c00;
        // Many nondurable blocks reuse the nominal damage bits for paint or variants.
        let canonical = if matches!(unlit & 1023, 191 | 200 | 212) {
            // Original weapon display names are independent of loading, draw,
            // hammer, wear and unused data. Keep one stable translation identity.
            unlit & 1023
        } else if crate::item_damage::properties(unlit).durability >= 0 {
            crate::item_damage::set(unlit, 0)
        } else {
            unlit
        };
        self.try_format(&format!("item-v-{canonical}"), None)
            .unwrap_or_else(|| fallback.to_owned())
    }
    pub fn cycle(&mut self) -> Result<(), String> {
        let next = if self.current == "en-US" {
            "zh-CN"
        } else {
            "en-US"
        };
        if let Some(path) = &self.preference {
            crate::save::write_atomic(
                path,
                &Preferences {
                    version: 1,
                    locale: next.to_owned(),
                },
            )?;
        }
        self.current = next;
        self.requested = next.to_owned();
        Ok(())
    }
}
#[derive(Component)]
pub struct Localized(pub &'static str);
type Labels<'w, 's> = Query<
    'w,
    's,
    (
        Ref<'static, Localized>,
        Option<&'static mut crate::bitmap_ui::BitmapText>,
        Option<&'static mut Text>,
    ),
>;
pub fn labels(i18n: Res<I18n>, mut labels: Labels) {
    for (key, bitmap, text) in &mut labels {
        if !i18n.is_changed() && !key.is_changed() {
            continue;
        }
        let value = i18n.text(key.0);
        if let Some(mut bitmap) = bitmap
            && bitmap.value != value
        {
            bitmap.value = value.clone();
        }
        if let Some(mut text) = text
            && text.0 != value
        {
            text.0 = value;
        }
    }
}
#[derive(Component)]
pub struct UnicodeFallback(FontSource);
type NativeLabels<'w, 's> = Query<
    'w,
    's,
    (
        Entity,
        Option<&'static Text>,
        Option<&'static bevy::text::EditableText>,
        &'static mut TextFont,
        Option<&'static UnicodeFallback>,
        Has<crate::native_fonts::Managed>,
    ),
    (
        Or<(
            Changed<Text>,
            Changed<bevy::text::EditableText>,
            Changed<TextFont>,
        )>,
        Or<(With<Text>, With<bevy::text::EditableText>)>,
        Without<crate::bitmap_ui::GlyphNode>,
    ),
>;
pub fn unicode_text(
    i18n: Res<I18n>,
    assets: Res<AssetServer>,
    native: Option<Res<crate::native_fonts::Fonts>>,
    mut text: NativeLabels,
    mut commands: Commands,
) {
    for (entity, text, editable, mut font, marker, managed) in &mut text {
        let editable_value = editable.map(|t| t.value().to_string());
        let value = text
            .map(|t| t.0.as_str())
            .or(editable_value.as_deref())
            .unwrap_or("");
        if let Some(native) = native.as_ref()
            && (managed
                || font.font == FontSource::default()
                || marker.is_some_and(|m| m.0 == FontSource::default()))
        {
            let size = match font.font_size {
                FontSize::Px(size) => size,
                _ => 24.,
            };
            let original = native.source(size);
            let source = if needs_unicode(value) {
                FontSource::List(vec![
                    original,
                    assets.load::<Font>(i18n.unicode_font().to_owned()).into(),
                ])
            } else {
                original
            };
            if font.font != source {
                font.font = source;
            }
            if !managed {
                commands.entity(entity).insert(crate::native_fonts::Managed);
            }
            if marker.is_some() {
                commands.entity(entity).remove::<UnicodeFallback>();
            }
            continue;
        }
        if needs_unicode(value) {
            if marker.is_none() {
                commands
                    .entity(entity)
                    .insert(UnicodeFallback(font.font.clone()));
            }
            let source = assets.load::<Font>(i18n.unicode_font().to_owned()).into();
            if font.font != source {
                font.font = source;
            }
        } else if let Some(marker) = marker {
            font.font = marker.0.clone();
            commands.entity(entity).remove::<UnicodeFallback>();
        }
    }
}
pub fn needs_unicode(text: &str) -> bool {
    text.chars().any(|c| {
        !c.is_ascii()
            && !matches!(
                c,
                '\u{a0}' | '\u{200b}' | '\u{2066}' | '\u{2067}' | '\u{2068}' | '\u{2069}'
            )
    })
}
pub fn without_isolation(text: &str) -> String {
    text.chars()
        .filter(|c| !matches!(c, '\u{2066}' | '\u{2067}' | '\u{2068}' | '\u{2069}'))
        .collect()
}
pub fn verify() -> Result<serde_json::Value, String> {
    let i = I18n::new(Some("zh-Hans-CN"), None)?;
    let mut differences = Vec::new();
    for code in ["zh", "zh-CN", "zh-Hans", "zh-SG"] {
        if resolve(code)? != "zh-CN" {
            differences.push(format!("Locale resolution: {code}"));
        }
    }
    for code in ["en", "en-GB", "fr-FR", "zh-Hant-TW"] {
        if resolve(code)? != "en-US" {
            differences.push(format!("Locale fallback: {code}"));
        }
    }
    let english = I18n::new(Some("en-US"), None)?;
    let mut args = FluentArgs::new();
    args.set("count", FluentValue::from(1));
    if without_isolation(&english.format("ui-item-count", Some(&args))) != "1 item" {
        differences.push("English singular".into());
    }
    args.set("count", FluentValue::from(2));
    if without_isolation(&english.format("ui-item-count", Some(&args))) != "2 items" {
        differences.push("English plural".into());
    }
    if without_isolation(&i.format("ui-item-count", Some(&args))) != "2 个物品" {
        differences.push("Chinese numeric arguments".into());
    }
    for entry in &crate::creative::catalog().entries {
        if english.item_name(entry.value, &entry.name) != entry.name {
            differences.push(format!("Source item name changed: {}", entry.value));
        }
    }
    let untranslated = crate::creative::catalog()
        .entries
        .iter()
        .find(|e| {
            !i.catalogs["zh-CN"]
                .schema
                .contains_key(&format!("item-v-{}", e.value))
        })
        .ok_or("Fallback verification requires an untranslated source item")?;
    if i.text("item-v-27") != "工作台"
        || i.item_name(untranslated.value, "WRONG FALLBACK") != untranslated.name
    {
        differences.push("Message fallback".into());
    }
    if english.item_name(crate::item_damage::set(37, 10) | 0x3c00, "wrong") != "Iron Axe" {
        differences.push("Damaged/lit item identity".into());
    }
    if catalog("en-US", &["a = one\na = two"]).is_ok() || catalog("en-US", &["a = {"]).is_ok() {
        differences.push("Invalid resource accepted".into());
    }
    let r = serde_json::json!({"catalogs":2,"required_ui_keys":english.catalogs["en-US"].schema.keys().filter(|k|k.starts_with("ui-")).count(),"source_item_keys":english.catalogs["en-US"].schema.keys().filter(|k|k.starts_with("item-")).count(),"chinese_item_keys":i.catalogs["zh-CN"].schema.keys().filter(|k|k.starts_with("item-")).count(),"requested":i.requested,"resolved":i.current,"differences":differences});
    crate::save::write_bytes_atomic(
        std::path::Path::new("validation/i18n-catalog-report.json"),
        serde_json::to_string_pretty(&r)
            .map_err(|error| error.to_string())?
            .as_bytes(),
    )?;
    Ok(r)
}
#[cfg(test)]
mod tests {
    #[test]
    fn localization_warning_deduplication_survives_a_poisoned_reporter() {
        let locale = super::I18n::new(Some("en-US"), None).unwrap();
        assert!(
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                let _guard = locale.warnings.lock().unwrap();
                panic!("injected diagnostic panic");
            }))
            .is_err()
        );
        locale.warn_once("probe-key", "diagnostic");
        locale.warn_once("probe-key", "diagnostic");
        let warnings = locale.warnings.lock().unwrap_err().into_inner();
        assert_eq!(warnings.len(), 1);
        assert!(warnings.contains("probe-key"));
    }
    #[test]
    fn catalog_arguments_fallback_plural_and_source_identity() {
        let r = super::verify().unwrap();
        assert_eq!(r["differences"], serde_json::json!([]), "{r}");
    }
    #[test]
    fn locale_preferences_are_separate_and_atomic() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("client-settings.json");
        let mut i = super::I18n::new(Some("en-US"), Some(&p)).unwrap();
        i.cycle().unwrap();
        assert_eq!(super::I18n::new(None, Some(&p)).unwrap().code(), "zh-CN");
        assert_eq!(
            super::I18n::new(Some("en-US"), Some(&p)).unwrap().code(),
            "en-US"
        );
        assert_eq!(super::I18n::new(None, Some(&p)).unwrap().code(), "zh-CN");
        for corrupt in [
            "broken",
            r#"{"version":2,"locale":"zh-CN"}"#,
            r#"{"version":1,"locale":"!invalid"}"#,
        ] {
            std::fs::write(&p, corrupt).unwrap();
            assert_eq!(super::I18n::new(None, Some(&p)).unwrap().code(), "en-US");
        }
        let mut unwritable = super::I18n::new(Some("en-US"), Some(dir.path())).unwrap();
        assert!(unwritable.cycle().is_err());
        assert_eq!(unwritable.code(), "en-US");
    }
}

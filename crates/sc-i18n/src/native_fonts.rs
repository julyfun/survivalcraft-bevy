use bevy::{prelude::*, text::FontSource};

pub const PERICLES: &str = "fonts/Pericles/Pericles-W03-Regular-v2.ttf";

#[derive(Resource)]
pub struct Fonts(pub FontSource);

pub fn set_text(text: &mut Mut<'_, Text>, value: &str) {
    if text.0 != value {
        value.clone_into(&mut text.0);
    }
}

pub fn setup(
    mut commands: Commands,
    assets: Res<AssetServer>,
    locale: Res<crate::i18n::I18n>,
) {
    commands.insert_resource(Fonts(FontSource::list([
        assets.load::<Font>(PERICLES),
        assets.load::<Font>(locale.unicode_font().to_owned()),
    ])));
}

pub fn apply(fonts: Res<Fonts>, mut labels: Query<&mut TextFont, Changed<TextFont>>) {
    for mut font in &mut labels {
        if font.font == FontSource::default() {
            font.font = fonts.0.clone();
        }
    }
}

pub fn asset<'a>(source: &'a FontSource, path: &str) -> Option<&'a Handle<Font>> {
    match source {
        FontSource::Handle(handle)
            if handle
                .path()
                .is_some_and(|p| p.path() == std::path::Path::new(path)) =>
        {
            Some(handle)
        }
        FontSource::List(list) => list.iter().find_map(|s| asset(s, path)),
        _ => None,
    }
}

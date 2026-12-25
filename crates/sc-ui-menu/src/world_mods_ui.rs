//! Per-world mod selection (for new local worlds) and read-only lock inspection
//! (for existing local worlds and remote servers).
use super::*;
use crate::client_options::state_key;
use sc_world::mods::{ModKind, SavedModStatus};
use std::collections::BTreeMap;

const MUTED_COLOR: Color = Color::srgb_u8(160, 160, 160);
const READY_COLOR: Color = Color::srgb_u8(130, 210, 130);
const WARN_COLOR: Color = Color::srgb(1., 0.35, 0.35);

fn toolbar(p: &mut ChildSpawnerCommands) {
    p.spawn(Node {
        width: percent(100.),
        flex_shrink: 0.,
        justify_content: JustifyContent::FlexEnd,
        column_gap: px(12.),
        padding: UiRect::bottom(px(8.)),
        ..default()
    })
    .with_children(|p| {
        if cfg!(any(target_os = "windows", target_os = "macos", target_os = "linux")) {
            crate::mod_button(p, Action::OpenWorldModsFolder, "ui-mods-open-folder", 180., 48., true)
                .observe(activate);
        }
        crate::mod_button(p, Action::RefreshWorldMods, "ui-mods-refresh", 140., 48., true)
            .observe(activate);
    });
}

pub(super) fn draw(
    p: &mut ChildSpawnerCommands,
    browser: &Browser,
    locale: &I18n,
    scroll: (MenuScroll, ScrollPosition),
) {
    p.spawn((frontend::list_panel(), scroll))
        .with_children(|p| {
            p.spawn(Node {
                width: percent(100.),
                flex_grow: 1.,
                flex_shrink: 0.,
                padding: UiRect::all(px(16.)),
                flex_direction: FlexDirection::Column,
                row_gap: px(8.),
                ..default()
            })
            .with_children(|p| {
                if browser.is_web_local_world() {
                    list_hint(p, "ui-mods-web-unsupported");
                    return;
                }
                if browser.can_edit_world_mods() {
                    toolbar(p);
                    p.spawn((
                        text(&locale.text("ui-world-mods-new-hint"), 18.),
                        TextColor(MUTED_COLOR),
                    ));
                    let available: BTreeMap<_, _> = browser
                        .local_mods
                        .installed
                        .iter()
                        .filter(|m| m.manifest.kind == ModKind::ServerClient)
                        .map(|m| (m.manifest.id.clone(), m.manifest.clone()))
                        .collect();
                    let mut count = 0usize;
                    for info in &browser.local_mods.installed {
                        if info.manifest.kind != ModKind::ServerClient {
                            continue;
                        }
                        count += 1;
                        let missing =
                            sc_world::mods::missing_dependencies(&info.manifest.id, &available);
                        let enabled = browser.new_world_mods.contains(&info.manifest.id);
                        let title = format!("{}  v{}", info.manifest.id, info.manifest.version);
                        let (subtitle, color) = if !missing.is_empty() {
                            let mut args = fluent_bundle::FluentArgs::new();
                            args.set("deps", missing.join(", "));
                            (
                                locale.format("ui-world-mods-missing-deps", Some(&args)),
                                WARN_COLOR,
                            )
                        } else {
                            (crate::format_mod_meta(info, locale), MUTED_COLOR)
                        };
                        let id = info.manifest.id.clone();
                        crate::mod_list_row(p, &title, &subtitle, color, |p| {
                            crate::mod_button(
                                p,
                                (Action::ToggleWorldMod, crate::ModId(id)),
                                state_key(enabled),
                                180.,
                                52.,
                                missing.is_empty() || enabled,
                            )
                            .observe(activate);
                        });
                    }
                    if count == 0 {
                        list_hint(p, "ui-mods-server-empty");
                    }
                    if !browser.local_mods.broken.is_empty() {
                        crate::mod_section_header(p, "ui-mods-broken-group", WARN_COLOR);
                        for broken in &browser.local_mods.broken {
                            crate::mod_list_row(p, &broken.dir_name, &broken.error, WARN_COLOR, |_| {});
                        }
                    }
                } else if let Some(draft) = &browser.properties {
                    toolbar(p);
                    p.spawn((
                        text(&locale.text("ui-world-mods-locked-hint"), 18.),
                        TextColor(MUTED_COLOR),
                    ));
                    if draft.mods.is_empty() {
                        list_hint(p, "ui-world-mods-vanilla");
                    } else {
                        for saved in &draft.mods {
                            let title = format!(
                                "{}  v{}  [{}]",
                                saved.id,
                                saved.version,
                                crate::short_hash(&saved.hash)
                            );
                            let (status, color) = match sc_world::mods::diagnose_saved_mod(
                                &browser.local_mods,
                                saved,
                            ) {
                                SavedModStatus::Ready => {
                                    (locale.text("ui-world-mods-status-ready"), READY_COLOR)
                                }
                                SavedModStatus::Missing => {
                                    (locale.text("ui-world-mods-status-missing"), WARN_COLOR)
                                }
                                SavedModStatus::Mismatch {
                                    found_version,
                                    found_hash,
                                } => {
                                    let mut args = fluent_bundle::FluentArgs::new();
                                    args.set("version", found_version);
                                    args.set("hash", crate::short_hash(&found_hash).to_owned());
                                    (
                                        locale.format(
                                            "ui-world-mods-status-mismatch",
                                            Some(&args),
                                        ),
                                        WARN_COLOR,
                                    )
                                }
                                SavedModStatus::Invalid(error) => {
                                    let mut args = fluent_bundle::FluentArgs::new();
                                    args.set("error", error);
                                    (
                                        locale.format(
                                            "ui-world-mods-status-invalid",
                                            Some(&args),
                                        ),
                                        WARN_COLOR,
                                    )
                                }
                            };
                            crate::mod_list_row(p, &title, &status, color, |_| {});
                        }
                    }
                } else if let Some(world) = browser.server_world() {
                    p.spawn((
                        text(&locale.text("ui-world-mods-remote-hint"), 18.),
                        TextColor(MUTED_COLOR),
                    ));
                    if world.mods.is_empty() {
                        list_hint(p, "ui-world-mods-vanilla");
                    } else {
                        for summary in &world.mods {
                            let title = format!("{}  v{}", summary.id, summary.version);
                            let cached = browser
                                .remote_mod_cached
                                .get(&summary.content_hash)
                                .copied()
                                .unwrap_or(false);
                            let state = locale.text(if cached {
                                "ui-world-mods-status-cached"
                            } else {
                                "ui-world-mods-status-download"
                            });
                            let subtitle = format!(
                                "{} · [{}] · {state}",
                                format_size(summary.size_bytes, 3),
                                crate::short_hash(&summary.content_hash)
                            );
                            crate::mod_list_row(
                                p,
                                &title,
                                &subtitle,
                                if cached { READY_COLOR } else { MUTED_COLOR },
                                |_| {},
                            );
                        }
                    }
                } else {
                    list_hint(p, "ui-option-mods-unavailable");
                }
            });
        });
    if !browser.error.is_empty() {
        let message = if browser.error == "ui-mods-open-unsupported" {
            locale.text(&browser.error)
        } else {
            browser.error.clone()
        };
        p.spawn((
            text(&message, 18.),
            TextColor(WARN_COLOR),
            Node {
                min_height: Val::Px(24.),
                ..default()
            },
        ));
    }
}

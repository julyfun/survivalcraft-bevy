//! Workspace crate `sc-ui-menu`.
#![allow(dead_code, reason = "Workspace crate exposes shared items to downstream crates")]

pub mod bestiary_ui;
pub mod client_options;
mod encyclopedia_ui;
pub mod help_ui;
mod option_rows;
pub mod recipaedia_ui;
pub mod server_directory;
#[cfg(all(target_arch = "wasm32", feature = "web-preview"))]
pub mod web_multiplayer;
pub mod world_menu;

pub(crate) fn tab_bar<A: bevy::prelude::Bundle>(
    p: &mut bevy::ecs::hierarchy::ChildSpawnerCommands,
    tabs: impl IntoIterator<Item = (&'static str, A, bool)>,
    mut on_spawn: impl FnMut(bevy::ecs::system::EntityCommands),
) {
    use bevy::prelude::*;
    use sc_ui_hud::ui::frontend::{self, ButtonStyle};
    p.spawn(Node {
        width: Val::Percent(100.),
        flex_shrink: 0.,
        justify_content: JustifyContent::Center,
        flex_wrap: FlexWrap::Wrap,
        column_gap: Val::Px(10.),
        row_gap: Val::Px(8.),
        ..default()
    })
    .with_children(|p| {
        for (label_key, action, active) in tabs {
            let style = if active {
                ButtonStyle::Warm
            } else {
                ButtonStyle::Neutral
            };
            let mut button = p.spawn((
                bevy::ui_widgets::Button,
                action,
                bevy::input_focus::tab_navigation::TabIndex(0),
                frontend::button(156., 54., style),
            ));
            button.with_children(|p| frontend::label(p, label_key, 22.));
            on_spawn(button);
        }
    });
}

pub(crate) fn short_hash(hash: &str) -> &str {
    hash.get(..8).unwrap_or(hash)
}

pub(crate) fn available_server_mods(
    inventory: &sc_world::mods::LocalModInventory,
) -> std::collections::BTreeMap<String, sc_world::mods::ModManifest> {
    inventory
        .installed
        .iter()
        .filter(|m| m.manifest.kind == sc_world::mods::ModKind::ServerClient)
        .map(|m| (m.manifest.id.clone(), m.manifest.clone()))
        .collect()
}

pub(crate) fn mod_error_text(error: &str, locale: &sc_i18n::i18n::I18n) -> String {
    if error == "ui-mods-open-unsupported" {
        locale.text(error)
    } else {
        error.to_owned()
    }
}

#[derive(bevy::prelude::Component, Clone, Debug, PartialEq, Eq)]
pub(crate) struct ModId(pub String);

pub(crate) fn format_mod_meta(
    info: &sc_world::mods::InstalledModInfo,
    locale: &sc_i18n::i18n::I18n,
) -> String {
    let mut parts = vec![format!("[{}]", short_hash(&info.full_hash))];
    if info.has_wasm {
        parts.push("WASM".into());
    }
    if info.has_terrain {
        parts.push(locale.text("ui-mods-meta-terrain"));
    }
    if info.creature_count > 0 {
        let mut args = fluent_bundle::FluentArgs::new();
        args.set("count", info.creature_count);
        parts.push(locale.format("ui-mods-meta-creatures", Some(&args)));
    }
    if !info.manifest.dependencies.is_empty() {
        let mut args = fluent_bundle::FluentArgs::new();
        args.set("deps", info.manifest.dependencies.join(", "));
        parts.push(locale.format("ui-mods-meta-deps", Some(&args)));
    }
    parts.join(" · ")
}

pub(crate) fn mod_section_header(
    p: &mut bevy::ecs::hierarchy::ChildSpawnerCommands,
    key: &'static str,
    color: bevy::color::Color,
) {
    use bevy::prelude::*;
    p.spawn((
        sc_ui_hud::ui::label("", 20.),
        sc_i18n::i18n::Localized(key),
        TextColor(color),
        Node {
            width: Val::Percent(100.),
            padding: UiRect::top(Val::Px(8.)),
            flex_shrink: 0.,
            ..default()
        },
    ));
}

pub(crate) fn mod_button<'a>(
    p: &'a mut bevy::ecs::hierarchy::ChildSpawnerCommands,
    action: impl bevy::prelude::Bundle,
    label_key: &'static str,
    width: f32,
    height: f32,
    enabled: bool,
) -> bevy::ecs::system::EntityCommands<'a> {
    let mut button = p.spawn((
        bevy::ui_widgets::Button,
        sc_ui_hud::ui::frontend::button(
            width,
            height,
            sc_ui_hud::ui::frontend::ButtonStyle::Neutral,
        ),
        action,
        bevy::input_focus::tab_navigation::TabIndex(0),
    ));
    if !enabled {
        button.insert(bevy::ui::InteractionDisabled);
    }
    button.with_child((option_rows::value(), sc_i18n::i18n::Localized(label_key)));
    button
}

pub(crate) fn mod_list_row(
    p: &mut bevy::ecs::hierarchy::ChildSpawnerCommands,
    title: &str,
    subtitle: &str,
    subtitle_color: bevy::color::Color,
    trailing: impl FnOnce(&mut bevy::ecs::hierarchy::ChildSpawnerCommands),
) {
    use bevy::prelude::*;
    p.spawn((
        Node {
            width: Val::Percent(100.),
            flex_shrink: 0.,
            padding: UiRect::axes(Val::Px(14.), Val::Px(10.)),
            align_items: AlignItems::Center,
            justify_content: JustifyContent::SpaceBetween,
            column_gap: Val::Px(14.),
            border: UiRect::bottom(Val::Px(1.)),
            ..default()
        },
        BorderColor::all(Color::srgba(1., 1., 1., 0.08)),
    ))
    .with_children(|p| {
        p.spawn(Node {
            flex_direction: FlexDirection::Column,
            flex_grow: 1.,
            min_width: Val::Px(0.),
            row_gap: Val::Px(4.),
            ..default()
        })
        .with_children(|p| {
            p.spawn(sc_ui_hud::ui::label(title, 22.));
            if !subtitle.is_empty() {
                p.spawn((
                    sc_ui_hud::ui::label(subtitle, 16.),
                    TextColor(subtitle_color),
                ));
            }
        });
        trailing(p);
    });
}

#[cfg(any(target_os = "windows", target_os = "macos", target_os = "linux"))]
pub(crate) fn open_mods_folder(save_root: &std::path::Path) -> Result<(), String> {
    let mods_dir = save_root.join("mods");
    std::fs::create_dir_all(&mods_dir).map_err(|e| e.to_string())?;
    let program = if cfg!(target_os = "windows") {
        "explorer"
    } else if cfg!(target_os = "macos") {
        "open"
    } else {
        "xdg-open"
    };
    std::process::Command::new(program)
        .arg(&mods_dir)
        .spawn()
        .map_err(|e| e.to_string())?;
    Ok(())
}

#[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
pub(crate) fn open_mods_folder(_save_root: &std::path::Path) -> Result<(), String> {
    Err("ui-mods-open-unsupported".into())
}

//! Client preferences. Simulation options are passed to the authority at creation.
use crate::{Page, Session, i18n::I18n};
use bevy::{
    prelude::*,
    ui_widgets::{Activate, Button},
};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
#[derive(Resource, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Options {
    pub performance: bool,
    #[serde(alias = "starter_chests")]
    pub debug_mode: bool,
    #[serde(skip)]
    path: Option<PathBuf>,
}
impl Default for Options {
    fn default() -> Self {
        Self {
            performance: true,
            debug_mode: false,
            path: None,
        }
    }
}
impl Options {
    pub fn render_probe() -> Self {
        Self {
            performance: false,
            ..Self::default()
        }
    }

    pub fn load(path: &Path) -> Result<Self, String> {
        let mut options = if path.exists() {
            serde_json::from_slice(&std::fs::read(path).map_err(|e| e.to_string())?)
                .map_err(|e| e.to_string())?
        } else {
            Self::default()
        };
        options.path = Some(path.to_owned());
        Ok(options)
    }
    fn save(&self) -> Result<(), String> {
        if let Some(path) = &self.path {
            crate::save::write_atomic(path, self)?;
        }
        Ok(())
    }
}
#[derive(Component)]
pub struct Panel;
#[derive(Component, Clone, Copy)]
pub enum Toggle {
    Performance,
    Supplies,
    Back,
}
#[derive(Component)]
pub struct Label(Toggle);
#[derive(Component)]
pub struct Info;
pub fn setup(mut commands: Commands) {
    commands
        .spawn((
            Panel,
            Node {
                position_type: PositionType::Absolute,
                width: Val::Percent(100.),
                height: Val::Percent(100.),
                display: Display::None,
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                row_gap: Val::Px(18.),
                ..default()
            },
            GlobalZIndex(60),
            BackgroundColor(Color::srgba(0.04, 0.05, 0.04, 0.96)),
        ))
        .with_children(|p| {
            p.spawn((
                Text::new(""),
                crate::i18n::Localized("ui-menu-settings"),
                TextFont {
                    font_size: FontSize::Px(32.),
                    ..default()
                },
                Pickable::IGNORE,
            ));
            p.spawn((
                Text::new(""),
                Info,
                TextFont {
                    font_size: FontSize::Px(21.),
                    ..default()
                },
                TextLayout::justify(Justify::Center),
                Pickable::IGNORE,
            ));
            for toggle in [Toggle::Performance, Toggle::Supplies, Toggle::Back] {
                p.spawn((
                    Button,
                    toggle,
                    Node {
                        min_height: Val::Px(42.),
                        padding: UiRect::all(Val::Px(10.)),
                        ..default()
                    },
                    BackgroundColor(Color::srgba(0.13, 0.15, 0.13, 0.95)),
                ))
                .with_child((
                    Text::new(""),
                    Label(toggle),
                    TextFont {
                        font_size: FontSize::Px(21.),
                        ..default()
                    },
                    Pickable::IGNORE,
                ));
            }
        });
    commands.add_observer(activate);
}
fn toggle(option: Toggle, options: &mut Options, game: &mut Session) {
    match option {
        Toggle::Performance => options.performance = !options.performance,
        Toggle::Supplies => options.debug_mode = !options.debug_mode,
        Toggle::Back => {
            game.page = if game.started {
                Page::Pause
            } else {
                Page::Home
            };
            return;
        }
    }
    if let Err(error) = options.save() {
        game.notice = error;
    }
}
fn activate(
    event: On<Activate>,
    buttons: Query<&Toggle>,
    mut options: ResMut<Options>,
    mut game: ResMut<Session>,
) {
    if game.playing || game.page != Page::Settings {
        return;
    }
    if let Ok(option) = buttons.get(event.entity) {
        toggle(*option, &mut options, &mut game);
    }
}
pub fn update(
    mut panels: Query<&mut Node, With<Panel>>,
    mut labels: Query<(&mut Text, &Label)>,
    mut info: Query<&mut Text, (With<Info>, Without<Label>)>,
    mut options: ResMut<Options>,
    mut game: ResMut<Session>,
    keys: Res<ButtonInput<KeyCode>>,
    locale: Res<I18n>,
) {
    let visible = !game.playing && game.page == Page::Settings;
    for mut node in &mut panels {
        node.display = if visible {
            Display::Flex
        } else {
            Display::None
        };
    }
    if !visible {
        return;
    }
    for mut text in &mut info {
        let mut args = fluent_bundle::FluentArgs::new();
        args.set("sensitivity", format!("{:.1}", game.sensitivity));
        args.set(
            "sound",
            locale.text(if game.sound {
                "ui-sound-on"
            } else {
                "ui-sound-off"
            }),
        );
        args.set("language", locale.text("ui-language-name"));
        let value = locale.format("ui-settings", Some(&args));
        if text.0 != value {
            text.0 = value;
        }
    }
    for (key, option) in [
        (KeyCode::KeyP, Toggle::Performance),
        (KeyCode::KeyB, Toggle::Supplies),
    ] {
        if keys.just_pressed(key) {
            toggle(option, &mut options, &mut game);
        }
    }
    for (mut text, label) in &mut labels {
        let (key, on) = match label.0 {
            Toggle::Performance => ("ui-setting-performance", options.performance),
            Toggle::Supplies => ("ui-setting-starter-chests", options.debug_mode),
            Toggle::Back => {
                let value = locale.text("ui-settings-back");
                if text.0 != value {
                    text.0 = value;
                }
                continue;
            }
        };
        let mut args = fluent_bundle::FluentArgs::new();
        args.set(
            "state",
            locale.text(if on { "ui-sound-on" } else { "ui-sound-off" }),
        );
        let value = locale.format(key, Some(&args));
        if text.0 != value {
            text.0 = value;
        }
    }
}
#[cfg(test)]
#[test]
fn client_preferences_round_trip_without_changing_language_or_worlds() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("client-options.json");
    let mut options = Options::load(&path).unwrap();
    assert!(options.performance);
    assert!(!options.debug_mode);
    options.performance = false;
    options.debug_mode = true;
    options.save().unwrap();
    let loaded = Options::load(&path).unwrap();
    assert!(!loaded.performance);
    assert!(loaded.debug_mode);
    let json: serde_json::Value = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
    assert!(json.get("path").is_none());
    assert!(json.get("locale").is_none());
}

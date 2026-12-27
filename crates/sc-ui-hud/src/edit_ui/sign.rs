use super::*;
use sc_world::electric_parameter::{sign, valid_sign};

#[derive(Default)]
pub(super) struct DraftText {
    pub original: String,
    pub text: String,
    pub opening: bool,
}

impl DraftText {
    pub fn new(client: &Client, cell: [i32; 3]) -> Self {
        let text = client
            .signs
            .iter()
            .find(|(p, _)| *p == cell)
            .map(|(_, text)| text.clone())
            .unwrap_or_default();
        Self {
            original: text.clone(),
            text,
            opening: true,
        }
    }

    pub fn input(&mut self, event: &WindowEvent) {
        if self.opening {
            return;
        }
        let value = match event {
            WindowEvent::Ime(bevy::window::Ime::Commit { value, .. }) => value.as_str(),
            WindowEvent::KeyboardInput(key) if key.state == ButtonState::Pressed => {
                match key.key_code {
                    KeyCode::Enter | KeyCode::NumpadEnter => "\n",
                    KeyCode::Backspace => {
                        self.text.pop();
                        return;
                    }
                    KeyCode::Delete => {
                        self.text.clear();
                        return;
                    }
                    _ => key.text.as_deref().unwrap_or_default(),
                }
            }
            _ => return,
        };
        for ch in value.chars() {
            self.text.push(ch);
            if !valid_sign(&self.text) {
                self.text.pop();
            }
        }
    }
}

#[derive(Component)]
pub(super) enum Label {
    Editor,
    Hint,
    World(usize),
}

pub(super) fn editor(parent: &mut ChildSpawnerCommands) {
    parent.spawn((
        Label::Editor,
        crate::ui::centered_text("", 21., 32.),
        TextColor(Color::WHITE),
        BackgroundColor(Color::srgb_u8(42, 39, 34)),
        rect(25., 75., 570., 132.),
        Pickable::IGNORE,
    ));
    parent.spawn((
        Label::Hint,
        sc_i18n::i18n::Localized("ui-sign-hint"),
        crate::ui::centered_text("", 16., 22.),
        TextColor(Color::WHITE),
        rect(10., 218., 600., 22.),
        Pickable::IGNORE,
    ));
}

pub(super) fn setup(commands: &mut Commands) {
    for i in 0..sc_world::terrain::VISIBLE_SIGNS {
        commands.spawn((
            Label::World(i),
            sc_client::bridge::WorldScoped,
            crate::ui::centered_text("", 16., 19.),
            TextColor(Color::WHITE),
            BackgroundColor(Color::srgba(0.08, 0.06, 0.04, 0.78)),
            UiTransform::from_translation(Val2::percent(-50., -50.)),
            Node {
                display: Display::None,
                position_type: PositionType::Absolute,
                padding: UiRect::axes(Val::Px(6.), Val::Px(2.)),
                ..default()
            },
            Pickable::IGNORE,
        ));
    }
}

pub(super) fn update(
    state: Res<State>,
    client: Res<Client>,
    terrain: Res<sc_world::terrain::Terrain>,
    game: Res<Session>,
    camera: Single<(&Camera, &GlobalTransform), With<sc_client::Player>>,
    mut window: Single<&mut Window, With<PrimaryWindow>>,
    mut labels: Query<(
        &Label,
        &mut Node,
        &mut Text,
        &mut UiTransform,
        &ComputedNode,
    )>,
) {
    let writing = state.writing();
    if window.ime_enabled != writing {
        window.ime_enabled = writing;
        if writing {
            window.ime_position = window.size() / 2.;
        }
    }
    for (label, mut node, mut text, mut transform, computed) in &mut labels {
        let show = match label {
            Label::Hint => writing,
            Label::Editor => {
                if writing {
                    sc_i18n::native_fonts::set_text(&mut text, &format!("{}|", state.sign.text));
                }
                writing
            }
            Label::World(i) => {
                let position = client.signs.get(*i).and_then(|(cell, value)| {
                    if state.open() || !game.playing || !crate::survival_hud::visible(&game) {
                        return None;
                    }
                    let p = IVec3::from_array(*cell);
                    let block = terrain.value(p);
                    if !sign(block) {
                        return None;
                    }
                    let center = p.as_vec3() + Vec3::splat(0.5);
                    let pos = if matches!(block & 1023, 98 | 211) {
                        center
                            - sc_world::block_updates::NORMALS[((block >> 14) & 3) as usize]
                                .as_vec3()
                                * 0.43
                    } else {
                        center + Vec3::Y * if block & (8 << 14) != 0 { -0.20 } else { 0.20 }
                    };
                    let screen = camera.0.world_to_viewport(camera.1, pos).ok()?;
                    let eye = camera.1.translation();
                    let delta = pos - eye;
                    if sc_world::raycast::cast(
                        &terrain,
                        eye,
                        delta.normalize_or_zero(),
                        sc_world::raycast::Mode::Digging,
                        delta.length(),
                    )
                    .is_some_and(|hit| hit.cell != p)
                    {
                        return None;
                    }
                    sc_i18n::native_fonts::set_text(&mut text, value);
                    if let Ok(edge) = camera
                        .0
                        .world_to_viewport(camera.1, pos + *camera.1.right())
                    {
                        let pixels = screen.distance(edge) * window.scale_factor();
                        let fit = (Vec2::new(0.90, 0.43) * pixels / computed.size().max(Vec2::ONE))
                            .min_element();
                        transform.scale = Vec2::splat(fit.clamp(0.5, 1.7));
                    }
                    Some(screen / window.size() * 100.)
                });
                if let Some(screen) = position {
                    node.left = Val::Percent(screen.x);
                    node.top = Val::Percent(screen.y);
                }
                position.is_some()
            }
        };
        let display = if show { Display::Flex } else { Display::None };
        if node.display != display {
            node.display = display;
        }
    }
}

//! Desktop adapter for original weapon panels; inventory remains a read-only replica.
use crate::{
    Page, Session,
    bitmap_ui::BitmapText,
    client::Client,
    inventory_ui::Cell,
    protocol::Intent,
    weapon_editor::{Binding, CrossbowAction},
    weapon_presentation::Pull,
};
use bevy::{
    input::ButtonState,
    prelude::*,
    window::{PrimaryWindow, WindowEvent},
};
use std::collections::VecDeque;
pub struct WeaponUiPlugin;
impl Plugin for WeaponUiPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, setup).add_systems(
            Update,
            (navigation, update, controls)
                .chain()
                .after(crate::client::receive)
                .before(crate::inventory_ui::input)
                .before(crate::client::send_input),
        );
    }
}
pub fn instruction_key(value: crate::weapon_editor::Instruction) -> &'static str {
    use crate::weapon_editor::Instruction::*;
    match value {
        LoadArrow => "ui-weapon-load-arrow",
        Pull => "ui-weapon-pull",
        LoadBolt => "ui-weapon-load-bolt",
        LoadPowder => "ui-weapon-load-powder",
        LoadWad => "ui-weapon-load-wad",
        LoadBullet => "ui-weapon-load-bullet",
        Ready => "ui-weapon-ready",
    }
}
#[derive(Component)]
pub struct Panel;
#[derive(Component)]
pub struct Title;
#[derive(Component)]
pub struct Instruction;
#[derive(Component)]
pub struct Preview;
#[derive(Component)]
pub struct Wear(u8);
#[derive(Component)]
pub struct ProcessingOnly;
#[derive(Resource, Default)]
pub struct Controls {
    binding: Option<Binding>,
    pull: Pull,
    cursor: Vec2,
    actions: VecDeque<CrossbowAction>,
    pending: Option<u64>,
    pending_action: Option<(u32, CrossbowAction)>,
    sound_random: Option<crate::noise::Random>,
}
impl Controls {
    pub fn pulling(&self) -> bool {
        self.pull.offset.is_some()
    }
    pub fn settled(&self) -> bool {
        self.actions.is_empty() && self.pending.is_none()
    }
}
fn placed(x: f32, y: f32, w: f32, h: f32) -> Node {
    Node {
        position_type: PositionType::Absolute,
        left: Val::Px(x),
        top: Val::Px(y),
        width: Val::Px(w),
        height: Val::Px(h),
        ..default()
    }
}
pub fn setup(mut commands: Commands, assets: Res<AssetServer>) {
    commands.init_resource::<Controls>();
    commands
        .spawn((
            Panel,
            Visibility::Hidden,
            ZIndex(11),
            Node {
                position_type: PositionType::Absolute,
                width: Val::Percent(100.),
                height: Val::Percent(100.),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                ..default()
            },
        ))
        .with_children(|root| {
            root.spawn(Node {
                width: Val::Px(614.),
                height: Val::Px(382.),
                ..default()
            })
            .with_children(|p| {
                p.spawn((
                    crate::inventory_skin::Skin("inventory-panel"),
                    Pickable::IGNORE,
                ));
                p.spawn((
                    Title,
                    BitmapText::new("", 24),
                    TextColor(Color::srgba(1., 1., 1., 192. / 255.)),
                    placed(36., 14., 230., 32.),
                    Pickable::IGNORE,
                ));
                p.spawn((
                    crate::i18n::Localized("ui-inventory-title"),
                    BitmapText::new("Inventory", 24),
                    TextColor(Color::srgba(1., 1., 1., 192. / 255.)),
                    placed(286., 14., 288., 32.),
                    Pickable::IGNORE,
                ));
                for row in 0..4 {
                    for col in 0..4 {
                        p.spawn(placed(
                            286. + 72. * col as f32,
                            52. + 72. * row as f32,
                            72.,
                            72.,
                        ))
                        .with_children(|p| crate::inventory_ui::cell(p, 10 + row * 4 + col, 72.));
                    }
                }
                p.spawn((ProcessingOnly, Cell(0), placed(36., 52., 230., 288.)))
                    .with_children(|p| {
                        p.spawn((
                            crate::inventory_skin::Skin("weapon-editor-slot"),
                            Pickable::IGNORE,
                        ));
                        p.spawn((
                            Preview,
                            ImageNode::default(),
                            placed(2., 31., 226., 226.),
                            Pickable::IGNORE,
                        ));
                        p.spawn((
                            Instruction,
                            BitmapText::centered("", 18),
                            TextColor(Color::WHITE),
                            placed(0., 264.512, 230., 21.488),
                            Pickable::IGNORE,
                        ));
                        for row in 0..3 {
                            p.spawn((
                                Wear(row),
                                ImageNode {
                                    image: assets.load("imported/Atlases/AtlasTexture.png"),
                                    rect: Some(Rect::new(567., 51., 583., 83.)),
                                    ..default()
                                },
                                placed(4., 248. + 12. * f32::from(row), 12., 12.),
                                Pickable::IGNORE,
                            ));
                        }
                    });
            });
            root.spawn(Node {
                position_type: PositionType::Absolute,
                bottom: Val::Px(0.),
                ..default()
            })
            .with_children(|p| {
                for i in 0..10 {
                    crate::inventory_ui::cell(p, i, 72.);
                }
            });
        });
}
pub fn navigation(
    keys: Res<ButtonInput<KeyCode>>,
    mut game: ResMut<Session>,
    mut client: ResMut<Client>,
    dialog: Option<Res<crate::creative_ui::CategoryDialog>>,
    stats_dialog: Option<Res<crate::vital_stats_ui::DialogState>>,
    voltage: Option<Res<crate::voltage_ui::State>>,
) {
    if game.weapon_edit.is_some()
        && (!client.connected
            || game.page != Page::Craft
            || game.health <= 0.
            || game.sleep.as_ref().is_some_and(super::sleep::View::blocked)
            || game.weapon_edit.is_some_and(|b| {
                let s = game.inventory.slot(b.slot);
                s.count == 0 || s.value & 1023 != b.contents
            }))
    {
        game.weapon_edit = None;
        if client.connected && game.page == Page::Craft {
            game.resume();
            client.queue(Intent::CloseCrafting);
        }
    }
    if voltage.as_ref().is_some_and(|v| v.blocks())
        || dialog.as_ref().is_some_and(|d| d.open)
        || stats_dialog.as_ref().is_some_and(|d| d.open())
    {
        return;
    }
    if !keys.just_pressed(KeyCode::KeyG)
        || !client.connected
        || !game.started
        || game.health <= 0.
        || game.intro.is_some()
        || game.sleep.as_ref().is_some_and(super::sleep::View::blocked)
    {
        return;
    }
    let slot = game.selected;
    let value = game.inventory.slot(slot).value;
    if !crate::weapon_editor::supported(value) {
        return;
    }
    if matches!(game.page, Page::Craft | Page::Stats) {
        game.resume();
        client.queue(Intent::CloseCrafting);
        return;
    }
    if !game.playing {
        return;
    }
    open(&mut game, &mut client);
}
/// Shared desktop entry; editing remains a server-validated inventory operation.
pub fn open(game: &mut Session, client: &mut Client) {
    let slot = game.selected;
    let item = game.inventory.slot(slot);
    if !client.connected
        || !game.playing
        || item.count == 0
        || !crate::weapon_editor::supported(item.value)
    {
        return;
    }
    game.open_bench(2);
    game.weapon_edit = Some(Binding {
        slot,
        contents: item.value & 1023,
    });
    client.queue(Intent::CloseCrafting);
}
#[expect(
    clippy::too_many_arguments,
    reason = "native events, computed geometry and acknowledged local UI audio"
)]
pub fn controls(
    mut state: ResMut<Controls>,
    game: Res<Session>,
    mut client: ResMut<Client>,
    mut events: MessageReader<WindowEvent>,
    window: Single<&Window, With<PrimaryWindow>>,
    target: Single<(&ComputedNode, &UiGlobalTransform), With<ProcessingOnly>>,
    mut commands: Commands,
    assets: Res<AssetServer>,
    voltage: Option<Res<crate::voltage_ui::State>>,
) {
    if voltage.as_ref().is_some_and(|v| v.blocks()) {
        events.clear();
        state.pull = Pull::default();
        state.actions.clear();
        if let Some(sequence) = state.pending.take() {
            client.forget_tracked(sequence);
        }
        state.pending_action = None;
        return;
    }
    if state.binding != game.weapon_edit {
        if let Some(seq) = state.pending {
            client.forget_tracked(seq);
        }
        *state = Controls {
            binding: game.weapon_edit,
            ..default()
        };
    }
    let Some(binding) = game.weapon_edit else {
        events.clear();
        return;
    };
    let slot = game.inventory.slot(binding.slot);
    for event in events.read() {
        match event {
            WindowEvent::CursorMoved(e) => {
                state.cursor = e.position;
                if state.pull.offset.is_some() {
                    let point = target
                        .1
                        .inverse()
                        .transform_point2(state.cursor * window.scale_factor())
                        + target.0.size() / 2.;
                    let scale = 230. / target.0.size().x;
                    if let Some(action) = state.pull.press(point.y * scale) {
                        if matches!(state.actions.back(), Some(CrossbowAction::Pull(_))) {
                            state.actions.pop_back();
                        }
                        state.actions.push_back(action);
                    }
                }
            }
            WindowEvent::MouseButtonInput(e) if e.button == MouseButton::Left => {
                if e.state == ButtonState::Pressed
                    && target
                        .0
                        .contains_point(*target.1, state.cursor * window.scale_factor())
                {
                    let point = target
                        .1
                        .inverse()
                        .transform_point2(state.cursor * window.scale_factor())
                        + target.0.size() / 2.;
                    if state.pull.begin(
                        slot.value,
                        (point * (230. / target.0.size().x)).to_array(),
                        230.,
                    ) {
                        state.actions.push_back(CrossbowAction::Begin);
                    }
                } else if e.state == ButtonState::Released
                    && let Some(action) = state.pull.release()
                {
                    state.actions.push_back(action);
                }
            }
            WindowEvent::WindowFocused(e) if !e.focused => {
                if let Some(action) = state.pull.release() {
                    state.actions.push_back(action);
                }
            }
            _ => {}
        }
    }
    if state
        .pending
        .is_some_and(|seq| client.snapshot_acknowledged < seq)
    {
        return;
    }
    if let Some(seq) = state.pending {
        let Some(accepted) = client.tracked_result(seq) else {
            return;
        };
        if !accepted {
            state.actions.clear();
            state.pull.offset = None;
        }
        if accepted && let Some((before, action)) = state.pending_action {
            let draw = ((before >> 14) & 15) as f32;
            let sound = match action {
                CrossbowAction::Pull(next) if draw <= 9. && next > 9 => {
                    Some(("imported/Audio/CrossbowDraw.wav", 1., 0.2))
                }
                CrossbowAction::Release if draw == 15. => {
                    Some(("imported/Audio/UI/ItemMoved.wav", 1., 0.))
                }
                CrossbowAction::Release => Some((
                    "imported/Audio/CrossbowBoing.wav",
                    ((draw - 3.) / 10.).clamp(0., 1.),
                    0.1,
                )),
                _ => None,
            };
            if let Some((path, volume, range)) = sound {
                let pitch = if range > 0. {
                    let rng = state.sound_random.get_or_insert_with(|| {
                        crate::noise::Random::new(
                            std::time::SystemTime::now()
                                .duration_since(std::time::UNIX_EPOCH)
                                .unwrap()
                                .subsec_nanos(),
                        )
                    });
                    -range + 2. * range * rng.unit()
                } else {
                    0.
                };
                if game.sound && volume > 0. {
                    commands.spawn((
                        AudioPlayer::new(assets.load(path)),
                        PlaybackSettings::DESPAWN
                            .with_volume(bevy::audio::Volume::Linear(
                                crate::sound_settings::device_volume(volume),
                            ))
                            .with_speed(crate::material_audio::pitch_multiplier(pitch)),
                    ));
                }
            }
        }
    }
    state.pending = None;
    state.pending_action = None;
    if let Some(action) = state.actions.front().copied() {
        state.pending = client.queue_tracked(Intent::CrossbowDraw {
            slot: binding.slot as u8,
            expected: slot,
            action,
        });
        if state.pending.is_some() {
            state.pending_action = Some((slot.value, action));
            state.actions.pop_front();
        }
    }
}
#[expect(
    clippy::too_many_arguments,
    reason = "independent original panel, preview, labels and wear queries"
)]
pub fn update(
    game: Res<Session>,
    locale: Res<crate::i18n::I18n>,
    icons: Res<crate::item_models::Icons>,
    mut panel: Single<&mut Visibility, With<Panel>>,
    mut target: Single<&mut Cell, With<ProcessingOnly>>,
    mut title: Single<&mut BitmapText, (With<Title>, Without<Instruction>)>,
    mut instruction: Single<&mut BitmapText, (With<Instruction>, Without<Title>)>,
    mut preview: Single<&mut ImageNode, With<Preview>>,
    mut wear: Query<(&Wear, &mut ImageNode, &mut Node), Without<Preview>>,
) {
    **panel = if game.weapon_edit.is_some() && game.page == Page::Craft {
        Visibility::Inherited
    } else {
        Visibility::Hidden
    };
    if let Some(binding) = game.weapon_edit {
        target.0 = binding.slot;
        let value = game.inventory.slot(binding.slot).value;
        let next_title = locale.text(match binding.contents {
            191 => "ui-weapon-bow-title",
            200 => "ui-weapon-crossbow-title",
            _ => "ui-weapon-musket-title",
        });
        if title.value != next_title {
            title.value = next_title;
        }
        let next_instruction =
            locale.text(instruction_key(crate::weapon_editor::instruction(value)));
        if instruction.value != next_instruction {
            instruction.value = next_instruction;
        }
        if let Some(image) = icons.editor_image(value) {
            preview.image = image.clone();
            preview.color = Color::WHITE;
        } else {
            preview.color = Color::NONE;
        }
        let durability = crate::item_damage::properties(value).durability;
        for (row, mut image, mut node) in &mut wear {
            node.display = if game.survival && durability > 0 {
                Display::Flex
            } else {
                Display::None
            };
            if durability > 0 {
                let c = crate::weapon_presentation::bar_color(
                    1. - crate::item_damage::get(value) as f32 / durability as f32,
                    row.0,
                );
                image.color = Color::srgba_u8(c[0], c[1], c[2], c[3]);
            }
        }
    }
}

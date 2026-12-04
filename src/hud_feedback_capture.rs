//! Private native acceptance: initial scene before Runtime, ordinary keyboard/picking thereafter.
use crate::{Page, Session, client::Client, protocol::Intent};
use bevy::{
    input::{
        ButtonState,
        keyboard::{Key, KeyboardInput},
        mouse::MouseButtonInput,
    },
    prelude::*,
    render::gpu_readback::{Readback, ReadbackComplete},
    render::view::screenshot::{Screenshot, ScreenshotCaptured},
    window::{CursorMoved, PrimaryWindow, WindowEvent},
};

#[derive(Resource, Default)]
pub struct Capture {
    enabled: bool,
    phase: u8,
    frames: u32,
    pending: bool,
    sequence: u64,
    accepted: bool,
    portrait_pixels: usize,
    portrait_pending: bool,
    preview_frames: u32,
    native_font_labels: usize,
}
impl Capture {
    pub fn finished(&self) -> bool {
        !self.enabled && self.phase == 34
    }
    pub fn new(enabled: bool) -> Self {
        Self {
            enabled,
            ..default()
        }
    }
}
#[derive(Component)]
struct Shot(&'static str);

pub fn prepare(core: &mut crate::authority::Core) -> Result<(), String> {
    crate::hotbar_capture::prepare(core)?;
    core.simulation
        .configure_player(core.local_owner.ok_or("Missing course owner")?, |actor| {
            actor
                .view
                .inventory
                .slots
                .fill(crate::inventory::Slot::default());
            actor.view.selected = 0;
            actor.view.yaw = 0.;
            actor.view.pitch = -0.15;
            let durability = crate::item_damage::properties(29).durability;
            actor
                .view
                .inventory
                .add_slot(7, crate::item_damage::set(29, durability as u32 / 2), 1);
        })?;
    // The normal server must collect this original-valued drop; no replica slot injection.
    core.simulation
        .add_pickable(9, 3, [0.5, 65.75, 0.5], Some([0.; 3]), None, -1.);
    core.edit(IVec3::new(-2, 65, -3), 27);
    core.edit(IVec3::new(0, 65, -3), 131);
    core.edit(IVec3::new(2, 65, -4), 244);
    core.edit(IVec3::new(-1, 65, -5), 131 | (3 << 14));
    core.edit(IVec3::new(1, 65, -5), 131 | (7 << 14));
    core.edit(IVec3::new(3, 65, -5), 131 | (6 << 14));
    core.save()
}

type Target<'w, 's> = Query<
    'w,
    's,
    (
        &'static ComputedNode,
        &'static UiGlobalTransform,
        &'static InheritedVisibility,
        Has<crate::survival_hud::SelfViewButton>,
    ),
    Or<(
        With<crate::survival_hud::InventoryButton>,
        With<crate::survival_hud::SelfViewButton>,
    )>,
>;
type Cells<'w, 's> = Query<
    'w,
    's,
    (
        &'static crate::inventory_ui::Cell,
        &'static ComputedNode,
        &'static UiGlobalTransform,
        &'static InheritedVisibility,
    ),
>;
#[allow(clippy::too_many_arguments)]
pub fn drive(
    mut state: ResMut<Capture>,
    time: Res<Time<Real>>,
    game: Res<Session>,
    mut client: ResMut<Client>,
    mut commands: Commands,
    window: Single<(Entity, &Window), With<PrimaryWindow>>,
    targets: Target,
    mut events: MessageWriter<WindowEvent>,
    mut keys: MessageWriter<KeyboardInput>,
    icons: Res<crate::item_models::Icons>,
    assets: Res<AssetServer>,
    portrait: Res<crate::clothing_view::Presentation>,
    cells: Cells,
    mut exit: MessageWriter<AppExit>,
) {
    if !state.enabled {
        return;
    }
    assert!(
        time.elapsed_secs() < 90.,
        "HUD feedback capture timeout phase {}",
        state.phase
    );
    if state.pending || time.elapsed_secs() < 4. {
        return;
    }
    state.frames += 1;
    if state.frames < 8 {
        return;
    }
    let key = |keys: &mut MessageWriter<KeyboardInput>, code, pressed| {
        keys.write(KeyboardInput {
            window: window.0,
            key_code: code,
            logical_key: Key::Unidentified(bevy::input::keyboard::NativeKey::Unidentified),
            text: None,
            state: if pressed {
                ButtonState::Pressed
            } else {
                ButtonState::Released
            },
            repeat: false,
        });
    };
    let shot = |commands: &mut Commands, name| {
        commands
            .spawn((Screenshot::primary_window(), Shot(name)))
            .observe(captured);
    };
    if !game.survival && state.phase == 20 {
        state.phase = 31;
    }
    match state.phase {
        0 => {
            if game.inventory.item(0) != Some(9) || icons.image(9).is_none() {
                return;
            }
            assert!(game.playing);
            shot(&mut commands, "hotbar");
            state.pending = true;
        }
        1 | 11 => key(&mut keys, KeyCode::AltLeft, true),
        2 | 6 | 12 | 16 | 31 => {
            let Some((_, transform, _, _)) = targets.iter().find(|(n, _, v, self_view)| {
                v.get() && n.size().min_element() > 1. && *self_view == (state.phase == 12)
            }) else {
                return;
            };
            events.write(WindowEvent::CursorMoved(CursorMoved {
                window: window.0,
                position: transform.translation / window.1.scale_factor(),
                delta: None,
            }));
        }
        3 | 7 | 4 | 8 | 13 | 14 | 17 | 18 | 21 | 23 | 26 | 28 | 32 | 33 => {
            events.write(WindowEvent::MouseButtonInput(MouseButtonInput {
                window: window.0,
                button: MouseButton::Left,
                state: if matches!(state.phase, 3 | 7 | 13 | 17 | 21 | 26 | 32) {
                    ButtonState::Pressed
                } else {
                    ButtonState::Released
                },
            }));
        }
        5 => {
            assert_eq!(game.page, Page::Craft);
            assert!(!game.playing);
            if game.survival {
                assert_eq!(game.crafting.size, 2);
            }
            shot(&mut commands, "inventory");
            state.pending = true;
        }
        9 => {
            assert!(game.playing, "Same HUD button closes inventory");
            key(&mut keys, KeyCode::AltLeft, false);
            let Some(sequence) = crate::capture_output::require_option(
                &mut exit,
                "Queue HUD feedback save",
                client.queue_tracked(Intent::Save),
            ) else {
                return;
            };
            state.sequence = sequence;
        }
        10 => {
            state.accepted |= client.tracked_result(state.sequence) == Some(true);
            if !state.accepted || client.snapshot_acknowledged < state.sequence {
                return;
            }
            shot(&mut commands, "returned");
            state.pending = true;
        }
        15 => {
            assert!(game.clothing_open && game.page == Page::Craft);
            if !portrait.portrait_ready(&assets) {
                return;
            }
            if state.portrait_pixels == 0 {
                if !state.portrait_pending {
                    let Some(target) = &portrait.target else {
                        return;
                    };
                    commands
                        .spawn((Readback::texture(target.clone()), PortraitReadback))
                        .observe(portrait_readback);
                    state.portrait_pending = true;
                }
                return;
            }
            shot(&mut commands, "self-view");
            state.pending = true;
        }
        19 => {
            assert!(!game.clothing_open && game.page == Page::Craft);
            shot(&mut commands, "inventory-return");
            state.pending = true;
        }
        20 | 22 | 25 | 27 => {
            let address = if matches!(state.phase, 20 | 27) {
                0
            } else {
                26
            };
            let Some((_, _, transform, _)) = cells
                .iter()
                .find(|(c, n, _, v)| c.0 == address && v.get() && n.size().min_element() > 1.)
            else {
                return;
            };
            events.write(WindowEvent::CursorMoved(CursorMoved {
                window: window.0,
                position: transform.translation / window.1.scale_factor(),
                delta: None,
            }));
        }
        24 => {
            let result = game.inventory_slot(crate::crafting_table::RESULT);
            if result.count == 0 || icons.image(result.value).is_none() || state.preview_frames < 8
            {
                return;
            }
            assert_eq!(result.value, 21, "Normal server resolves wood to planks");
            shot(&mut commands, "crafting-preview");
            state.pending = true;
        }
        29 => {
            if game.inventory.slot(0).count != 3 || game.inventory_slot(26).count != 0 {
                return;
            }
        }
        30 => {}
        34 => {
            assert!(game.playing);
            key(&mut keys, KeyCode::AltLeft, false);
            state.enabled = false;
            // The independent options capture continues with ordinary UI events.
            return;
        }
        _ => unreachable!(),
    }
    if !state.pending {
        state.phase += 1;
    }
    state.frames = 0;
}
fn captured(
    event: On<ScreenshotCaptured>,
    shots: Query<&Shot>,
    mut state: ResMut<Capture>,
    game: Res<Session>,
    mut exit: MessageWriter<AppExit>,
) {
    let Ok(shot) = shots.get(event.entity) else {
        return;
    };
    let name = format!(
        "validation/hud-feedback-{}-{}",
        if game.survival {
            "survival"
        } else {
            "creative"
        },
        shot.0
    );
    if !crate::capture_output::screenshot(&mut exit, format!("{name}.png"), &event.image) {
        return;
    }
    if !crate::capture_output::json(
        &mut exit,
        format!("{name}.json"),
        &serde_json::json!({
            "inventory":game.inventory,"page":format!("{:?}",game.page),"playing":game.playing,
            "health":game.health,"food":game.food,"image":format!("{name}.png"),
            "clothing_open":game.clothing_open,"portrait_pixels":state.portrait_pixels,
            "preview_frames":state.preview_frames,"native_font_labels":state.native_font_labels,
            "crafting":game.crafting,
            "normal_keyboard_and_picking":true,"physical_input_claimed":false,"original_pixel_parity":false
        }),
    ) {
        return;
    }
    state.pending = false;
    state.phase += 1;
    state.frames = 0;
}

// Inspect every production presentation frame, including the first frame in
// which the authoritative recipe becomes valid, rather than just its screenshot.
pub fn observe(
    mut state: ResMut<Capture>,
    game: Res<Session>,
    icons: Res<crate::item_models::Icons>,
    cells: Query<(&crate::inventory_ui::CellImage, &ImageNode)>,
    labels: Query<(&Text, &TextFont), Without<crate::bitmap_ui::GlyphNode>>,
    native: Res<crate::native_fonts::Fonts>,
    fonts: Res<Assets<Font>>,
) {
    if !state.enabled || (state.phase == 0 && !state.pending) {
        return;
    }
    let mut count = 0;
    for (text, font) in &labels {
        if text.is_empty() {
            continue;
        }
        let size = match font.font_size {
            bevy::text::FontSize::Px(size) => size,
            _ => 24.,
        };
        let expected = native.source(size);
        let actual = match &font.font {
            bevy::text::FontSource::List(list) => list.first(),
            source => Some(source),
        };
        assert_eq!(
            actual,
            Some(&expected),
            "Native UI must use the original Pericles face: {}",
            text.0
        );
        if let Some(bevy::text::FontSource::Handle(handle)) = actual {
            assert!(fonts.contains(handle.id()));
        }
        count += 1;
    }
    assert!(count > 0);
    state.native_font_labels = count;
    if game.survival && (23..=24).contains(&state.phase) {
        let slot = game.inventory_slot(crate::crafting_table::RESULT);
        if slot.count > 0 {
            let Some((_, image)) = cells
                .iter()
                .find(|(c, _)| c.0 == crate::crafting_table::RESULT)
            else {
                return;
            };
            if image.color != Color::NONE {
                assert_eq!(
                    Some(&image.image),
                    icons.image(slot.value),
                    "Craft result flashed an unrelated image"
                );
                assert!(image.texture_atlas.is_none());
            }
            state.preview_frames += 1;
        }
    }
}
#[derive(Component)]
struct PortraitReadback;
fn portrait_readback(
    event: On<ReadbackComplete>,
    markers: Query<(), With<PortraitReadback>>,
    mut state: ResMut<Capture>,
    mut commands: Commands,
) {
    if !markers.contains(event.entity) {
        return;
    }
    let pixels = event.data.chunks_exact(4).filter(|p| p[3] > 0).count();
    if pixels > 1000 {
        assert!(
            pixels < event.data.len() / 4 * 8 / 10,
            "Portrait render target must have transparent background"
        );
        state.portrait_pixels = pixels;
        commands.entity(event.entity).despawn();
    }
}

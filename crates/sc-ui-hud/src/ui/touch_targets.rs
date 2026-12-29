use bevy::{
    camera::RenderTarget,
    ecs::message::{MessageCursor, Messages},
    input::touch::TouchPhase,
    picking::{
        PickingSystems,
        backend::prelude::*,
        events::PointerState,
        input::PointerInputSettings,
        pointer::{Location, PointerAction, PointerButton, PointerInput},
    },
    prelude::*,
    ui::{
        CalculatedClip, ComputedStackIndex, ComputedUiTargetCamera, InteractionDisabled, Pressed,
    },
    ui_widgets::{Button, Slider},
    window::{PrimaryWindow, WindowEvent, WindowRef},
};
use std::collections::HashMap;

const MIN_TOUCH_DP: f32 = 48.;

pub fn install(app: &mut App) {
    app.insert_resource(PointerInputSettings {
        is_touch_enabled: false,
        ..default()
    })
    .init_resource::<Touches>()
    .add_systems(First, touches.in_set(PickingSystems::Input))
    .add_systems(
        PreUpdate,
        expand
            .in_set(PickingSystems::Backend)
            .after(bevy::ui::picking_backend::ui_picking),
    )
    .add_systems(PreUpdate, release_buttons.after(PickingSystems::Last))
    .add_systems(Last, retire_touches);
}

type PressedButtons = (With<Button>, With<Pressed>);

// A release can hit another widget after a layout change. The picking state still
// records which pointers own each press, even when the original widget got no event.
fn release_buttons(
    mut commands: Commands,
    mut events: MessageReader<WindowEvent>,
    mut state: ResMut<PointerState>,
    pointers: Query<&PointerId>,
    parents: Query<&ChildOf>,
    buttons: Query<(Entity, Has<InteractionDisabled>), PressedButtons>,
) {
    if events.read().any(interrupted) {
        events.clear();
        state.clear(PointerId::Mouse);
    }
    for (button, disabled) in &buttons {
        let held = pointers.iter().any(|&pointer| {
            PointerButton::iter().any(|key| {
                state.get(pointer, key).is_some_and(|state| {
                    state.pressing.keys().any(|&target| {
                        target == button || parents.iter_ancestors(target).any(|e| e == button)
                    })
                })
            })
        });
        if disabled || !held {
            commands.entity(button).remove::<Pressed>();
        }
    }
}

fn interrupted(event: &WindowEvent) -> bool {
    matches!(
        event,
        WindowEvent::WindowFocused(bevy::window::WindowFocused { focused: false, .. })
            | WindowEvent::AppLifecycle(
                bevy::window::AppLifecycle::WillSuspend | bevy::window::AppLifecycle::Suspended
            )
    )
}

struct Contact {
    id: PointerId,
    entity: Entity,
    location: Location,
    began: bool,
    moved: bool,
    pending_move: Option<Vec2>,
}

impl Contact {
    fn write(&self, action: PointerAction, input: &mut MessageWriter<PointerInput>) {
        input.write(PointerInput::new(self.id, self.location.clone(), action));
    }

    fn move_to(&mut self, position: Vec2, input: &mut MessageWriter<PointerInput>) {
        let delta = position - self.location.position;
        if delta != Vec2::ZERO {
            self.location.position = position;
            self.moved = true;
            self.write(PointerAction::Move { delta }, input);
        }
    }
}

#[derive(Resource, Default)]
pub struct Touches {
    active: HashMap<u64, Contact>,
    released: Vec<(Contact, Vec2)>,
    retired: Vec<Entity>,
    next: u64,
}

impl Touches {
    // World gestures use the physical release frame even when UI picking needs another frame.
    pub(crate) fn deferred_releases(&self) -> impl Iterator<Item = (PointerId, Vec2)> + '_ {
        self.released.iter().map(|(contact, pos)| (contact.id, *pos))
    }

    fn finish(
        &mut self,
        contact: Contact,
        action: PointerAction,
        input: &mut MessageWriter<PointerInput>,
    ) {
        contact.write(action, input);
        self.retired.push(contact.entity);
    }
}

// Replace Bevy's built-in touch picking on every platform: it reuses touch IDs
// and retires the pointer before PreUpdate picking sees Release, which leaves
// Buttons stuck Pressed/Hovered without triggering Activate.
fn touches(
    mut events: MessageReader<WindowEvent>,
    mut lifecycle: MessageReader<WindowEvent>,
    primary: Query<Entity, With<PrimaryWindow>>,
    mut commands: Commands,
    mut input: MessageWriter<PointerInput>,
    mut state: ResMut<Touches>,
) {
    let state = &mut *state;
    // A queued fast tap must not activate a button after focus is lost.
    if lifecycle.read().any(interrupted) {
        lifecycle.clear();
        events.clear();
        for (_, contact) in std::mem::take(&mut state.active) {
            state.finish(contact, PointerAction::Cancel, &mut input);
        }
        for (contact, _) in std::mem::take(&mut state.released) {
            state.finish(contact, PointerAction::Cancel, &mut input);
        }
        return;
    }
    let release = PointerAction::Release(PointerButton::Primary);
    for (mut contact, position) in std::mem::take(&mut state.released) {
        contact.moved = false;
        contact.move_to(position, &mut input);
        if contact.moved {
            state.released.push((contact, position));
        } else {
            state.finish(contact, release, &mut input);
        }
    }

    for contact in state.active.values_mut() {
        contact.began = false;
        contact.moved = false;
        if let Some(position) = contact.pending_move.take() {
            contact.move_to(position, &mut input);
        }
    }

    #[cfg(all(target_arch = "wasm32", feature = "web-preview"))]
    let mut scale = None;
    for event in events.read() {
        let WindowEvent::TouchInput(touch) = event else {
            continue;
        };
        #[cfg(all(target_arch = "wasm32", feature = "web-preview"))]
        let position = touch.position * *scale.get_or_insert_with(crate::web_touch::position_scale);
        #[cfg(not(all(target_arch = "wasm32", feature = "web-preview")))]
        let position = touch.position;
        match touch.phase {
            TouchPhase::Started => {
                let Some(target) = RenderTarget::Window(WindowRef::Entity(touch.window))
                    .normalize(primary.single().ok())
                else {
                    continue;
                };
                state.next += 1;
                let id = PointerId::Touch(state.next);
                let location = Location { target, position };
                let entity = commands
                    .spawn((id, PointerLocation::new(location.clone())))
                    .id();
                let contact = Contact {
                    id,
                    entity,
                    location,
                    began: true,
                    moved: false,
                    pending_move: None,
                };
                if let Some(previous) = state.active.insert(touch.id, contact) {
                    state.finish(previous, PointerAction::Cancel, &mut input);
                }
                state.active[&touch.id]
                    .write(PointerAction::Press(PointerButton::Primary), &mut input);
            }
            TouchPhase::Moved => {
                if let Some(contact) = state.active.get_mut(&touch.id) {
                    if contact.began {
                        contact.pending_move = Some(position);
                    } else {
                        contact.move_to(position, &mut input);
                    }
                }
            }
            TouchPhase::Ended => {
                if let Some(mut contact) = state.active.remove(&touch.id) {
                    if !contact.began {
                        contact.move_to(position, &mut input);
                    }
                    // Give a fast tap or final finger move one frame so picking
                    // updates HoverMap before Release is dispatched.
                    if contact.began || contact.moved {
                        state.released.push((contact, position));
                    } else {
                        state.finish(contact, release, &mut input);
                    }
                }
            }
            TouchPhase::Canceled => {
                if let Some(contact) = state.active.remove(&touch.id) {
                    state.finish(contact, PointerAction::Cancel, &mut input);
                }
            }
        }
    }
}

fn retire_touches(mut commands: Commands, mut state: ResMut<Touches>) {
    for entity in state.retired.drain(..) {
        commands.entity(entity).despawn();
    }
}

type Widgets<'w, 's> = Query<
    'w,
    's,
    (
        Entity,
        &'static ComputedNode,
        &'static UiGlobalTransform,
        &'static InheritedVisibility,
        &'static ComputedUiTargetCamera,
        &'static ComputedStackIndex,
        Option<&'static CalculatedClip>,
        Option<&'static Pickable>,
    ),
    (
        Or<(With<Button>, With<Slider>)>,
        Without<InteractionDisabled>,
    ),
>;

// Compare distances in physical pixels even when the button is animating.
fn expanded_hit(
    size: Vec2,
    transform: UiGlobalTransform,
    point: Vec2,
    minimum: f32,
) -> Option<(Vec2, f32)> {
    let local = transform.try_inverse()?.transform_point2(point);
    let scale = Vec2::new(
        transform.matrix2.x_axis.length(),
        transform.matrix2.y_axis.length(),
    );
    let offset = local.abs() * scale;
    let half = size * scale * 0.5;
    if offset.cmple(half.max(Vec2::splat(minimum * 0.5))).all() {
        Some((
            local / size,
            (offset - half).max(Vec2::ZERO).length_squared(),
        ))
    } else {
        None
    }
}

fn expand(
    camera: Single<(Entity, &Camera), With<IsDefaultUiCamera>>,
    pointers: Query<(&PointerId, &PointerLocation)>,
    mut hits: ResMut<Messages<PointerHits>>,
    mut cursor: Local<MessageCursor<PointerHits>>,
    widgets: Widgets,
    nodes: Query<(&ComputedStackIndex, Option<&Pickable>)>,
    parents: Query<&ChildOf>,
) {
    let (camera_entity, camera) = *camera;
    let Some(viewport) = camera.physical_viewport_rect() else {
        return;
    };
    let dpi = camera.target_scaling_factor().unwrap_or(1.);
    let order = camera.order as f32 + 0.5;
    let messages: Vec<_> = cursor
        .read(&hits)
        .filter(|hit| matches!(hit.pointer, PointerId::Touch(_)) && hit.order == order)
        .collect();
    let mut additions = Vec::new();
    for (&id, location) in &pointers {
        let PointerId::Touch(_) = id else { continue };
        let Some(location) = location.location() else {
            continue;
        };
        let point = location.position * dpi;
        if !viewport.as_rect().contains(point) {
            continue;
        }
        let point = point - viewport.min.as_vec2();
        let blocking = messages
            .iter()
            .filter(|hit| hit.pointer == id)
            .find_map(|hit| {
                hit.picks.iter().find_map(|(entity, hit)| {
                    let (stack, pickable) = nodes.get(*entity).ok()?;
                    (hit.camera == camera_entity && pickable.is_none_or(|p| p.should_block_lower))
                        .then_some((*entity, stack.0))
                })
            });
        // A direct hit on a control always wins, including its decorative descendants.
        if blocking.is_some_and(|(entity, _)| {
            std::iter::once(entity)
                .chain(parents.iter_ancestors(entity))
                .any(|ancestor| widgets.contains(ancestor))
        }) {
            continue;
        }
        let mut best = None;
        for (entity, node, transform, visible, target, stack, clip, pickable) in &widgets {
            if target.get() != Some(camera_entity)
                || !visible.get()
                || node.size().min_element() <= 0.
                || blocking.is_some_and(|(_, index)| stack.0 <= index)
                || clip.is_some_and(|clip| !clip.contains_point(point))
                || pickable.is_some_and(|p| !p.is_hoverable)
            {
                continue;
            }
            let Some((position, distance)) =
                expanded_hit(node.size(), *transform, point, MIN_TOUCH_DP * dpi)
            else {
                continue;
            };
            if best.as_ref().is_none_or(|(_, _, previous, index)| {
                distance < *previous || (distance == *previous && stack.0 > *index)
            }) {
                best = Some((entity, position, distance, stack.0));
            }
        }
        if let Some((entity, position, _, _)) = best {
            additions.push(PointerHits::new(
                id,
                vec![(
                    entity,
                    HitData::new(camera_entity, 0., Some(position.extend(0.)), None),
                )],
                order + 0.1,
            ));
        }
    }
    hits.write_batch(additions);
    cursor.clear(&hits);
}

#[test]
fn touch_target_uses_device_density_and_the_rendered_button_size() {
    let size = Vec2::new(140., 40.);
    let transform = UiGlobalTransform::from_scale(Vec2::splat(0.8));
    let minimum = MIN_TOUCH_DP * 3.;
    assert!(expanded_hit(size, transform, Vec2::new(0., 72.), minimum).is_some());
    assert!(expanded_hit(size, transform, Vec2::new(0., 73.), minimum).is_none());
    assert!(expanded_hit(size, transform, Vec2::new(73., 0.), minimum).is_none());
}

#[test]
fn fast_touch_tap_defers_release_and_uses_unique_pointer_ids() {
    use bevy::input::touch::TouchInput;

    let mut app = App::new();
    app.add_message::<WindowEvent>()
        .add_message::<PointerInput>()
        .init_resource::<bevy::picking::pointer::PointerMap>()
        .init_resource::<Touches>()
        .add_systems(
            First,
            touches.after(bevy::ecs::message::MessageUpdateSystems),
        )
        .add_systems(Last, retire_touches);
    let window = app
        .world_mut()
        .spawn((Window::default(), PrimaryWindow))
        .id();
    let tap = |phase, position| {
        WindowEvent::TouchInput(TouchInput {
            phase,
            position,
            window,
            force: None,
            id: 0,
        })
    };

    // Same-frame Started + Ended: Frame 1 emits Press only, keeping pointer alive.
    app.world_mut()
        .write_message(tap(TouchPhase::Started, Vec2::new(32., 32.)));
    app.world_mut()
        .write_message(tap(TouchPhase::Ended, Vec2::new(32., 32.)));
    app.update();
    let first_events: Vec<_> = app
        .world()
        .resource::<Messages<PointerInput>>()
        .iter_current_update_messages()
        .cloned()
        .collect();
    assert_eq!(first_events.len(), 1);
    assert!(matches!(
        first_events[0].action,
        PointerAction::Press(PointerButton::Primary)
    ));
    let first_id = first_events[0].pointer_id;
    assert_eq!(
        app.world_mut()
            .query::<&PointerId>()
            .iter(app.world())
            .count(),
        1
    );

    // Frame 2 emits Release and retires the pointer in Last.
    app.update();
    let second_events: Vec<_> = app
        .world()
        .resource::<Messages<PointerInput>>()
        .iter_current_update_messages()
        .cloned()
        .collect();
    assert_eq!(second_events.len(), 1);
    assert_eq!(second_events[0].pointer_id, first_id);
    assert!(matches!(
        second_events[0].action,
        PointerAction::Release(PointerButton::Primary)
    ));
    assert_eq!(
        app.world_mut()
            .query::<&PointerId>()
            .iter(app.world())
            .count(),
        0
    );

    // Next tap reusing Android touch.id = 0 gets a fresh monotonic PointerId.
    app.world_mut()
        .write_message(tap(TouchPhase::Started, Vec2::new(32., 32.)));
    app.update();
    let third_id = app
        .world()
        .resource::<Messages<PointerInput>>()
        .iter_current_update_messages()
        .next()
        .unwrap()
        .pointer_id;
    assert_ne!(third_id, first_id);
    app.world_mut().write_message(WindowEvent::AppLifecycle(
        bevy::window::AppLifecycle::WillSuspend,
    ));
    app.world_mut().write_message(WindowEvent::AppLifecycle(
        bevy::window::AppLifecycle::Suspended,
    ));
    app.update();
    let events = app.world().resource::<Messages<PointerInput>>();
    assert!(
        events
            .iter_current_update_messages()
            .any(|input| input.pointer_id == third_id
                && matches!(input.action, PointerAction::Cancel))
    );

    // A double interruption must not swallow the next tap. Losing focus
    // before that tap's deferred release must cancel it without activation.
    for phase in [TouchPhase::Started, TouchPhase::Ended] {
        app.world_mut().write_message(tap(phase, Vec2::splat(32.)));
    }
    app.update();
    app.world_mut()
        .write_message(WindowEvent::WindowFocused(bevy::window::WindowFocused {
            window,
            focused: false,
        }));
    app.update();
    let events = app.world().resource::<Messages<PointerInput>>();
    let mut actions = events.iter_current_update_messages().map(|e| e.action);
    assert!(matches!(actions.next(), Some(PointerAction::Cancel)));
    assert!(actions.next().is_none());
}

#[test]
fn stale_releases_preserve_other_pointers_and_do_not_rearm_cancelled_buttons() {
    use bevy::window::WindowFocused;
    let mut app = App::new();
    app.add_message::<WindowEvent>()
        .init_resource::<PointerState>()
        .init_resource::<bevy::picking::pointer::PointerMap>()
        .add_systems(PreUpdate, release_buttons);
    let world = app.world_mut();
    let window = world.spawn_empty().id();
    let target = RenderTarget::Window(WindowRef::Entity(window))
        .normalize(None)
        .unwrap();
    let [mouse, touch, stale, disabled] =
        std::array::from_fn(|_| world.spawn((Button, Pressed)).id());
    world.entity_mut(disabled).insert(InteractionDisabled);
    let child = world.spawn(ChildOf(touch)).id();
    for (pointer, entity) in [
        (PointerId::Mouse, mouse),
        (PointerId::Touch(1), child),
        (PointerId::Touch(2), disabled),
    ] {
        world.spawn(pointer);
        world
            .resource_mut::<PointerState>()
            .get_mut(pointer, PointerButton::Primary)
            .pressing
            .insert(
                entity,
                (
                    Location {
                        target: target.clone(),
                        position: Vec2::ZERO,
                    },
                    bevy::platform::time::Instant::now(),
                    HitData::new(window, 0., None, None),
                ),
            );
    }
    app.update();
    let pressed = |app: &App, entity| app.world().get::<Pressed>(entity).is_some();
    assert!(pressed(&app, mouse) && pressed(&app, touch));
    assert!(!pressed(&app, stale) && !pressed(&app, disabled));
    app.world_mut()
        .write_message(WindowEvent::WindowFocused(WindowFocused {
            window,
            focused: false,
        }));
    app.update();
    assert!(!pressed(&app, mouse) && pressed(&app, touch));
    app.world_mut().entity_mut(touch).remove::<Pressed>();
    app.update();
    assert!(!pressed(&app, touch));
}

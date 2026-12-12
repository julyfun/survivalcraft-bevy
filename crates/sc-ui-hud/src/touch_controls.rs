use sc_client::Session;
use sc_client::options::{Controls, Options};
use bevy::{
    picking::{
        events::PointerPress,
        pointer::{PointerAction, PointerButton, PointerId, PointerInput},
    },
    prelude::*,
    ui::CornerRadius,
    window::WindowFocused,
};

const HOLD_SECONDS: f64 = 0.2;
const DRAG_DISTANCE: f32 = 8.;
const PAD_SIZE: f32 = 34.;
const PAD_LABEL_SIZE: f32 = 9.77;

#[derive(Component)]
pub struct PadLabel;

#[derive(Component, Clone, Copy, PartialEq, Eq)]
pub enum Zone {
    View,
    Move,
    Look,
}

impl Zone {
    fn looks(self) -> bool {
        matches!(self, Self::View | Self::Look)
    }
}

struct Contact {
    id: PointerId,
    button: PointerButton,
    zone: Zone,
    start: f64,
    origin: Vec2,
    last: Vec2,
    started: bool,
    dragged: bool,
    digging: bool,
}

#[derive(Resource, Default)]
pub struct State {
    contacts: Vec<Contact>,
    look: Vec2,
    jump: bool,
    place: Option<Vec2>,
    dig_pressed: bool,
}

#[derive(Default)]
pub struct Frame {
    pub movement: Vec2,
    pub look: Vec2,
    pub jump: bool,
    pub dig: Option<Vec2>,
    pub dig_pressed: bool,
    pub place: Option<Vec2>,
}

impl State {
    pub fn frame(&mut self, enabled: bool) -> Frame {
        if !enabled {
            *self = Self::default();
            return Frame::default();
        }
        let mut frame = Frame {
            look: std::mem::take(&mut self.look),
            jump: std::mem::take(&mut self.jump),
            place: self.place.take(),
            dig_pressed: std::mem::take(&mut self.dig_pressed),
            ..Default::default()
        };
        for contact in &self.contacts {
            match contact.zone {
                Zone::Move => {
                    let drag = contact.last - contact.origin;
                    frame.movement = drag.normalize_or_zero()
                        * ((drag.length() - DRAG_DISTANCE) / 48.).clamp(0., 1.);
                }
                Zone::View if contact.digging => frame.dig = Some(contact.last),
                Zone::View | Zone::Look => {}
            }
        }
        frame
    }
}

fn press(
    event: On<PointerPress>,
    zones: Query<&Zone>,
    game: Res<Session>,
    options: Res<Options>,
    time: Res<Time<Real>>,
    mut state: ResMut<State>,
) {
    let Ok(&zone) = zones.get(event.entity) else {
        return;
    };
    if !game.playing
        || options.controls != Controls::Touch
        || state
            .contacts
            .iter()
            .any(|contact| contact.id == event.pointer.id || contact.zone == zone)
    {
        return;
    }
    state.contacts.push(Contact {
        id: event.pointer.id,
        button: event.button,
        zone,
        start: time.elapsed_secs_f64(),
        origin: event.pointer.position,
        last: event.pointer.position,
        started: false,
        dragged: false,
        digging: false,
    });
}

pub fn read(
    mut pointers: MessageReader<PointerInput>,
    mut focus: MessageReader<WindowFocused>,
    time: Res<Time<Real>>,
    mut state: ResMut<State>,
) {
    let state = &mut *state;
    if focus.read().any(|event| !event.focused) {
        *state = State::default();
    }
    let now = time.elapsed_secs_f64();
    for input in pointers.read() {
        let Some(index) = state
            .contacts
            .iter()
            .position(|contact| contact.id == input.pointer_id)
        else {
            continue;
        };
        let contact = &mut state.contacts[index];
        if !contact.started {
            contact.started =
                matches!(input.action, PointerAction::Press(button) if button == contact.button);
            continue;
        }
        match input.action {
            PointerAction::Move { .. } => {
                let position = input.location.position;
                let drag = position - contact.origin;
                if !contact.dragged && drag.length_squared() > DRAG_DISTANCE * DRAG_DISTANCE {
                    contact.dragged = true;
                    contact.last = contact.origin;
                }
                if contact.zone.looks() && contact.dragged {
                    state.look += position - contact.last;
                }
                contact.last = position;
            }
            PointerAction::Release(button) if button == contact.button => {
                if !contact.dragged && !contact.digging && now - contact.start < HOLD_SECONDS {
                    match contact.zone {
                        Zone::View => state.place = Some(input.location.position),
                        Zone::Move | Zone::Look => state.jump = true,
                    }
                }
                state.contacts.swap_remove(index);
            }
            PointerAction::Cancel => {
                state.contacts.swap_remove(index);
            }
            _ => {}
        }
    }
    for contact in &mut state.contacts {
        if contact.zone == Zone::View
            && !contact.dragged
            && !contact.digging
            && now - contact.start >= HOLD_SECONDS
        {
            contact.digging = true;
            state.dig_pressed = true;
        }
    }
}

pub fn setup(mut commands: Commands, layout: Res<crate::ui_layout::Settings>) {
    commands
        .spawn((
            Zone::View,
            Node {
                position_type: PositionType::Absolute,
                width: Val::Percent(100.),
                height: Val::Percent(100.),
                display: Display::None,
                ..default()
            },
            Pickable::IGNORE,
            GlobalZIndex(-1),
        ))
        .observe(press);
    for (zone, label) in [(Zone::Move, "Move"), (Zone::Look, "Look")] {
        let left = zone == Zone::Move;
        let small = Val::Px(6.);
        let square = CornerRadius::ZERO;
        let border_radius = if left {
            BorderRadius::new(small, CornerRadius::MAX, square, square)
        } else {
            BorderRadius::new(CornerRadius::MAX, small, square, square)
        };
        commands
            .spawn((
                zone,
                Node {
                    position_type: PositionType::Absolute,
                    left: if left { Val::Px(0.) } else { Val::Auto },
                    right: if left { Val::Auto } else { Val::Px(0.) },
                    bottom: Val::Px(0.),
                    width: Val::VMin(PAD_SIZE * layout.scale),
                    aspect_ratio: Some(1.),
                    align_items: AlignItems::End,
                    justify_content: JustifyContent::Center,
                    padding: UiRect::bottom(Val::Px(4.)),
                    // Match the border in the HUD's 64 px backpack sprite.
                    border: UiRect::all(Val::Px(4.)),
                    border_radius,
                    display: Display::None,
                    ..default()
                },
                Pickable::IGNORE,
                ZIndex(20),
                BackgroundColor(Color::srgba(0., 0., 0., 0.58)),
                BorderColor::all(Color::srgb_u8(120, 119, 106)),
            ))
            .with_child((
                PadLabel,
                Text::new(label),
                TextFont {
                    font_size: FontSize::VMin(PAD_LABEL_SIZE * layout.scale),
                    ..default()
                },
                TextLayout::no_wrap(),
                Pickable::IGNORE,
            ))
            .observe(press);
    }
}

pub fn display(
    game: Res<Session>,
    options: Res<Options>,
    layout: Res<crate::ui_layout::Settings>,
    mut zones: Query<(&Zone, &mut Node, &mut Pickable)>,
    mut labels: Query<&mut TextFont, With<PadLabel>>,
) {
    let visible = options.controls == Controls::Touch && crate::survival_hud::visible(&game);
    let pickable = if visible && game.playing && !game.just_entered {
        Pickable::default()
    } else {
        Pickable::IGNORE
    };
    for (zone, mut node, mut picking) in &mut zones {
        if *zone != Zone::View {
            // Viewport-relative UI units bypass Bevy's global UiScale.
            node.reborrow()
                .map_unchanged(|node| &mut node.width)
                .set_if_neq(Val::VMin(PAD_SIZE * layout.scale));
        }
        node.reborrow()
            .map_unchanged(|node| &mut node.display)
            .set_if_neq(if visible {
                Display::Flex
            } else {
                Display::None
            });
        picking.set_if_neq(pickable);
    }
    for mut font in &mut labels {
        font.reborrow()
            .map_unchanged(|font| &mut font.font_size)
            .set_if_neq(FontSize::VMin(PAD_LABEL_SIZE * layout.scale));
    }
}

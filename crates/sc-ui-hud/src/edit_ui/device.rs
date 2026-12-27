//! Program and dispenser controls inside the common electrical edit dialog.
use super::*;

const PAGE: usize = 64;

#[derive(Default)]
pub(super) struct Program {
    pub original: Vec<u8>,
    pub data: Vec<u8>,
    cursor: usize,
}

impl Program {
    pub fn new(data: Vec<u8>) -> Self {
        Self {
            original: data.clone(),
            data,
            cursor: 0,
        }
    }

    fn base(&self) -> usize {
        self.cursor / PAGE * PAGE
    }

    fn advance(&mut self, step: isize) {
        self.cursor = (self.cursor as isize + step).rem_euclid(self.data.len() as isize) as usize;
    }

    fn write(&mut self, value: u8) {
        self.data[self.cursor] = value;
        self.advance(1);
    }

    pub fn key(&mut self, event: &bevy::input::keyboard::KeyboardInput) {
        if self.data.is_empty() {
            return;
        }
        let row = if self.data.len() == 16 { 4 } else { 16 };
        match event.key_code {
            KeyCode::ArrowLeft => self.advance(-1),
            KeyCode::ArrowRight => self.advance(1),
            KeyCode::ArrowUp => self.advance(-row),
            KeyCode::ArrowDown => self.advance(row),
            KeyCode::Backspace => {
                self.advance(-1);
                self.data[self.cursor] = 0;
            }
            KeyCode::Delete => self.data[self.cursor] = 0,
            _ => {
                if let Some(text) = &event.text {
                    for digit in text.chars().filter_map(|c| c.to_digit(16)) {
                        self.write(digit as u8);
                    }
                }
            }
        }
    }
}

#[derive(Component)]
pub(super) struct Board;

#[derive(Component, Clone, Copy)]
pub enum Tile {
    Cell(usize),
    Row(usize),
    Page(isize),
    Address,
    Digit(u8),
    Shoot(bool),
    AcceptDrops,
}

impl State {
    pub(super) fn press(&mut self, tile: Tile) {
        let Some(draft) = &mut self.draft else { return };
        let p = &mut self.program;
        match (&mut draft.parameter, tile) {
            (Parameter::Dispenser { shoot, .. }, Tile::Shoot(value)) => *shoot = value,
            (Parameter::Dispenser { accepts_drops, .. }, Tile::AcceptDrops) => {
                *accepts_drops = !*accepts_drops
            }
            (Parameter::Program(_), Tile::Cell(offset)) => {
                p.cursor = p.base() + offset;
                if p.data.len() == 16 {
                    p.data[offset] = if p.data[offset] == 0 { 15 } else { 0 };
                }
            }
            (Parameter::Program(_), Tile::Page(delta)) => p.advance(delta * PAGE as isize),
            (Parameter::Program(_), Tile::Digit(value)) => p.write(value),
            _ => {}
        }
    }
}

fn layout(parent: &mut ChildSpawnerCommands, size: usize, locale: &I18n) {
    let mut tile = |action, x, y, w, h| {
        parent.spawn((
            action,
            rect(x, y, w, h),
            crate::ui::centered_text("", 18., h),
            TextColor(Color::WHITE),
            BackgroundColor(Color::NONE),
            Pickable::IGNORE,
        ));
    };
    if size == 0 {
        tile(Tile::Shoot(false), 55., 80., 190., 54.);
        tile(Tile::Shoot(true), 255., 80., 190., 54.);
        tile(Tile::AcceptDrops, 55., 149., 390., 54.);
        return;
    }
    if size == 16 {
        for i in 0..16 {
            tile(
                Tile::Cell(i),
                32. + (i % 4) as f32 * 145.,
                99. + (i / 4) as f32 * 49.,
                140.,
                44.,
            );
        }
    } else {
        for i in 0..PAGE {
            tile(
                Tile::Cell(i),
                54. + (i % 16) as f32 * 35.,
                116. + (i / 16) as f32 * 33.,
                32.,
                30.,
            );
        }
        for i in 0..4 {
            tile(Tile::Row(i), 20., 116. + i as f32 * 33., 32., 30.);
        }
        tile(Tile::Page(-1), 195., 258., 60., 38.);
        tile(Tile::Page(1), 385., 258., 60., 38.);
        tile(Tile::Address, 255., 258., 130., 38.);
    }
    for i in 0..16 {
        tile(Tile::Digit(i), 32. + f32::from(i) * 36., 311., 33., 43.);
    }
    let hint = if size == 16 {
        "ui-truth-hint"
    } else {
        "ui-bank-hint"
    };
    parent.spawn((
        rect(10., 63., 620., 23.),
        crate::ui::centered_text(&locale.text(hint), 16., 23.),
        TextColor(Color::WHITE),
        Pickable::IGNORE,
    ));
    if size == 256 {
        for i in 0..16 {
            parent.spawn((
                rect(54. + i as f32 * 35., 90., 32., 22.),
                crate::ui::centered_text(&format!("{i:X}"), 16., 22.),
                TextColor(Color::WHITE),
                Pickable::IGNORE,
            ));
        }
    }
}

pub(super) fn update(
    state: Res<State>,
    locale: Res<I18n>,
    mut commands: Commands,
    frame: Query<(Entity, &Part)>,
    board: Query<Entity, With<Board>>,
    mut tiles: Query<(&Tile, &mut Text, &mut BackgroundColor)>,
) {
    let p = &state.program;
    let parameter = state.draft.as_ref().map(|d| d.parameter);
    let size = match parameter {
        Some(Parameter::Program(_)) if !p.data.is_empty() => p.data.len(),
        Some(Parameter::Dispenser { .. }) => 0,
        _ => {
            for entity in &board {
                commands.entity(entity).despawn();
            }
            return;
        }
    };
    if board.is_empty() {
        if let Some((entity, _)) = frame.iter().find(|(_, part)| **part == Part::Frame) {
            commands.entity(entity).with_children(|parent| {
                parent
                    .spawn((
                        Board,
                        Node {
                            position_type: PositionType::Absolute,
                            width: Val::Percent(100.),
                            height: Val::Percent(100.),
                            ..default()
                        },
                        Pickable::IGNORE,
                    ))
                    .with_children(|parent| layout(parent, size, &locale));
            });
        }
        return;
    }
    let button = Color::srgb_u8(81, 79, 72);
    let selected = Color::srgb_u8(31, 121, 1);
    for (tile, mut text, mut bg) in &mut tiles {
        let (label, color) = match *tile {
            Tile::Cell(i) => {
                let index = p.base() + i;
                let value = p.data[index];
                let label = if size == 16 {
                    format!("{i:04b}   >   {value:X}")
                } else {
                    format!("{value:X}")
                };
                let color = if index == p.cursor {
                    selected
                } else {
                    Color::srgb_u8(34, 33, 30)
                };
                (label, color)
            }
            Tile::Row(i) => (format!("{:X}", p.base() / 16 + i), Color::NONE),
            Tile::Page(delta) => (if delta < 0 { "<" } else { ">" }.to_owned(), button),
            Tile::Address => (
                format!("{:02X} = {:X}", p.cursor, p.data[p.cursor]),
                Color::NONE,
            ),
            Tile::Digit(i) => (format!("{i:X}"), button),
            Tile::Shoot(mode) => {
                let active =
                    matches!(parameter, Some(Parameter::Dispenser { shoot, .. }) if shoot == mode);
                let key = if mode {
                    "ui-dispenser-shoot"
                } else {
                    "ui-dispenser-drop"
                };
                (locale.text(key), if active { selected } else { button })
            }
            Tile::AcceptDrops => {
                let active = matches!(
                    parameter,
                    Some(Parameter::Dispenser {
                        accepts_drops: true,
                        ..
                    })
                );
                let check = if active { "[X]" } else { "[ ]" };
                (
                    format!("{check}  {}", locale.text("ui-dispenser-accept")),
                    if active { selected } else { button },
                )
            }
        };
        sc_i18n::native_fonts::set_text(&mut text, &label);
        bg.set_if_neq(BackgroundColor(color));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn editor(value: u32) -> State {
        let Some(Editor::Parameter(draft)) = held(0, Slot { value, count: 1 }) else {
            panic!()
        };
        State {
            draft: Some(draft),
            program: Program::new(vec![
                0;
                sc_world::electric_parameter::program_size(value)
                    .unwrap_or(0)
            ]),
            ..default()
        }
    }

    #[test]
    fn bank_addresses_wrap_and_truth_cells_allow_analog_values() {
        let mut state = editor(186);
        state.press(Tile::Page(-1));
        state.press(Tile::Cell(63));
        state.press(Tile::Digit(13));
        assert_eq!(state.program.data[255], 13);
        assert_eq!(state.program.original[255], 0);
        assert_eq!(state.program.cursor, 0);
        let mut state = editor(188);
        state.press(Tile::Cell(13));
        assert_eq!(state.program.data[13], 15);
        state.press(Tile::Digit(7));
        assert_eq!(state.program.data[13], 7);
    }

    #[test]
    fn dispenser_switches_preserve_facing() {
        let value = 216 | (5 << 14);
        let mut state = editor(value);
        state.press(Tile::Shoot(true));
        state.press(Tile::AcceptDrops);
        assert_eq!(
            state.draft.unwrap().parameter.apply(value),
            Some(value | (24 << 14))
        );
    }
}

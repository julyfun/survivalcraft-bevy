//! Four independent native text inputs and an optional, inert URL.
use super::*;
use crate::inventory_skin::Skin;
use bevy::{
    input_focus::{
        FocusCause, InputFocus,
        tab_navigation::{TabGroup, TabIndex},
    },
    text::{EditableText, EditableTextFilter, TextCursorStyle, TextEdit},
    ui_widgets::TextInput,
};
use sc_world::sign::{LINE_LEN, SignData, URL_LEN};

const URL: usize = 4;
const COLORS: [[u8; 3]; 8] = [
    [0, 0, 0],
    [140, 0, 0],
    [0, 112, 0],
    [0, 0, 96],
    [160, 0, 128],
    [0, 112, 112],
    [160, 112, 0],
    [180, 180, 180],
];

#[derive(Default)]
pub(super) struct DraftText {
    pub original: SignData,
    pub text: SignData,
    pub url: bool,
    opening: bool,
    submit: bool,
}

impl DraftText {
    pub fn new(client: &Client, cell: [i32; 3]) -> Self {
        let original = client
            .signs
            .iter()
            .find(|(p, _)| *p == cell)
            .map(|(_, data)| data.clone())
            .unwrap_or_default();
        Self {
            text: original.clone(),
            original,
            opening: true,
            ..default()
        }
    }

    fn field(&mut self, i: usize) -> &mut String {
        if i == URL {
            &mut self.text.url
        } else {
            &mut self.text.lines[i]
        }
    }
}

#[derive(Component)]
pub struct Entry(pub usize);
#[derive(Component)]
pub enum Button {
    Color(usize),
    Switch,
    Copy,
}
#[derive(Component)]
pub(super) enum Page {
    Lines,
    Url,
    Switch,
}
#[derive(Component)]
pub(super) struct Swatch(usize);
#[derive(Component)]
pub(super) struct SwitchLabel;

fn entry(parent: &mut ChildSpawnerCommands, index: usize, node: Node) {
    parent.spawn((
        Entry(index),
        TabIndex(index as i32),
        TextInput,
        EditableText {
            max_characters: Some(if index == URL { URL_LEN } else { LINE_LEN }),
            ..default()
        },
        EditableTextFilter::new(sc_world::sign::field_character),
        TextCursorStyle::default(),
        TextFont::from_font_size(24.),
        TextColor(Color::WHITE),
        TextLayout::no_wrap(),
        Node {
            padding: UiRect::axes(Val::Px(10.), Val::Px(9.)),
            border: UiRect::all(Val::Px(2.)),
            overflow: Overflow::clip(),
            align_items: AlignItems::Center,
            ..node
        },
        BackgroundColor(Color::srgba_u8(0, 0, 0, 192)),
        BorderColor::all(Color::srgb_u8(128, 128, 128)),
    ));
}

pub(super) fn editor(parent: &mut ChildSpawnerCommands) {
    let hidden = |x, y, w, h| Node {
        display: Display::None,
        ..rect(x, y, w, h)
    };
    parent
        .spawn((Page::Lines, TabGroup::modal(), hidden(30., 72., 540., 256.)))
        .with_children(|lines| {
            for i in 0..4 {
                let y = i as f32 * 64.;
                lines.spawn((
                    sc_i18n::i18n::Localized(
                        ["ui-sign-1", "ui-sign-2", "ui-sign-3", "ui-sign-4"][i],
                    ),
                    crate::ui::text("", 18.),
                    bevy::text::LineHeight::Px(50.),
                    TextColor(Color::srgb_u8(150, 150, 150)),
                    rect(0., y + 5., 70., 50.),
                    Pickable::IGNORE,
                ));
                entry(lines, i, rect(70., y + 5., 360., 50.));
                lines
                    .spawn((Button::Color(i), rect(450., y, 70., 60.), Pickable::IGNORE))
                    .with_children(|b| {
                        b.spawn((Skin("vital-button"), Pickable::IGNORE));
                        b.spawn((
                            Swatch(i),
                            rect(19., 14., 32., 32.),
                            BackgroundColor(Color::BLACK),
                            Pickable::IGNORE,
                        ));
                    });
            }
        });
    parent
        .spawn((Page::Url, TabGroup::modal(), hidden(0., 70., 600., 260.)))
        .with_children(|url| {
            url.spawn((
                sc_i18n::i18n::Localized("ui-sign-hint"),
                crate::ui::centered_text("", 18., 25.),
                TextColor(Color::srgb_u8(160, 160, 160)),
                rect(20., 5., 560., 56.),
                Pickable::IGNORE,
            ));
            entry(url, URL, rect(60., 83., 480., 50.));
            url.spawn((Button::Copy, rect(220., 160., 160., 60.), Pickable::IGNORE))
                .with_children(|b| {
                    b.spawn((Skin("vital-ok"), Pickable::IGNORE));
                    b.spawn((
                        sc_i18n::i18n::Localized("ui-sign-copy"),
                        crate::ui::centered_text("", 24., 60.),
                        TextColor(Color::WHITE),
                        rect(0., 0., 160., 60.),
                        Pickable::IGNORE,
                    ));
                });
        });
    parent
        .spawn((
            Page::Switch,
            Button::Switch,
            hidden(220., 345., 160., 60.),
            Pickable::IGNORE,
        ))
        .with_children(|b| {
            b.spawn((Skin("vital-ok"), Pickable::IGNORE));
            b.spawn((
                SwitchLabel,
                crate::ui::centered_text("", 24., 60.),
                TextColor(Color::WHITE),
                rect(0., 0., 160., 60.),
                Pickable::IGNORE,
            ));
        });
}

#[derive(bevy::ecs::system::SystemParam)]
pub struct Form<'w, 's> {
    focus: ResMut<'w, InputFocus>,
    inputs: Query<'w, 's, (Entity, &'static Entry, &'static mut EditableText)>,
    buttons: Query<
        'w,
        's,
        (
            &'static Button,
            &'static ComputedNode,
            &'static UiGlobalTransform,
        ),
    >,
}

impl Form<'_, '_> {
    fn focus(&mut self, index: usize) {
        if let Some((entity, _, _)) = self.inputs.iter().find(|(_, entry, _)| entry.0 == index) {
            self.focus.set(entity, FocusCause::Navigated);
        }
    }

    pub(super) fn press(&mut self, draft: &mut DraftText, point: Vec2) {
        let Some((button, _, _)) = self
            .buttons
            .iter()
            .find(|(_, n, t)| n.size().min_element() > 0. && n.contains_point(**t, point))
        else {
            return;
        };
        match *button {
            Button::Color(i) => {
                if self
                    .inputs
                    .iter()
                    .any(|(_, entry, text)| entry.0 == URL && !text.value().to_string().is_empty())
                {
                    return;
                }
                let color = &mut draft.text.colors[i];
                let index = COLORS.iter().position(|c| c == color).unwrap_or(0);
                *color = COLORS[(index + 1) % COLORS.len()];
                self.focus(i);
            }
            Button::Switch => {
                draft.url = !draft.url;
                self.focus(if draft.url { URL } else { 0 });
            }
            Button::Copy => {
                self.focus(URL);
                if let Some((_, _, mut text)) =
                    self.inputs.iter_mut().find(|(_, entry, _)| entry.0 == URL)
                {
                    text.queue_edit(TextEdit::SelectAll);
                    text.queue_edit(TextEdit::Copy);
                }
            }
        }
    }

    pub(super) fn input(
        &mut self,
        draft: &mut DraftText,
        keys: &mut ButtonInput<KeyCode>,
        accept: bool,
    ) -> bool {
        if draft.opening {
            for (_, entry, mut text) in &mut self.inputs {
                // Keep the editor's configured font stack and layout styles across opens.
                text.clear();
                text.editor_mut().set_text(draft.field(entry.0).as_str());
                text.queue_edit(TextEdit::TextEnd(false));
            }
            self.focus(0);
            draft.opening = false;
            return false;
        }
        // Clicking a non-input button can clear focus after the page switch.
        // Keep keyboard and IME events directed at a visible field.
        let focused = self
            .focus
            .get()
            .and_then(|id| self.inputs.get(id).ok())
            .map(|(_, entry, _)| entry.0);
        if !focused.is_some_and(|i| (i == URL) == draft.url) {
            self.focus(if draft.url { URL } else { 0 });
        }
        if self.inputs.iter().any(|(_, _, text)| text.is_composing()) {
            keys.clear_just_pressed(KeyCode::Escape);
            return false;
        }
        if keys.any_just_pressed([KeyCode::Enter, KeyCode::NumpadEnter]) {
            keys.clear_just_pressed(KeyCode::Enter);
            keys.clear_just_pressed(KeyCode::NumpadEnter);
            if keys.any_pressed([KeyCode::ControlLeft, KeyCode::ControlRight]) {
                draft.submit = true;
            } else if !draft.url {
                self.focus(focused.map_or(0, |i| (i + 1) % 4));
            }
        }
        draft.submit |= accept;
        // Native text input applies queued edits and IME commits during PostUpdate.
        if !draft.submit
            || self
                .inputs
                .iter()
                .any(|(_, _, t)| !t.pending_edits.is_empty() || t.pending_paste.is_some())
        {
            return false;
        }
        for (_, entry, text) in &self.inputs {
            *draft.field(entry.0) = text.value().to_string();
        }
        true
    }
}

pub(super) fn update(
    state: Res<State>,
    locale: Res<I18n>,
    mut focus: ResMut<InputFocus>,
    mut pages: Query<(&Page, &mut Node)>,
    mut fields: Query<(Entity, &mut BorderColor), With<Entry>>,
    mut colors: Query<(&Swatch, &mut BackgroundColor)>,
    mut labels: Query<&mut Text, With<SwitchLabel>>,
) {
    let writing = state.writing();
    for (page, mut node) in &mut pages {
        let show = writing
            && match page {
                Page::Lines => !state.sign.url,
                Page::Url => state.sign.url,
                Page::Switch => true,
            };
        let display = if show { Display::Flex } else { Display::None };
        if node.display != display {
            node.display = display;
        }
    }
    if !writing {
        if focus.get().is_some_and(|entity| fields.contains(entity)) {
            focus.clear();
        }
        return;
    }
    for (entity, mut border) in &mut fields {
        let color = if focus.get() == Some(entity) {
            Color::WHITE
        } else {
            Color::srgb_u8(128, 128, 128)
        };
        border.set_if_neq(BorderColor::all(color));
    }
    for (i, mut bg) in &mut colors {
        let [r, g, b] = state.sign.text.colors[i.0];
        bg.set_if_neq(BackgroundColor(Color::srgb_u8(r, g, b)));
    }
    for mut label in &mut labels {
        let name = if state.sign.url {
            "ui-sign-lines"
        } else {
            "ui-sign-url"
        };
        sc_i18n::native_fonts::set_text(&mut label, &locale.text(name));
    }
}

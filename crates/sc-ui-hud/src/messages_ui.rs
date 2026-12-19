//! HUD message queue, reverse pruning, six-second blink, byte fade, and expandable chat composer.
use crate::ui::frontend;
use bevy::{
    input_focus::InputFocus,
    picking::events::PointerClick,
    prelude::*,
    text::{EditableText, LineBreak, TextCursorStyle},
    ui_widgets::{Activate, Button, ScrollArea, TextInput},
};
use sc_client::{
    Page, Session,
    bridge::{ChatInputState, PlatformTextHooks, PlatformTextResult},
    chat::{ChatKind, ChatLog},
    client::Client,
    options::Options,
};
use sc_i18n::i18n::I18n;
use sc_world::{
    chat::parse_composer,
    protocol::{ChatScope, Intent},
};
use serde::{Deserialize, Serialize};

#[derive(Component)]
pub struct Panel;
#[derive(Component)]
pub struct Line(usize);
#[derive(Component)]
pub struct LineAvatar;
#[derive(Component)]
pub struct LineText;
#[derive(Component)]
pub struct ChatBackdrop;
#[derive(Component)]
pub struct ChatDrawer;
#[derive(Component)]
pub struct ChatScroll;
#[derive(Component)]
pub struct ChatMessages;
#[derive(Component)]
pub struct ChatInput;
#[derive(Component)]
pub struct ChatSend;
#[derive(Component)]
pub struct ChatError;

const MESSAGE_GAP: f32 = 3.;

#[derive(Resource, Default)]
pub struct ChatComposer {
    pub open: bool,
    requested_open: bool,
    pub closed_this_frame: bool,
    pub opened_this_frame: bool,
    pub draft: String,
    pub error: Option<&'static str>,
    rendered_epoch: u64,
    rendered_total: u64,
    stick_to_bottom: u8,
    pending_submit: bool,
    pending_capture_draft: bool,
    native_active: bool,
}

impl ChatComposer {
    pub fn request_open(&mut self) {
        self.requested_open = true;
    }

    pub fn blocks(&self) -> bool {
        self.open || self.closed_this_frame || self.opened_this_frame
    }

    pub fn reset(&mut self, hooks: Option<&PlatformTextHooks>) {
        if self.native_active
            && let Some(hooks) = hooks
        {
            (hooks.dismiss)();
        }
        *self = Self::default();
    }

    fn enter(&mut self, focus: &mut Option<ResMut<InputFocus>>, input_entity: Option<Entity>, sync: &mut ChatInputState) {
        self.open = true;
        self.requested_open = false;
        self.opened_this_frame = true;
        self.closed_this_frame = false;
        self.error = None;
        self.pending_capture_draft = false;
        self.stick_to_bottom = 2;
        sync.open = true;
        sync.opened_this_frame = true;
        sync.closed_this_frame = false;
        if let (Some(focus), Some(entity)) = (focus.as_deref_mut(), input_entity) {
            focus.set(entity, bevy::input_focus::FocusCause::Navigated);
        }
    }

    fn exit(
        &mut self,
        clear_draft: bool,
        focus: &mut Option<ResMut<InputFocus>>,
        input_entity: Option<Entity>,
        sync: &mut ChatInputState,
        hooks: Option<&PlatformTextHooks>,
    ) {
        if self.native_active {
            if let Some(hooks) = hooks {
                (hooks.dismiss)();
            }
            self.native_active = false;
        }
        self.open = false;
        self.requested_open = false;
        self.pending_submit = false;
        self.closed_this_frame = true;
        self.error = None;
        if clear_draft {
            self.draft.clear();
        }
        sync.open = false;
        sync.closed_this_frame = true;
        if let (Some(focus), Some(entity)) = (focus.as_deref_mut(), input_entity)
            && focus.get() == Some(entity)
        {
            focus.clear();
        }
    }

    fn submit(
        &mut self,
        raw: &str,
        client: &mut Client,
        focus: &mut Option<ResMut<InputFocus>>,
        input_entity: Option<Entity>,
        sync: &mut ChatInputState,
        hooks: Option<&PlatformTextHooks>,
    ) {
        self.draft = raw.replace(['\r', '\n'], " ");
        if self.draft.trim().is_empty() {
            self.exit(true, focus, input_entity, sync, hooks);
            return;
        }
        match parse_composer(&self.draft) {
            Ok((target, text)) => {
                if text.is_empty() {
                    self.exit(true, focus, input_entity, sync, hooks);
                    return;
                }
                if client.try_queue(Intent::Chat { target, text }) {
                    self.exit(true, focus, input_entity, sync, hooks);
                } else {
                    self.error = Some("ui-chat-send-failed");
                }
            }
            Err(code) => {
                self.error = Some(match code {
                    "chat:whisper_syntax" => "ui-chat-whisper-syntax",
                    "chat:invalid_target" => "ui-chat-invalid-target",
                    "chat:too_long" => "ui-chat-too-long",
                    _ => "ui-chat-empty",
                });
            }
        }
    }
}

fn use_native_dialog(options: Option<&Options>) -> bool {
    cfg!(any(target_os = "android", target_os = "ios"))
        || (cfg!(all(target_arch = "wasm32", feature = "web-preview"))
            && options.is_some_and(|o| o.controls == sc_client::options::Controls::Touch))
}

pub fn setup(mut commands: Commands) {
    commands
        .spawn((
            ChatBackdrop,
            Node {
                position_type: PositionType::Absolute,
                width: Val::Percent(100.),
                height: Val::Percent(100.),
                display: Display::None,
                ..default()
            },
            ZIndex(109),
            BackgroundColor(Color::NONE),
        ))
        .observe(backdrop_click);
    commands
        .spawn((
            Panel,
            Node {
                position_type: PositionType::Absolute,
                left: Val::Px(140.),
                right: Val::Px(140.),
                bottom: Val::Px(120.),
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::Center,
                ..default()
            },
            crate::ui::MESSAGE_OVERLAY,
            Visibility::Hidden,
            Pickable::IGNORE,
        ))
        .with_children(|p| {
            for i in 0..3 {
                p.spawn((
                    Line(i),
                    Node {
                        flex_direction: FlexDirection::Row,
                        justify_content: JustifyContent::Center,
                        align_items: AlignItems::Center,
                        column_gap: Val::Px(6.),
                        max_width: Val::Percent(100.),
                        display: Display::None,
                        ..default()
                    },
                    Pickable::IGNORE,
                ))
                .with_children(|row| {
                    let (image, mut node) = frontend::avatar_head(default(), 24.);
                    node.display = Display::None;
                    row.spawn((LineAvatar, image, node, Pickable::IGNORE));
                    row.spawn((
                        LineText,
                        Text::new(""),
                        TextFont::from_font_size(24.),
                        message_text_layout(Justify::Center),
                        crate::ui::text_effects::TextOutline::with_shadow(),
                        Node {
                            min_width: Val::Px(0.),
                            flex_shrink: 1.,
                            ..default()
                        },
                        Pickable::IGNORE,
                    ));
                });
            }
            p.spawn((
                ChatDrawer,
                Node {
                    width: Val::Percent(100.),
                    max_height: Val::Px(280.),
                    padding: UiRect::all(Val::Px(8.)),
                    row_gap: Val::Px(6.),
                    flex_direction: FlexDirection::Column,
                    border: UiRect::all(Val::Px(2.)),
                    border_radius: BorderRadius::all(Val::Px(6.)),
                    display: Display::None,
                    ..default()
                },
                BackgroundColor(Color::srgba(0., 0., 0., 0.55)),
                BorderColor::all(Color::srgb_u8(120, 119, 106)),
            ))
            .with_children(|drawer| {
                drawer
                    .spawn(Node {
                        width: Val::Percent(100.),
                        height: Val::Px(190.),
                        min_height: Val::Px(80.),
                        flex_shrink: 1.,
                        overflow: Overflow::clip(),
                        ..default()
                    })
                    .with_children(|box_node| {
                        let scroll = frontend::scroll_area_with_padding(
                            box_node,
                            UiRect::axes(Val::Px(6.), Val::Px(4.)),
                            |scroll| {
                                scroll.spawn((
                                    ChatMessages,
                                    Node {
                                        width: Val::Percent(100.),
                                        flex_direction: FlexDirection::Column,
                                        flex_shrink: 0.,
                                        margin: UiRect::top(Val::Auto),
                                        row_gap: Val::Px(MESSAGE_GAP),
                                        ..default()
                                    },
                                    Pickable::IGNORE,
                                ));
                            },
                        );
                        box_node
                            .commands()
                            .entity(scroll)
                            .insert((ChatScroll, ScrollArea));
                    });
                drawer.spawn((
                    ChatError,
                    Text::new(""),
                    TextFont::from_font_size(14.),
                    TextColor(Color::srgb(1., 0.45, 0.45)),
                    Node {
                        display: Display::None,
                        ..default()
                    },
                    Pickable::IGNORE,
                ));
                drawer
                    .spawn(Node {
                        width: Val::Percent(100.),
                        column_gap: Val::Px(6.),
                        align_items: AlignItems::Center,
                        flex_shrink: 0.,
                        ..default()
                    })
                    .with_children(|row| {
                        row.spawn((
                            ChatInput,
                            TextInput,
                            EditableText::new(""),
                            TextCursorStyle::default(),
                            TextFont::from_font_size(18.),
                            TextColor(Color::WHITE),
                            Node {
                                flex_grow: 1.,
                                min_width: Val::Px(0.),
                                height: Val::Px(36.),
                                padding: UiRect::horizontal(Val::Px(8.)),
                                border: UiRect::all(Val::Px(2.)),
                                align_items: AlignItems::Center,
                                ..default()
                            },
                            BackgroundColor(Color::srgba_u8(16, 18, 16, 200)),
                            BorderColor::all(Color::srgb_u8(120, 119, 106)),
                        ));
                        row.spawn((
                            ChatSend,
                            Button,
                            frontend::button(76., 36., frontend::ButtonStyle::Neutral),
                        ))
                        .with_children(|b| frontend::label(b, "ui-chat-send", 16.))
                        .observe(send_clicked);
                    });
            });
        });
}

fn discard_pending_input(editable: &mut EditableText) {
    editable.pending_paste = None;
    editable.pending_edits.clear();
}

fn backdrop_click(
    event: On<PointerClick>,
    mut composer: ResMut<ChatComposer>,
    mut sync: ResMut<ChatInputState>,
    mut focus: Option<ResMut<InputFocus>>,
    mut input_q: Query<(Entity, &mut EditableText), With<ChatInput>>,
    hooks: Option<Res<PlatformTextHooks>>,
) {
    if event.button != bevy::picking::pointer::PointerButton::Primary || !composer.open {
        return;
    }
    let entity = if let Some((entity, mut editable)) = input_q.iter_mut().next() {
        editable.pending_paste = None;
        composer.pending_capture_draft = true;
        Some(entity)
    } else {
        None
    };
    composer.exit(false, &mut focus, entity, &mut sync, hooks.as_deref());
}

fn send_clicked(
    _event: On<Activate>,
    mut composer: ResMut<ChatComposer>,
    inputs: Query<&EditableText, With<ChatInput>>,
) {
    if !composer.open || inputs.iter().next().is_some_and(EditableText::is_composing) {
        return;
    }
    composer.pending_submit = true;
}

pub fn clear_frame_flags(
    mut composer: ResMut<ChatComposer>,
    mut sync: ResMut<ChatInputState>,
) {
    composer.closed_this_frame = false;
    composer.opened_this_frame = false;
    sync.closed_this_frame = false;
    sync.opened_this_frame = false;
}

#[allow(clippy::too_many_arguments)]
pub fn input(
    game: Res<Session>,
    mut keys: ResMut<ButtonInput<KeyCode>>,
    options: Option<Res<Options>>,
    mut client: ResMut<Client>,
    mut composer: ResMut<ChatComposer>,
    mut sync: ResMut<ChatInputState>,
    mut focus: Option<ResMut<InputFocus>>,
    mut inputs: Query<(Entity, &mut EditableText), With<ChatInput>>,
    editor: Option<Res<crate::edit_ui::State>>,
    stats: Option<Res<crate::vital_stats_ui::DialogState>>,
    category: Option<Res<crate::creative_ui::CategoryDialog>>,
    hooks: Option<Res<PlatformTextHooks>>,
    locale: Option<Res<I18n>>,
) {
    let input_entity = inputs.iter().next().map(|(e, _)| e);

    let can_chat = game.started && game.world_view_animating() && client.connected;
    let other_modal = editor.as_deref().is_some_and(crate::edit_ui::State::blocks)
        || stats.as_deref().is_some_and(crate::vital_stats_ui::DialogState::open)
        || category.as_deref().is_some_and(|d| d.open);
    if !can_chat || other_modal {
        if composer.open || composer.native_active {
            if !composer.native_active
                && let Some((_, mut editable)) = inputs.iter_mut().next()
            {
                editable.pending_paste = None;
                composer.pending_capture_draft = true;
            }
            composer.exit(false, &mut focus, input_entity, &mut sync, hooks.as_deref());
        }
        composer.requested_open = false;
        return;
    }

    if composer.native_active
        && let Some(hooks) = hooks.as_deref()
        && let Some((result, text)) = (hooks.take)()
    {
        composer.native_active = false;
        match result {
            PlatformTextResult::Commit => {
                composer.submit(&text, &mut client, &mut focus, input_entity, &mut sync, Some(hooks));
                if composer.open {
                    if let (Some(focus), Some(entity)) = (focus.as_deref_mut(), input_entity) {
                        focus.set(entity, bevy::input_focus::FocusCause::Navigated);
                    }
                    if let Some((_, mut editable)) = inputs.iter_mut().next() {
                        editable.editor_mut().set_text(&composer.draft);
                    }
                }
            }
            PlatformTextResult::Cancel => {
                composer.exit(false, &mut focus, input_entity, &mut sync, Some(hooks));
            }
        }
        return;
    }

    let enter_pressed = options
        .as_deref()
        .map_or_else(
            || keys.any_just_pressed([KeyCode::Enter, KeyCode::NumpadEnter]),
            |o| o.keybindings.just_pressed(sc_client::keybindings::CHAT, &keys),
        );
    let wants_open = composer.requested_open || (!composer.open && game.playing && enter_pressed);
    if wants_open && !composer.open {
        keys.clear_just_pressed(KeyCode::Enter);
        keys.clear_just_pressed(KeyCode::NumpadEnter);
        if use_native_dialog(options.as_deref())
            && let Some(hooks) = hooks.as_deref()
            && let Some(locale) = locale.as_deref()
        {
            composer.requested_open = false;
            if (hooks.open)(
                &locale.text("ui-chat-button"),
                &composer.draft,
                false,
                &locale.text("ui-chat-send"),
                &locale.text("ui-server-cancel"),
            ) {
                composer.native_active = true;
                composer.enter(&mut focus, None, &mut sync);
            }
            return;
        }
        composer.enter(&mut focus, input_entity, &mut sync);
        if let Some((_, mut editable)) = inputs.iter_mut().next() {
            discard_pending_input(&mut editable);
            editable.editor_mut().set_text(&composer.draft);
        }
        return;
    }

    if !composer.open {
        return;
    }
    if keys.clear_just_pressed(KeyCode::Escape) {
        if let Some((_, mut editable)) = inputs.iter_mut().next() {
            editable.pending_paste = None;
            composer.pending_capture_draft = true;
        }
        composer.exit(false, &mut focus, input_entity, &mut sync, hooks.as_deref());
        return;
    }
    if let Some((_, mut editable)) = inputs.iter_mut().next() {
        let composing = editable.is_composing();
        let current = editable.value().to_string();
        if current.contains(['\r', '\n']) {
            let cleaned = current.replace(['\r', '\n'], " ");
            editable.editor_mut().set_text(&cleaned);
            composer.draft = cleaned;
        } else {
            composer.draft = current;
        }
        if !composing && keys.any_just_pressed([KeyCode::Enter, KeyCode::NumpadEnter]) {
            keys.clear_just_pressed(KeyCode::Enter);
            keys.clear_just_pressed(KeyCode::NumpadEnter);
            composer.pending_submit = true;
        }
    }
}

pub fn apply_submit(
    mut composer: ResMut<ChatComposer>,
    mut sync: ResMut<ChatInputState>,
    mut client: ResMut<Client>,
    mut focus: Option<ResMut<InputFocus>>,
    mut inputs: Query<(Entity, &mut EditableText), With<ChatInput>>,
    hooks: Option<Res<PlatformTextHooks>>,
) {
    if std::mem::take(&mut composer.pending_capture_draft)
        && !composer.open
        && let Some((_, mut editable)) = inputs.iter_mut().next()
    {
        editable.pending_paste = None;
        composer.draft = editable.value().to_string().replace(['\r', '\n'], " ");
    }
    if !composer.pending_submit || !composer.open || composer.native_active {
        composer.pending_submit = false;
        return;
    }
    let (entity, raw) = match inputs.iter_mut().next() {
        Some((_, t))
            if t.is_composing() || t.pending_paste.is_some() || !t.pending_edits.is_empty() =>
        {
            return;
        }
        Some((e, t)) => (Some(e), t.value().to_string()),
        None => (None, composer.draft.clone()),
    };
    composer.pending_submit = false;
    composer.submit(&raw, &mut client, &mut focus, entity, &mut sync, hooks.as_deref());
    if (!composer.open || raw.contains(['\r', '\n']))
        && let Some((_, mut text)) = inputs.iter_mut().next()
    {
        if !composer.open {
            discard_pending_input(&mut text);
        }
        if text.value() != composer.draft.as_str() {
            text.editor_mut().set_text(&composer.draft);
        }
    }
}

type BackdropNodes<'w, 's> = Query<
    'w,
    's,
    &'static mut Node,
    (With<ChatBackdrop>, Without<Line>, Without<ChatDrawer>, Without<ChatError>),
>;
type DrawerNodes<'w, 's> = Query<
    'w,
    's,
    &'static mut Node,
    (With<ChatDrawer>, Without<Line>, Without<ChatBackdrop>, Without<ChatError>),
>;
type ErrorLabels<'w, 's> = Query<
    'w,
    's,
    (&'static mut Text, &'static mut Node),
    (With<ChatError>, Without<Line>, Without<ChatBackdrop>, Without<ChatDrawer>),
>;
type LineAvatars<'w, 's> = Query<
    'w,
    's,
    (&'static mut ImageNode, &'static mut Node),
    (
        With<LineAvatar>,
        Without<Line>,
        Without<ChatBackdrop>,
        Without<ChatDrawer>,
        Without<ChatError>,
    ),
>;
type LineTexts<'w, 's> = Query<
    'w,
    's,
    (
        &'static mut Text,
        &'static mut TextColor,
        &'static mut TextShadow,
    ),
    (With<LineText>, Without<ChatError>),
>;
type ToastLines<'w, 's> = (
    Query<'w, 's, (&'static Line, &'static mut Node, &'static Children)>,
    LineAvatars<'w, 's>,
    LineTexts<'w, 's>,
);

fn message_text_layout(justify: Justify) -> TextLayout {
    TextLayout::new(justify, LineBreak::WordOrCharacter)
}

#[allow(clippy::too_many_arguments)]
pub fn update(
    mut commands: Commands,
    assets: Res<AssetServer>,
    game: Res<Session>,
    time: Res<Time<Real>>,
    locale: Option<Res<I18n>>,
    mut chat_log: Option<ResMut<ChatLog>>,
    mut composer: ResMut<ChatComposer>,
    mut panel: Single<&mut Visibility, With<Panel>>,
    (mut lines, mut line_avatars, mut line_texts): ToastLines,
    mut backdrop: BackdropNodes,
    mut drawer: DrawerNodes,
    mut error_label: ErrorLabels,
    mut scroll: Query<(&ComputedNode, &mut ScrollPosition), With<ChatScroll>>,
    messages: Query<(Entity, Option<&Children>), With<ChatMessages>>,
    row_nodes: Query<&ComputedNode>,
) {
    let now = time.elapsed_secs_f64();
    if let Some(log) = chat_log.as_deref_mut() {
        log.update_toasts(now);
        log.tick_flush(now);
    }
    let show_panel = game.started
        && (matches!(game.page, Page::Home | Page::Pause) || game.page.inventory_open());
    **panel = if show_panel {
        Visibility::Visible
    } else {
        Visibility::Hidden
    };
    let expanded = composer.open && show_panel;
    for mut node in &mut backdrop {
        node.reborrow()
            .map_unchanged(|n| &mut n.display)
            .set_if_neq(if expanded { Display::Flex } else { Display::None });
    }
    for mut node in &mut drawer {
        node.reborrow()
            .map_unchanged(|n| &mut n.display)
            .set_if_neq(if expanded { Display::Flex } else { Display::None });
    }
    for (line, mut node, children) in &mut lines {
        let display = if !expanded
            && let Some(log) = chat_log.as_deref()
            && let Some(toast) = log.toasts.get(line.0)
            && let Some(entry) = log.entry(toast.id)
            && let [avatar, text] = **children
            && let Ok((mut image, mut avatar_node)) = line_avatars.get_mut(avatar)
            && let Ok((mut text, mut color, mut shadow)) = line_texts.get_mut(text)
        {
            let label = entry.display_text();
            sc_i18n::native_fonts::set_text(&mut text, &label);
            let alpha = f32::from(toast.shade) / 255.;
            let foreground = Color::WHITE.with_alpha(alpha);
            color.set_if_neq(TextColor(foreground));
            shadow
                .reborrow()
                .map_unchanged(|shadow| &mut shadow.color)
                .set_if_neq(Color::BLACK.with_alpha(alpha));
            let avatar_display = if let ChatKind::Chat { skin, .. } = &entry.kind {
                image
                    .reborrow()
                    .map_unchanged(|image| &mut image.image)
                    .set_if_neq(frontend::avatar_head_texture(&assets, skin));
                image
                    .reborrow()
                    .map_unchanged(|image| &mut image.color)
                    .set_if_neq(foreground);
                Display::Flex
            } else {
                Display::None
            };
            avatar_node
                .reborrow()
                .map_unchanged(|node| &mut node.display)
                .set_if_neq(avatar_display);
            Display::Flex
        } else {
            Display::None
        };
        node.reborrow()
            .map_unchanged(|node| &mut node.display)
            .set_if_neq(display);
    }
    for (mut text, mut node) in &mut error_label {
        if expanded
            && let Some(key) = composer.error
            && let Some(locale) = locale.as_deref()
        {
            sc_i18n::native_fonts::set_text(&mut text, &locale.text(key));
            node.reborrow()
                .map_unchanged(|n| &mut n.display)
                .set_if_neq(Display::Flex);
        } else {
            node.reborrow()
                .map_unchanged(|n| &mut n.display)
                .set_if_neq(Display::None);
        }
    }
    if expanded
        && let Some(log) = chat_log.as_deref()
        && let Ok((computed, mut pos)) = scroll.single_mut()
        && let Ok((messages_entity, children)) = messages.single()
    {
        let scale = computed.inverse_scale_factor();
        let max_y = (computed.content_size().y - computed.size().y).max(0.) * scale;
        let near_bottom = pos.y >= max_y - 24.;
        let delta = log.total_pushed.saturating_sub(composer.rendered_total) as usize;
        let rebuild = composer.rendered_epoch != log.epoch || delta > log.entries.len();
        if rebuild || delta > 0 {
            composer.stick_to_bottom = composer.stick_to_bottom.max(if near_bottom || rebuild {
                2
            } else {
                0
            });
            let start = if rebuild {
                commands.entity(messages_entity).despawn_children();
                0
            } else {
                if let Some(children) = children {
                    let evicted = (children.len() + delta).saturating_sub(log.entries.len());
                    if evicted > 0 && !near_bottom {
                        pos.y = if evicted < children.len() {
                            let dropped: f32 = children
                                .iter()
                                .take(evicted)
                                .filter_map(|child| row_nodes.get(child).ok())
                                .map(|node| node.size().y * node.inverse_scale_factor())
                                .sum();
                            (pos.y - dropped - MESSAGE_GAP * evicted as f32).max(0.)
                        } else {
                            0.
                        };
                    }
                    for child in children.iter().take(evicted) {
                        commands.entity(child).despawn();
                    }
                }
                log.entries.len() - delta
            };
            commands.entity(messages_entity).with_children(|p| {
                for entry in &log.entries[start..] {
                    let text = (
                        Text::new(entry.display_text().into_owned()),
                        TextFont::from_font_size(18.),
                        message_text_layout(Justify::Left),
                        Pickable::IGNORE,
                    );
                    match &entry.kind {
                        ChatKind::System => {
                            p.spawn((
                                text,
                                TextColor(Color::srgb_u8(230, 224, 180)),
                                Node {
                                    flex_shrink: 0.,
                                    max_width: Val::Percent(100.),
                                    ..default()
                                },
                            ));
                        }
                        ChatKind::Chat { skin, scope, .. } => {
                            let color = if matches!(scope, ChatScope::Whisper { .. }) {
                                Color::srgb_u8(205, 180, 255)
                            } else {
                                Color::WHITE
                            };
                            p.spawn((
                                Node {
                                    width: Val::Percent(100.),
                                    flex_shrink: 0.,
                                    column_gap: Val::Px(6.),
                                    align_items: AlignItems::FlexStart,
                                    ..default()
                                },
                                Pickable::IGNORE,
                            ))
                            .with_children(|row| {
                                row.spawn((
                                    frontend::avatar_head(
                                        frontend::avatar_head_texture(&assets, skin),
                                        20.,
                                    ),
                                    Pickable::IGNORE,
                                ));
                                row.spawn((
                                    text,
                                    TextColor(color),
                                    Node {
                                        flex_grow: 1.,
                                        min_width: Val::Px(0.),
                                        ..default()
                                    },
                                ));
                            });
                        }
                    }
                }
            });
            composer.rendered_epoch = log.epoch;
            composer.rendered_total = log.total_pushed;
        }
        if composer.stick_to_bottom > 0 {
            pos.y = max_y;
            composer.stick_to_bottom -= 1;
        }
    }
}
#[derive(Default, Serialize)]
pub struct Report {
    pub cases: usize,
    pub frames: usize,
    pub differences: Vec<String>,
}
pub fn verify() -> Result<Report, String> {
    use sc_client::chat::MessageStyle;

    #[derive(Deserialize)]
    struct Reference {
        cases: Vec<Case>,
    }
    #[derive(Deserialize)]
    struct Case {
        name: String,
        ops: Vec<Op>,
        frames: Vec<Frame>,
    }
    #[derive(Deserialize)]
    struct Op {
        at: f64,
        text: String,
        blink: bool,
    }
    #[derive(Deserialize)]
    struct Frame {
        time: f64,
        messages: Vec<ExpectedMessage>,
    }
    #[derive(Debug, Deserialize, PartialEq)]
    struct ExpectedMessage {
        text: String,
        blinking: bool,
        start: f64,
        duration: f32,
        shade: u8,
    }
    let reference: Reference = serde_json::from_reader(flate2::read::GzDecoder::new(
        sc_core::test_fixtures::include_fixture_bytes!("messages24/reference.json.gz"),
    ))
    .map_err(|e| e.to_string())?;
    let mut report = Report::default();
    for c in reference.cases {
        report.cases += 1;
        let mut log = ChatLog::default();
        let mut ops = c.ops.into_iter().peekable();
        for f in c.frames {
            while let Some(op) = ops.next_if(|o| o.at <= f.time) {
                log.push_system(f.time, op.text, op.blink);
            }
            log.update_toasts(f.time);
            report.frames += 1;
            let actual: Vec<_> = log
                .toasts
                .iter()
                .filter_map(|t| {
                    let entry = log.entry(t.id)?;
                    Some(ExpectedMessage {
                        text: entry.display_text().into_owned(),
                        blinking: t.style == MessageStyle::Blinking,
                        start: t.start,
                        duration: t.duration,
                        shade: t.shade,
                    })
                })
                .collect();
            if actual != f.messages && report.differences.len() < 6 {
                report.differences.push(format!(
                    "message HUD {} {}: {:?} != {:?}",
                    c.name, f.time, actual, f.messages
                ));
            }
        }
    }
    Ok(report)
}
#[cfg(test)]
mod tests {
    #[test]
    fn original_message_lifetime_blink_and_pruning() {
        let r = super::verify().unwrap();
        assert!(r.differences.is_empty(), "{:?}", r.differences);
    }
}

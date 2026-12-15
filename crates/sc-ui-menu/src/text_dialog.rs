use super::{Browser, Field, FieldEditor, draw, lifecycle};
use bevy::{
    input_focus::InputFocus,
    picking::{events::PointerClick, pointer::PointerButton},
    prelude::*,
};
use sc_client::Session;
use sc_i18n::i18n::I18n;
use sc_ui_hud::ui::{frontend, panel_motion::ActivePanel};

#[derive(Resource)]
pub(super) enum EditSession {
    Idle,
    Editing { target: Entity, field: Field },
}

enum EditResult {
    Commit(String),
    Cancel,
}

pub fn install(app: &mut App) {
    app.insert_resource(EditSession::Idle)
        .add_systems(Update, update.after(lifecycle).before(draw));
}

pub(super) fn open(
    event: On<PointerClick>,
    fields: Query<&Field>,
    browser: Res<Browser>,
    locale: Res<I18n>,
    mut focus: ResMut<InputFocus>,
    mut session: ResMut<EditSession>,
    panels: ActivePanel,
) {
    #[cfg(target_arch = "wasm32")]
    if event.pointer.id.get_touch_id().is_none() {
        return;
    }
    let target = event.entity;
    if event.button != PointerButton::Primary
        || !matches!(*session, EditSession::Idle)
        || !panels.contains(target)
    {
        return;
    }
    let Ok(&field) = fields.get(target) else {
        return;
    };
    if platform::open(
        &locale.text(field.label_key()),
        browser.field_value(field),
        field.is_password(),
        &locale.text("ui-vitals-ok"),
        &locale.text("ui-server-cancel"),
    ) {
        focus.clear();
        *session = EditSession::Editing { target, field };
    }
}

fn update(
    mut session: ResMut<EditSession>,
    mut keys: ResMut<ButtonInput<KeyCode>>,
    game: Res<Session>,
    fields: Query<&Field>,
    panels: ActivePanel,
    mut editor: FieldEditor,
) {
    let EditSession::Editing { target, field } = *session else {
        return;
    };
    if keys.clear_just_pressed(KeyCode::Escape)
        || editor.browser.drawn != Some(game.page)
        || frontend::transitioning(&game)
        || fields.get(target).ok() != Some(&field)
        || !panels.contains(target)
    {
        platform::dismiss();
    } else {
        let Some(result) = platform::take() else {
            return;
        };
        if let EditResult::Commit(value) = result {
            editor.commit(target, field, value);
        }
    }
    *session = EditSession::Idle;
}

#[cfg(target_arch = "wasm32")]
mod platform {
    use super::EditResult;
    use wasm_bindgen::prelude::*;

    #[wasm_bindgen]
    extern "C" {
        #[wasm_bindgen(js_namespace = window, js_name = openGameTextDialog)]
        pub fn open(label: &str, value: &str, password: bool, ok: &str, cancel: &str) -> bool;
        #[wasm_bindgen(js_namespace = window, js_name = takeGameTextDialog)]
        fn take_result() -> JsValue;
        #[wasm_bindgen(js_namespace = window, js_name = dismissGameTextDialog)]
        pub fn dismiss();
    }

    pub fn take() -> Option<EditResult> {
        let result = take_result();
        if result.is_undefined() {
            return None;
        }
        Some(
            result
                .as_string()
                .map_or(EditResult::Cancel, EditResult::Commit),
        )
    }
}

#[cfg(any(target_os = "android", target_os = "ios"))]
mod platform {
    use super::EditResult;

    pub fn open(_: &str, _: &str, _: bool, _: &str, _: &str) -> bool {
        false
    }

    pub fn take() -> Option<EditResult> {
        None
    }

    pub fn dismiss() {}
}

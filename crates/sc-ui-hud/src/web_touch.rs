//! Adapt browser touch scaling and native text dialogs.
use bevy::{
    picking::{events::PointerClick, pointer::PointerButton},
    prelude::*,
    text::{EditableText, TextEdit},
};
use sc_i18n::i18n::I18n;
use wasm_bindgen::prelude::*;

pub fn install(app: &mut App) {
    app.init_resource::<TextDialog>()
        .add_systems(Update, finish_text);
}

pub fn position_scale() -> Vec2 {
    let scale = touch_scale();
    Vec2::new(
        scale.get(0).as_f64().unwrap_or(1.) as f32,
        scale.get(1).as_f64().unwrap_or(1.) as f32,
    )
}

#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(js_namespace = window, js_name = gameTouchScale)]
    fn touch_scale() -> js_sys::Array;
    #[wasm_bindgen(js_namespace = window, js_name = openGameTextDialog)]
    fn open_dialog(label: &str, value: &str, password: bool, ok: &str, cancel: &str) -> bool;
    #[wasm_bindgen(js_namespace = window, js_name = takeGameTextDialog)]
    fn take_dialog() -> JsValue;
}

#[derive(Resource, Default)]
pub struct TextDialog(Option<Entity>);

pub fn edit_text(
    label: &'static str,
    password: bool,
) -> impl FnMut(On<PointerClick>, Query<&EditableText>, Res<I18n>, ResMut<TextDialog>) {
    move |event, inputs, locale, mut dialog| {
        if event.pointer.id.get_touch_id().is_some()
            && event.button == PointerButton::Primary
            && let Ok(editable) = inputs.get(event.entity)
            && open_dialog(
                &locale.text(label),
                &editable.value().to_string(),
                password,
                &locale.text("ui-vitals-ok"),
                &locale.text("ui-server-cancel"),
            )
        {
            dialog.0 = Some(event.entity);
        }
    }
}

fn finish_text(mut dialog: ResMut<TextDialog>, mut inputs: Query<&mut EditableText>) {
    if let Some(entity) = dialog.0 {
        let reply = take_dialog();
        if !reply.is_undefined() {
            dialog.0 = None;
            if let Some(value) = reply.as_string()
                && let Ok(mut editable) = inputs.get_mut(entity)
                && editable.value() != value.as_str()
            {
                editable.queue_edit(TextEdit::SelectAll);
                editable.queue_edit(TextEdit::Insert(value.into()));
            }
        }
    }
}

//! Passive native UI observer: physical input still runs the normal production handlers.
use crate::{
    Page, Session,
    client::Client,
    inventory_ui::{CellText, DragDiagnostics},
};
use bevy::{
    prelude::*,
    render::view::screenshot::{Screenshot, ScreenshotCaptured},
};
#[derive(Resource, Default)]
pub struct Recorder {
    enabled: bool,
    seen: u8,
    settled: u32,
    kind: u8,
    states: Vec<serde_json::Value>,
}
impl Recorder {
    pub fn new(enabled: bool) -> Self {
        Self {
            enabled,
            ..default()
        }
    }
}
#[derive(Component)]
pub struct Shot(pub u8);
pub fn observe(
    mut commands: Commands,
    mut recorder: ResMut<Recorder>,
    game: Res<Session>,
    client: Res<Client>,
    drag: Res<DragDiagnostics>,
    counts: Query<(&CellText, &crate::bitmap_ui::BitmapText)>,
    mut exit: MessageWriter<AppExit>,
) {
    if !recorder.enabled {
        return;
    }
    let kind = if game.page != Page::Craft || game.clothing_open || game.bench.chest {
        0
    } else if game.bench.furnace {
        3
    } else if game.crafting.size == 3 {
        2
    } else {
        1
    };
    if kind != recorder.kind {
        recorder.kind = kind;
        recorder.settled = 0;
    } else {
        recorder.settled += 1;
    }
    let capture = if drag.visible && drag.from == Some(35) {
        Some(5)
    } else if drag.visible && drag.count == 1 {
        Some(2)
    } else if drag.visible {
        Some(1)
    } else if recorder.settled > 20 && kind == 1 {
        Some(0)
    } else if recorder.settled > 20 && kind == 2 {
        Some(4)
    } else {
        None
    };
    if let Some(index) = capture
        && recorder.seen & (1 << index) == 0
    {
        recorder.seen |= 1 << index;
        recorder.states.push(serde_json::json!({"capture":index,"age":game.elapsed,"tick":client.tick,"kind":kind,"inventory":game.inventory,"crafting":game.crafting,"furnace":game.furnace,"bench":game.bench.target,"drag":{"visible":drag.visible,"from":drag.from,"count":drag.count,"over":drag.over,"origin":drag.origin.to_array(),"target_ring":drag.target_ring},"visible_counts":counts.iter().map(|(cell,text)|(cell.0,text.value.clone())).collect::<Vec<_>>()}));
        commands
            .spawn((Screenshot::primary_window(), Shot(index)))
            .observe(captured);
        crate::capture_output::json(
            &mut exit,
            "validation/inventory-feedback-native-report.json",
            &serde_json::json!({"passive_observer":true,"post_transfer_simulation_injection":false,"physical_input_not_replaced":true,"states":recorder.states}),
        );
    }
}
fn captured(event: On<ScreenshotCaptured>, shots: Query<&Shot>, mut exit: MessageWriter<AppExit>) {
    if let Ok(shot) = shots.get(event.entity) {
        crate::capture_output::screenshot(
            &mut exit,
            format!(
                "validation/inventory-feedback-{}.png",
                [
                    "personal",
                    "all-drag",
                    "single-drag",
                    "split",
                    "workbench",
                    "result-drag"
                ][usize::from(shot.0)]
            ),
            &event.image,
        );
    }
}

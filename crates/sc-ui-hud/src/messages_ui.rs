//! HUD message queue, reverse pruning, six-second blink and byte fade.
use sc_client::{
    Page,
    Session,
};
use bevy::prelude::*;
use serde::{Deserialize, Serialize};
pub use sc_client::bridge::{IncomingMessages as Incoming, Message, MessageQueue as Queue};
#[derive(Component)]
pub struct Panel;
#[derive(Component)]
pub struct Line(usize);
pub fn setup(mut commands: Commands) {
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
                    Text::new(""),
                    TextFont {
                        font_size: FontSize::Px(24.),
                        ..default()
                    },
                    TextLayout::justify(Justify::Center),
                    TextColor(Color::WHITE),
                    crate::ui::text_effects::TextOutline::with_shadow(),
                    Node {
                        max_width: Val::Percent(100.),
                        ..default()
                    },
                    Pickable::IGNORE,
                ));
            }
        });
}
pub fn update(
    game: Res<Session>,
    time: Res<Time<Real>>,
    mut queue: ResMut<Queue>,
    mut panel: Single<&mut Visibility, With<Panel>>,
    mut lines: Query<(&Line, &mut Text, &mut TextColor, &mut TextShadow, &mut Node)>,
) {
    queue.update(time.elapsed_secs_f64());
    **panel = if game.started
        && (matches!(game.page, Page::Home | Page::Pause) || game.page.inventory_open())
    {
        Visibility::Visible
    } else {
        Visibility::Hidden
    };
    for (line, mut text, mut color, mut shadow, mut node) in &mut lines {
        if let Some(m) = queue.messages.get(line.0) {
            sc_i18n::native_fonts::set_text(&mut text, &m.text);
            let alpha = f32::from(m.shade) / 255.;
            color.set_if_neq(TextColor(Color::WHITE.with_alpha(alpha)));
            shadow
                .reborrow()
                .map_unchanged(|shadow| &mut shadow.color)
                .set_if_neq(Color::BLACK.with_alpha(alpha));
            node.reborrow()
                .map_unchanged(|node| &mut node.display)
                .set_if_neq(Display::Flex);
        } else {
            node.reborrow()
                .map_unchanged(|node| &mut node.display)
                .set_if_neq(Display::None);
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
        messages: Vec<Message>,
    }
    let reference: Reference = serde_json::from_reader(flate2::read::GzDecoder::new(
        sc_core::test_fixtures::include_fixture_bytes!("messages24/reference.json.gz"),
    ))
    .map_err(|e| e.to_string())?;
    let mut report = Report::default();
    for c in reference.cases {
        report.cases += 1;
        let mut queue = Queue::default();
        let mut ops = c.ops.into_iter().peekable();
        for f in c.frames {
            while let Some(op) = ops.next_if(|o| o.at <= f.time) {
                queue.display(f.time, op.text, op.blink);
            }
            queue.update(f.time);
            report.frames += 1;
            if queue.messages != f.messages && report.differences.len() < 6 {
                report.differences.push(format!(
                    "message HUD {} {}: {:?} != {:?}",
                    c.name, f.time, queue.messages, f.messages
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

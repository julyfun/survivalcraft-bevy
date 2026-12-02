//! Original MessageWidget queue, reverse pruning, six-second blink and byte fade.
use crate::{Page, Session};
use bevy::{ecs::system::SystemParam, prelude::*};
use serde::{Deserialize, Serialize};
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Message {
    pub text: String,
    pub blinking: bool,
    pub start: f64,
    pub duration: f32,
    pub shade: u8,
}
#[derive(Resource, Default)]
pub struct Queue {
    pub messages: Vec<Message>,
}
impl Queue {
    pub fn display(&mut self, time: f64, text: String, blinking: bool) {
        if text.is_empty() {
            return;
        }
        let duration = if blinking {
            6.
        } else {
            4. + (text.chars().filter(|c| *c == '\n').count() as f32).min(4.)
        };
        self.messages.push(Message {
            text,
            blinking,
            start: time,
            duration,
            shade: 255,
        });
        self.prune(time);
    }
    fn prune(&mut self, time: f64) {
        for i in (0..self.messages.len()).rev() {
            let m = &self.messages[i];
            let newer = self.messages.len() - i - 1;
            if time >= m.start + f64::from(m.duration) || newer >= 3 || (newer > 0 && !m.blinking) {
                self.messages.remove(i);
            }
        }
    }
    pub fn update(&mut self, time: f64) {
        for m in &mut self.messages {
            let remain = (m.start + f64::from(m.duration) - time) as f32;
            let elapsed = (time - m.start) as f32;
            let mut factor = if m.blinking {
                remain.clamp(0., 1.)
            } else {
                (3. * elapsed).min(remain).clamp(0., 1.)
            };
            if m.blinking && time - m.start < 0.417 {
                let angle = std::f32::consts::PI * 12. * elapsed;
                let cosine = f64::from(angle).cos() as f32;
                factor *= 0.25 + (1. - 0.25) * (0.5 * (1. - cosine));
            }
            m.shade = (255. * factor).clamp(0., 255.) as u8;
        }
        self.prune(time);
    }
}
#[derive(SystemParam)]
pub struct Incoming<'w> {
    pub time: Res<'w, Time<Real>>,
    pub queue: ResMut<'w, Queue>,
}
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
            ZIndex(20),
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
                    TextShadow {
                        offset: Vec2::ONE,
                        color: Color::BLACK,
                    },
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
    **panel = if game.started && matches!(game.page, Page::Home | Page::Pause | Page::Craft) {
        Visibility::Visible
    } else {
        Visibility::Hidden
    };
    for (line, mut text, mut color, mut shadow, mut node) in &mut lines {
        if let Some(m) = queue.messages.get(line.0) {
            text.0 = m.text.clone();
            let alpha = f32::from(m.shade) / 255.;
            color.0 = Color::srgba(1., 1., 1., alpha);
            shadow.color = Color::srgba(0., 0., 0., alpha);
            node.display = Display::Flex;
        } else {
            node.display = Display::None;
        }
    }
}
#[derive(Default, Serialize)]
#[cfg(test)]
pub struct Report {
    pub cases: usize,
    pub frames: usize,
    pub differences: Vec<String>,
}
#[cfg(test)]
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
        include_bytes!("../tests/fixtures/messages24/reference.json.gz").as_slice(),
    ))
    .map_err(|e| e.to_string())?;
    let mut report = Report::default();
    for c in reference.cases {
        report.cases += 1;
        let mut queue = Queue::default();
        let mut ops = c.ops.into_iter().peekable();
        for f in c.frames {
            while ops.peek().is_some_and(|o| o.at <= f.time) {
                let op = ops.next().unwrap();
                queue.display(f.time, op.text, op.blink);
            }
            queue.update(f.time);
            report.frames += 1;
            if queue.messages != f.messages && report.differences.len() < 6 {
                report.differences.push(format!(
                    "MessageWidget {} {}: {:?} != {:?}",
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

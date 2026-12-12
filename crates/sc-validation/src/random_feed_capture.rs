//! Ordinary native mouse-motion replay. Authority, camera and replicas are read only.
use sc_client::{
    Session,
    client::Client,
};
use sc_world::protocol::Intent;
use bevy::{
    input::mouse::AccumulatedMouseMotion,
    prelude::*,
    render::view::screenshot::{Screenshot, ScreenshotCaptured},
    window::PrimaryWindow,
};
#[derive(Resource, Default)]
pub struct Capture {
    enabled: bool,
    stage: usize,
    frame: u32,
    pending: bool,
    saved: Option<u64>,
    snapshot: Option<u64>,
    states: Vec<serde_json::Value>,
    feeding_position: Option<Vec3>,
    still_from: Option<(u64, Vec3)>,
}
impl Capture {
    pub fn new(enabled: bool) -> Self {
        Self {
            enabled,
            ..default()
        }
    }
}
#[derive(Component)]
struct Shot(String);
#[expect(
    clippy::too_many_arguments,
    reason = "ordinary mouse and keyboard observation adapter"
)]
pub fn drive(
    mut s: ResMut<Capture>,
    game: Res<Session>,
    client: Res<Client>,
    ready: Res<sc_render::world_ready::Bridge>,
    time: Res<Time<Real>>,
    camera: Single<(&Transform, &sc_client::player::Player)>,
    mut motion: ResMut<AccumulatedMouseMotion>,
    mut keys: ResMut<ButtonInput<KeyCode>>,
) {
    if !s.enabled || s.pending {
        return;
    }
    assert!(
        time.elapsed_secs() < 300.,
        "random-feed native timeout stage {}",
        s.stage
    );
    if !game.playing || !ready.status().ready {
        return;
    }
    s.frame += 1;
    {
        let Some(cow) = client.creatures.iter().find(|a| a.id == 900) else {
            return;
        };
        let bird = Vec3::from_array(cow.position);
        let horizontal = Vec2::new(
            bird.x - camera.0.translation.x,
            bird.z - camera.0.translation.z,
        )
        .length();
        if s.stage > 0 && horizontal > 8. {
            keys.press(KeyCode::KeyW);
        } else {
            keys.release(KeyCode::KeyW);
        }
        let d = bird + Vec3::Y * 0.9 - camera.0.translation;
        let (yaw, pitch) = ((-d.x).atan2(-d.z), (d.y / d.length()).asin());
        let yaw_delta = (yaw - camera.1.yaw + std::f32::consts::PI)
            .rem_euclid(std::f32::consts::TAU)
            - std::f32::consts::PI;
        motion.delta =
            Vec2::new(-yaw_delta, -(pitch - camera.1.pitch)) / (0.002 * game.sensitivity);
    }
}
#[expect(
    clippy::too_many_arguments,
    reason = "read-only state and save/snapshot barriers"
)]
pub fn observe(
    mut commands: Commands,
    mut s: ResMut<Capture>,
    game: Res<Session>,
    mut client: ResMut<Client>,
    ready: Res<sc_render::world_ready::Bridge>,
    locale: Res<sc_i18n::i18n::I18n>,
    audio: Res<sc_render::material_audio_view::Presentation>,
    window: Single<&Window, With<PrimaryWindow>>,
    camera: Single<&Transform, With<sc_client::player::Player>>,
) {
    if !s.enabled || s.pending || s.frame < 3 || !ready.status().ready {
        return;
    }
    let Some(bird) = client.creatures.iter().find(|c| c.id == 900) else {
        return;
    };
    let Some(pose) = bird.pose.as_ref() else {
        return;
    };
    let position = Vec3::from_array(bird.position);
    let head = pose.head[1] + pose.neck[1];
    if s.still_from
        .is_none_or(|(_, p)| p.distance(position) > 0.05)
    {
        s.still_from = Some((client.tick, position));
    }
    let stationary = s
        .still_from
        .map_or(0, |(tick, _)| client.tick.saturating_sub(tick));
    let nearby_steps = audio
        .recent()
        .iter()
        .filter(|sound| {
            sound.path.contains("Footsteps/")
                && Vec3::from_array(sound.position).distance(position) < 1.5
                && sound.played > game.game_time - 1.5
        })
        .count();
    if s.stage == 1 && !(head < -0.95 && stationary >= 12 && nearby_steps >= 2) {
        return;
    }
    if s.stage == 2
        && !(s.frame > 30
            && (head > -0.4
                || s.feeding_position
                    .is_some_and(|p| position.distance(p) > 0.35)))
    {
        return;
    }
    if let Some(saved) = s.saved {
        if client.saves_received <= saved {
            return;
        }
    } else {
        s.saved = Some(client.saves_received);
        client.queue(Intent::Save);
        return;
    }
    if let Some(tick) = s.snapshot {
        if client.tick <= tick {
            return;
        }
    } else {
        s.snapshot = Some(client.tick);
        return;
    }
    let stage = s.stage;
    let snapshot = s.snapshot;
    let file = format!(
        "random-feed-follow-native-{}-{}-dpi{}-{stage}.png",
        if game.survival {
            "Survival"
        } else {
            "Creative"
        },
        locale.code(),
        window.scale_factor()
    );
    if stage == 1 {
        s.feeding_position = Some(position);
    }
    let sound = audio.report();
    s.states.push(serde_json::json!({"stage":stage,"tick":client.tick,"snapshot_after_save":snapshot,"camera_position":camera.translation.to_array(),"inventory":game.inventory,"creatures":client.creatures,"pickables":client.pickables,"head_pitch":head,"stationary_ticks":stationary,"recent_footsteps":nearby_steps,"sound":sound,"render":ready.status(),"image":file}));
    s.pending = true;
    commands
        .spawn((Screenshot::primary_window(), Shot(file)))
        .observe(captured);
}
fn captured(
    event: On<ScreenshotCaptured>,
    shots: Query<&Shot>,
    mut s: ResMut<Capture>,
    game: Res<Session>,
    locale: Res<sc_i18n::i18n::I18n>,
    window: Single<&Window, With<PrimaryWindow>>,
    mut exit: MessageWriter<AppExit>,
) {
    let Ok(captured_shot) = shots.get(event.entity) else {
        sc_client::capture_output::fail(&mut exit, "Screenshot destination is missing");
        return;
    };
    if !sc_client::capture_output::screenshot(
        &mut exit,
        format!("validation/{}", captured_shot.0),
        &event.image,
    ) {
        return;
    }
    s.pending = false;
    s.stage += 1;
    s.frame = 0;
    s.saved = None;
    s.snapshot = None;
    if s.stage == 3 {
        if !sc_client::capture_output::json(
            &mut exit,
            format!(
                "validation/random-feed-follow-native-{}-{}-dpi{}.json",
                if game.survival {
                    "Survival"
                } else {
                    "Creative"
                },
                locale.code(),
                window.scale_factor()
            ),
            &serde_json::json!({"states":s.states,"normal_input_adapter":true,"ordinary_follow_walk":true,"physical_input_claimed":false,"post_runtime_authority_or_camera_writes":false}),
        ) {
            return;
        }
        s.enabled = false;
        exit.write(AppExit::Success);
    }
}

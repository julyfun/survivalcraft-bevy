//! Reference ice-contact body update and save tests, including inclusive maximum faces.
use sc_world::{
    body_profile::BodyProfile,
    fluids::Fluids,
    locomotion::{Body, Control},
    terrain::Terrain,
};
use bevy::math::{IVec2, IVec3};
use serde::Deserialize;
use std::collections::BTreeMap;
#[derive(Deserialize)]
struct Source {
    format: String,
    profiles: BTreeMap<String, bool>,
    traces: Vec<Trace>,
}
#[derive(Deserialize)]
struct Initial {
    position: [f32; 3],
    velocity: [f32; 3],
    allow: bool,
    counter: i32,
    size: [f32; 3],
}
#[derive(Deserialize)]
struct Trace {
    name: String,
    initial: Initial,
    volume: bool,
    touch: bool,
    melt: u32,
    dt: f32,
    frames: Vec<Frame>,
    saved_counter: i32,
}
#[derive(Deserialize)]
struct Frame {
    tick: u32,
    position: [f32; 3],
    velocity: [f32; 3],
    counter: i32,
    embedded: bool,
}
#[test]
fn original_body_ice_contacts_freeze_melt_maximum_boundary_and_saved_counter() {
    let source: Source = serde_json::from_slice(sc_core::test_fixtures::include_json!(
        "ice-body24/reference.json"
    ))
    .unwrap();
    assert_eq!(source.format, "ICEBODY24/1");
    let profiles =
        sc_world::body_profile::load(sc_world::body_profile::reference_xml().unwrap()).unwrap();
    for (name, allow) in source.profiles {
        assert_eq!(profiles[&name].can_embed_in_ice, allow, "{name}");
    }
    for trace in source.traces {
        let mut world = Terrain::new(42, true);
        for x in -1..=1 {
            for z in -1..=1 {
                world.ensure(IVec2::new(x, z));
            }
        }
        let volume = |world: &mut Terrain, value| {
            for x in -1..=1 {
                for y in 64..=67 {
                    for z in -1..=1 {
                        world.edit(IVec3::new(x, y, z), value);
                    }
                }
            }
        };
        if trace.volume {
            volume(&mut world, 62);
        }
        if trace.touch {
            world.edit(IVec3::new(1, 65, 0), 62);
        }
        let mut body = Body {
            position: trace.initial.position,
            velocity: trace.initial.velocity,
            ice_counter: trace.initial.counter,
            profile: BodyProfile {
                size: trace.initial.size,
                can_embed_in_ice: trace.initial.allow,
                can_crouch: false,
                rise: 0.,
                mass: 1.,
                density: 1.,
                air_drag: [0.; 2],
                water_drag: [0.; 2],
                ..Default::default()
            },
            ..Default::default()
        };
        body.motion.gravity = false;
        body.motion.ground_drag = false;
        body.motion.water_drag = false;
        body.motion.smooth_rise = false;
        let mut fluids = Fluids::default();
        for frame in trace.frames {
            if frame.tick == trace.melt {
                volume(&mut world, 0);
            }
            body.integrate(
                &world,
                &Control::default(),
                trace.dt,
                &mut [],
                &mut fluids,
                f64::from(frame.tick) * f64::from(trace.dt),
            );
            assert_eq!(
                body.ice_counter, frame.counter,
                "{} tick {}",
                trace.name, frame.tick
            );
            assert_eq!(body.embedded_in_ice(), frame.embedded);
            for (a, b) in body
                .position
                .into_iter()
                .zip(frame.position)
                .chain(body.velocity.into_iter().zip(frame.velocity))
            {
                assert!(
                    (a - b).abs() < 0.000003,
                    "{} tick {}: {a} != {b}",
                    trace.name,
                    frame.tick
                );
            }
        }
        let saved = serde_json::to_vec(&body).unwrap();
        let loaded: Body = serde_json::from_slice(&saved).unwrap();
        assert_eq!(
            loaded.ice_counter, trace.saved_counter,
            "{} persistence differs from original Save",
            trace.name
        );
    }
}

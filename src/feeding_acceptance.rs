//! Real Runtime, observed-slot requests, a second TCP observer and ordinary
//! active input. All actor/scene initialization ends before Runtime::new.
use super::*;
use crate::{
    feeding_course::{self, Kind},
    food::Notice as Food,
    sickness::Notice,
};
fn feed(h: &Harness, owner: usize, kind: Kind, single: bool, split: bool) -> Intent {
    let a = h.peers[owner].you.as_ref().unwrap();
    Intent::ClothingMove {
        from: kind.cell() as u8,
        to: 49,
        source: a.inventory.slot(kind.cell()),
        target: a.clothes.slot(1),
        single,
        split,
    }
}
pub fn verify() -> Result<serde_json::Value, String> {
    let here = std::env::current_dir().map_err(|e| e.to_string())?;
    let actual_catalog = Catalog::load(&here.join("assets"))
        .or_else(|_| {
            Catalog::load(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets"))
        })
        .map_err(|e| e.to_string())?;
    let mut cases = Vec::new();
    for kind in [
        Kind::Cooked,
        Kind::Milk,
        Kind::Soup,
        Kind::Full,
        Kind::Creative,
        Kind::Sick,
        Kind::Rejection,
    ] {
        for tcp in [false, true] {
            eprintln!(
                "Feeding acceptance {} / {}",
                kind.name(),
                if tcp { "TCP" } else { "local" }
            );
            let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
            let mut c = Core::open(
                Config {
                    natural_spawning: false,
                    seed: 42,
                    flat: true,
                    survival: kind != Kind::Creative,
                    save: dir.path().join("feeding.server.json"),
                    legacy: None,
                    source: None,
                },
                actual_catalog.clone(),
            )?;
            feeding_course::prepare(&mut c, kind)?;
            let id = c.local_owner.unwrap();
            let token = c.player(id).unwrap().token.clone();
            let observer = c
                .player_entries()
                .find(|(other, _)| *other != id)
                .map(|(_, a)| a.token.clone())
                .ok_or("Missing scene observer")?;
            let config = c.config.clone();
            let runtime = Runtime::new(
                c,
                Some("127.0.0.1:0".parse().unwrap()),
                Arc::new(AtomicBool::new(false)),
                None,
            )?;
            let mut h = Harness {
                runtime,
                peers: Vec::new(),
                _dir: dir,
            };
            let owner = h.add(tcp, Some(token.clone()))?;
            let observer = h.add(true, Some(observer))?;
            for peer in [owner, observer] {
                inventory_command(&mut h, peer, Intent::Input(Input::default()), true)?;
            }
            // The former shortcut ate held food before checking a world target. Use
            // the actual shipped catalog so this would fail against that shortcut.
            let held_before = h.peers[owner].you.as_ref().unwrap().inventory.slot(0);
            let food_before = h.peers[owner].you.as_ref().unwrap().food;
            inventory_command(
                &mut h,
                owner,
                Intent::Input(Input {
                    active: true,
                    use_item: true,
                    pitch: -0.3,
                    ..Default::default()
                }),
                true,
            )?;
            inventory_command(
                &mut h,
                owner,
                Intent::Input(Input {
                    pitch: -0.3,
                    ..Default::default()
                }),
                true,
            )?;
            h.wait(|h| h.peers[owner].you.as_ref().unwrap().acknowledged == h.peers[owner].seq)?;
            require(
                h.peers[owner].you.as_ref().unwrap().inventory.slot(0) == held_before
                    && (kind == Kind::Creative
                        || h.peers[owner].you.as_ref().unwrap().food <= food_before),
                "Held RMB still eats food",
            )?;
            let before = h.peers[owner]
                .you
                .as_ref()
                .unwrap()
                .inventory
                .slot(kind.cell());
            let before_food = h.peers[owner].you.as_ref().unwrap().food;
            let split = feed(&h, owner, kind, true, true);
            inventory_command(&mut h, owner, split, false)?;
            require(
                h.peers[owner]
                    .you
                    .as_ref()
                    .unwrap()
                    .inventory
                    .slot(kind.cell())
                    == before,
                "Split click fed the player",
            )?;
            if kind == Kind::Creative {
                let whole = feed(&h, owner, kind, false, false);
                inventory_command(&mut h, owner, whole, true)?;
                h.wait(|h| {
                    h.peers[owner].you.as_ref().unwrap().acknowledged == h.peers[owner].seq
                })?;
                require(
                    h.peers[owner].you.as_ref().unwrap().inventory.slot(0) == before
                        && h.peers[owner].you.as_ref().unwrap().food == before_food,
                    "Infinite bucket whole-stack drag consumed food",
                )?;
            }
            let request = feed(&h, owner, kind, true, false);
            inventory_command(&mut h, owner, request.clone(), true)?;
            h.wait(|h| h.peers[owner].you.as_ref().unwrap().acknowledged == h.peers[owner].seq)?;
            let after = h.peers[owner].you.as_ref().unwrap().clone();
            if matches!(kind, Kind::Full | Kind::Rejection) {
                require(
                    after.inventory.slot(kind.cell()) == before && after.food == before_food,
                    "Rejected food changed source or food",
                )?;
                let expected = Notice::Food(if kind == Kind::Full {
                    Food::Full
                } else {
                    Food::TooSick
                });
                require(
                    h.peers[owner].physiology_notices.contains(&expected),
                    "Missing typed food rejection notice",
                )?;
            } else {
                let expected = if matches!(kind, Kind::Milk | Kind::Soup | Kind::Creative) {
                    90
                } else {
                    before.value
                };
                require(
                    after.inventory.slot(kind.cell()).value == expected,
                    "Food/bucket return value",
                )?;
                require(
                    after.food > before_food,
                    "Food did not reach the authoritative actor",
                )?;
                if matches!(kind, Kind::Cooked | Kind::Sick) {
                    require(
                        after.inventory.slot(kind.cell()).count + 1 == before.count,
                        "Food count not conserved",
                    )?;
                }
                inventory_command(&mut h, owner, request, false)?;
            }
            h.wait(|h| {
                h.peers[observer].others.iter().any(|p| {
                    p.id == id
                        && p.food == after.food
                        && p.sickness == after.sickness
                        && p.inventory == crate::inventory::Inventory::default()
                })
            })?;
            if !matches!(kind, Kind::Full | Kind::Rejection) {
                h.wait(|h| {
                    [owner, observer].iter().all(|&p| {
                        h.peers[p]
                            .material_sounds
                            .iter()
                            .any(|s| s.name.contains("/HumanEat/"))
                    })
                })?;
                let eat = [owner, observer].map(|p| {
                    h.peers[p]
                        .material_sounds
                        .iter()
                        .find(|s| s.name.contains("/HumanEat/"))
                        .unwrap()
                });
                require(
                    eat[0].id == eat[1].id
                        && eat[0].name == eat[1].name
                        && eat[0].pitch == eat[1].pitch
                        && eat[0].at == eat[1].at
                        && eat[0].volume >= eat[1].volume,
                    "Physiology audio selection was not shared by both listeners",
                )?;
            }
            let mut observed_puke = false;
            let mut observed_green = false;
            let mut forced_pitch = false;
            let mut injury = false;
            let mut saved_during_puke = false;
            if kind == Kind::Sick {
                require(
                    after.sickness.as_ref().is_some_and(|s| s.duration == 900.),
                    "Overeating did not start sickness",
                )?;
                let initial_health = after.health;
                for frame in 0..255 {
                    if frame % 5 == 0 {
                        h.peers[owner].send(Intent::Input(Input {
                            active: true,
                            pitch: 1.2,
                            ..Default::default()
                        }))?;
                    }
                    h.pump()?;
                    let you = h.peers[owner].you.as_ref().unwrap();
                    if let Some(s) = &you.sickness {
                        observed_puke |= s.puking;
                        observed_green |= s.greenout > 0.3;
                        forced_pitch |= s.puking && you.pitch < 0.;
                        if s.puking {
                            require(
                                you.metabolism
                                    .as_ref()
                                    .is_some_and(|m| m.speed == 0. && m.strength == 0.),
                                "Puking level factors not authoritative",
                            )?;
                        }
                        if s.puking && !saved_during_puke {
                            h.peers[owner].saved = false;
                            inventory_command(&mut h, owner, Intent::Save, true)?;
                            h.wait(|h| h.peers[owner].saved)?;
                            let saved = Core::open(config.clone(), actual_catalog.clone())?;
                            let actor = &saved.player(id).unwrap();
                            require(
                                actor.sickness.as_ref().is_some_and(|s| {
                                    s.duration > 890.
                                        && s.puke.is_none()
                                        && s.pending.is_empty()
                                        && s.greenout == 0.
                                }) && actor.food_statistics.eaten == 1
                                    && actor.food_statistics.sick == 1
                                    && actor.food_statistics.puked == 1
                                    && *actor.token == token,
                                "Mid-nausea save/load duration, transient reset, statistics or identity",
                            )?;
                            saved_during_puke = true;
                        }
                    }
                    injury |= h.peers[owner].you.as_ref().unwrap().health < initial_health - 0.05;
                }
                inventory_command(&mut h, owner, Intent::Input(Input::default()), true)?;
                require(
                    observed_puke && observed_green && forced_pitch && injury && saved_during_puke,
                    "Sickness did not progress through real active inputs",
                )?;
            }
            h.peers[owner].saved = false;
            inventory_command(&mut h, owner, Intent::Save, true)?;
            h.wait(|h| h.peers[owner].saved)?;
            let saved = Core::open(config, actual_catalog.clone())?;
            let actor = &saved.player(id).unwrap();
            require(
                *actor.token == token
                    && actor.food_statistics.eaten
                        == if matches!(kind, Kind::Full | Kind::Rejection) {
                            0
                        } else {
                            1
                        },
                "Food statistics or credentials did not persist",
            )?;
            require(
                actor.view.inventory.slot(kind.cell()) == after.inventory.slot(kind.cell()),
                "Saved food/bucket source changed",
            )?;
            cases.push(serde_json::json!({"kind":kind.name(),"owner":if tcp{"TCP"}else{"local"},"observer":"TCP","shipped_catalog":true,"RMB_nutrition_shortcut_removed":true,"split_click_does_not_feed":true,"observed_source_checked":true,"source_bucket_or_single_item_semantics":true,"typed_notice_reason":matches!(kind,Kind::Full|Kind::Rejection),"puke":observed_puke,"greenout":observed_green,"forced_pitch":forced_pitch,"delayed_injury":injury,"mid_nausea_load_resets_transients":saved_during_puke,"statistics_inventory_and_credentials_saved":true,"post_runtime_actor_or_pose_injection":false}));
        }
    }
    let report = serde_json::json!({"protocol":VERSION,"cases":cases});
    std::fs::write(
        "validation/feeding-authority-report.json",
        serde_json::to_string_pretty(&report).unwrap() + "\n",
    )
    .map_err(|e| e.to_string())?;
    Ok(report)
}

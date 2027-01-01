//! Compile-time composition for the authority and presentation apps.

const AUTHORITY_OPTIONS: &[sc_world::extensions::WorldOption] = &[
    #[cfg(feature = "wind")]
    sc_wind::ENABLED,
];

fn authority(_app: &mut bevy::app::App) {
    #[cfg(feature = "wind")]
    sc_wind::authority(_app);
}

pub(super) fn register() {
    sc_sim::simulation::register_authority_plugins(AUTHORITY_OPTIONS, authority);
    #[cfg(feature = "modhost")]
    sc_modhost::register();
    #[cfg(feature = "sniper-scope")]
    sc_sniper_scope::register();
}

#[cfg(feature = "client")]
pub(super) fn install_client(_app: &mut bevy::app::App) {
    _app.add_plugins(sc_protocol_core::client);
    _app.world_mut()
        .resource_mut::<sc_client::options::Options>()
        .graphics
        .set_default(
            sc_client::options::FOLIAGE,
            sc_client::options::FOLIAGE_LUSH.id,
        );
    #[cfg(feature = "dawnlight")]
    {
        use sc_dawnlight::DAWNLIGHT;
        use sc_client::options::SHADERPACK;
        _app.add_plugins(sc_dawnlight::client)
            .world_mut()
            .resource_mut::<sc_client::options::Options>()
            .graphics
            .set_default(SHADERPACK, DAWNLIGHT.id);
    }
    #[cfg(feature = "complex")]
    _app.add_plugins(sc_complex::client);
    #[cfg(feature = "village")]
    _app.add_plugins(sc_village::client);
    #[cfg(feature = "worldmap")]
    _app.add_plugins(sc_worldmap::client);
    #[cfg(feature = "wind")]
    _app.add_plugins(sc_wind::client);
    #[cfg(feature = "sniper-scope")]
    _app.add_plugins(sc_sniper_scope::client);
}

#[cfg(feature = "client")]
pub(super) fn locale(
    requested: Option<&str>,
    preference: Option<&std::path::Path>,
) -> Result<sc_i18n::i18n::I18n, String> {
    sc_i18n::i18n::I18n::with_resources(
        requested,
        preference,
        &[
            sc_protocol_core::LOCALES,
            #[cfg(feature = "dawnlight")]
            sc_dawnlight::LOCALES,
            #[cfg(feature = "complex")]
            sc_complex::LOCALES,
            #[cfg(feature = "village")]
            sc_village::LOCALES,
            #[cfg(feature = "wind")]
            sc_wind::LOCALES,
            #[cfg(feature = "sniper-scope")]
            sc_sniper_scope::LOCALES,
        ],
    )
}

#[test]
fn upstream_crates_do_not_depend_on_plugins() -> Result<(), Box<dyn std::error::Error>> {
    use std::process::Command;

    const PLUGINS: &[&str] = &[
        "sc-protocol-core",
        "sc-complex",
        "sc-village",
        "sc-dawnlight",
        "sc-modhost",
        "sc-sniper-scope",
        "sc-wind",
        "sc-worldmap",
    ];

    // Cargo resolves workspace inheritance and renames, including optional and target-specific deps.
    let output = Command::new(env!("CARGO"))
        .args([
            "metadata",
            "--format-version=1",
            "--locked",
            "--offline",
            "--no-deps",
        ])
        .output()?;
    assert!(output.status.success(), "cargo metadata failed");
    let metadata: serde_json::Value = serde_json::from_slice(&output.stdout)?;
    let packages = metadata["packages"].as_array().ok_or("missing packages")?;
    for plugin in PLUGINS {
        assert!(
            packages.iter().any(|p| p["name"].as_str() == Some(plugin)),
            "missing plugin crate {plugin}"
        );
    }
    for package in packages
        .iter()
        .filter(|p| p["name"].as_str() != Some("survivalcraft-bevy"))
    {
        for dep in package["dependencies"]
            .as_array()
            .ok_or("missing dependencies")?
        {
            let name = dep["name"].as_str().ok_or("missing dependency name")?;
            assert!(
                !PLUGINS.contains(&name),
                "{} depends on downstream plugin {name}",
                package["name"]
            );
        }
    }
    const FORBIDDEN_TRANSITIVE_DEPS: &[(&str, &[&str])] = &[
        ("sc-transport", &["sc-sim", "sc-server"]),
        ("sc-client", &["sc-sim", "sc-server"]),
        ("sc-render", &["sc-sim", "sc-server"]),
        ("sc-ui-hud", &["sc-sim", "sc-server"]),
    ];
    let normal_deps: std::collections::HashMap<&str, Vec<&str>> = packages
        .iter()
        .filter_map(|p| {
            let name = p["name"].as_str()?;
            let deps = p["dependencies"]
                .as_array()?
                .iter()
                .filter(|d| d["kind"].is_null())
                .filter_map(|d| d["name"].as_str())
                .collect();
            Some((name, deps))
        })
        .collect();
    for &(root, forbidden) in FORBIDDEN_TRANSITIVE_DEPS {
        assert!(
            normal_deps.contains_key(root),
            "missing crate {root}"
        );
        let mut stack = vec![root];
        let mut seen = std::collections::HashSet::from([root]);
        while let Some(current) = stack.pop() {
            let Some(deps) = normal_deps.get(current) else {
                continue;
            };
            for &dep in deps {
                assert!(
                    !forbidden.contains(&dep),
                    "{root} transitively depends on {dep} via {current}"
                );
                if normal_deps.contains_key(dep) && seen.insert(dep) {
                    stack.push(dep);
                }
            }
        }
    }
    Ok(())
}

#[cfg(feature = "sniper-scope")]
#[test]
fn gun_kit_uses_registered_scope_and_survives_reload() {
    use sc_sim::authority::{Config, Core};
    use sc_world::{
        catalog::Catalog,
        inventory::Inventory,
        protocol::{Intent, ServerMessage},
    };

    register();
    let dir = tempfile::tempdir().unwrap();
    let open = || {
        Core::open(
            Config {
                seed: 42,
                flat: true,
                survival: false,
                natural_spawning: false,
                save: dir.path().join("gun.server.json"),
                source: None,
            },
            Catalog::load(std::path::Path::new("assets")).unwrap(),
        )
        .unwrap()
    };
    let mut core = open();
    let (id, _) = core.join("Alice".into(), None).unwrap();
    let mut expected = Inventory::creative();
    for slot in 0..7 {
        expected.add_slot(slot, 46, 1);
    }
    core.configure_player(id, |a| {
        a.view.selected = 3;
        a.view.inventory = expected.clone();
    });
    core.command(
        id,
        1,
        core.tick(),
        Intent::Chat {
            target: None,
            text: "/kit gun".into(),
        },
    )
    .unwrap();
    assert!(matches!(
        core.simulation.drain_outbox().as_slice(),
        [(to, ServerMessage::Notification(_))] if *to == id
    ));
    let scope = u32::from(sc_sniper_scope::SCOPE_ID);
    for (slot, value) in [109, 205, 212, 214, 214 | 1 << 14, scope]
        .into_iter()
        .enumerate()
    {
        expected.add_slot(slot, value, 1);
    }
    assert!(matches!(core.player_inventory(id),
        Some(ServerMessage::PlayerInventory {inventory, ..}) if inventory == expected));
    core.save().unwrap();
    let reopened = open();
    let player = reopened.player(id).unwrap();
    assert_eq!(player.view.inventory, &expected);
    assert_eq!(player.view.selected, 3);
}

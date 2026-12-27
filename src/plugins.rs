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
            #[cfg(feature = "dawnlight")]
            sc_dawnlight::LOCALES,
            #[cfg(feature = "complex")]
            sc_complex::LOCALES,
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
        "sc-complex",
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

use super::patch::{merge_patch, valid_asset_ref};
use super::*;
use serde_json::json;

#[test]
fn natural_rules_are_explicit_sorted_and_validated() {
    let base = test_defs().unwrap();
    assert!(base.extra_spawns().is_empty());
    let rule =
        json!({"weight": 0.1, "temperature": [2, 14], "humidity": [4, 15], "ground": [8]});
    let def = |name: &str, parent: &str, patch| CreatureDef {
        name: name.into(),
        parent: parent.into(),
        tables: BTreeMap::from([("natural_spawn".into(), patch)]),
    };
    assert!(
        base.extend(&[def("box", "Chest", rule.clone())])
            .is_err_and(|e| e.contains("requires a body"))
    );
    let mut child = def("child", "parent", json!(null));
    child.tables.clear();
    let defs = base
        .extend(&[
            def("parent", "Wolf_Gray", rule.clone()),
            child,
            def("another", "parent", rule.clone()),
            def("disabled", "parent", json!(null)),
        ])
        .unwrap();
    assert_eq!(
        defs.extra_spawns()
            .iter()
            .map(|e| e.template.as_str())
            .collect::<Vec<_>>(),
        ["another", "parent"]
    );
    for name in ["bad,name", "bad;name"] {
        assert!(
            base.extend(&[def(name, "Wolf_Gray", rule.clone())])
                .is_err()
        );
    }
    for invalid in [
        json!([1, [0, 1], [0, 1], [8]]),
        json!({"weight": 1}),
        json!({"weight": 0, "temperature": [0, 1], "humidity": [0, 1], "ground": [8]}),
    ] {
        assert!(base.extend(&[def("bad", "Wolf_Gray", invalid)]).is_err());
    }
}

#[test]
fn extend_merges_test_fox_from_wolf_gray_and_rejects_invalid_defs() {
    let base = test_defs().unwrap();
    let fox = CreatureDef {
        name: "test:Fox".into(),
        parent: "Wolf_Gray".into(),
        tables: BTreeMap::from([
            ("body".into(), json!({ "mass": 18.0, "size": [0.6, 0.65, 0.6] })),
            ("navigation".into(), json!({ "walk_speed": 4.9 })),
            ("chase".into(), json!({ "mask": 16, "day_range": 18.0 })),
            (
                "visual".into(),
                json!({ "texture": "Textures/Creatures/Wolf_Coyote" }),
            ),
        ]),
    };
    let extended = base.extend(std::slice::from_ref(&fox)).unwrap();
    assert!(extended.bodies.contains_key("test:Fox"));
    assert!(!base.bodies.contains_key("test:Fox"));
    assert_eq!(extended.bodies["test:Fox"].mass, 18.0);
    assert_eq!(extended.bodies["test:Fox"].jump, base.bodies["Wolf_Gray"].jump);
    assert_eq!(extended.navigation["test:Fox"].walk_speed, 4.9);
    assert_eq!(extended.chase["test:Fox"].mask, 16);
    assert_eq!(extended.visual_model("test:Fox"), "Wolf");
    assert_eq!(
        extended.visual_texture("test:Fox"),
        Some("Textures/Creatures/Wolf_Coyote")
    );
    assert_eq!(extended.extra(), std::slice::from_ref(&fox));
    assert_eq!(extended.base().extra().len(), 0);

    // RFC 7396 null clears Option<T> fields.
    let cleared = base
        .extend(&[CreatureDef {
            name: "test:NoTex".into(),
            parent: "Wolf_Gray".into(),
            tables: BTreeMap::from([("visual".into(), json!({ "texture": null }))]),
        }])
        .unwrap();
    assert_eq!(cleared.visual_texture("test:NoTex"), None);

    // Duplicate name against base and against already extended entry.
    let dup_base = CreatureDef {
        name: "Wolf_Gray".into(),
        parent: "Wolf_Gray".into(),
        tables: BTreeMap::new(),
    };
    assert!(base.extend(&[dup_base]).is_err());
    assert!(extended.extend(&[fox]).is_err());

    // Unknown parent.
    let bad_parent = CreatureDef {
        name: "test:Bad".into(),
        parent: "DoesNotExist".into(),
        tables: BTreeMap::new(),
    };
    assert!(base.extend(&[bad_parent]).is_err());

    // Unknown table name.
    let bad_table = CreatureDef {
        name: "test:BadTable".into(),
        parent: "Wolf_Gray".into(),
        tables: BTreeMap::from([("nope".into(), json!({}))]),
    };
    assert!(base.extend(&[bad_table]).is_err());

    // Table absent on parent (Wolf_Gray is not a bird or mount).
    let absent_table = CreatureDef {
        name: "test:FlyingWolf".into(),
        parent: "Wolf_Gray".into(),
        tables: BTreeMap::from([("bird".into(), json!({ "fly": 2.0 }))]),
    };
    assert!(base.extend(&[absent_table]).is_err());

    // Invalid field name caught by deny_unknown_fields.
    let bad_field = CreatureDef {
        name: "test:BadField".into(),
        parent: "Wolf_Gray".into(),
        tables: BTreeMap::from([("navigation".into(), json!({ "warp_speed": 99.0 }))]),
    };
    assert!(base.extend(&[bad_field]).is_err());

    // Invalid value caught by validation.
    let bad_val = CreatureDef {
        name: "test:BadVal".into(),
        parent: "Wolf_Gray".into(),
        tables: BTreeMap::from([("body".into(), json!({ "mass": -5.0 }))]),
    };
    assert!(base.extend(&[bad_val]).is_err());

    // RFC 7396 strips nested null keys when patching an absent/null target object.
    let mut target = json!({ "udder": null });
    merge_patch(
        &mut target,
        &json!({ "udder": { "regeneration": 100.0, "last": 0.0, "removed": null } }),
    );
    assert_eq!(target, json!({ "udder": { "regeneration": 100.0, "last": 0.0 } }));

    // Namespaced mod visual paths are allowed with valid mod IDs and safe relative paths.
    assert!(valid_asset_ref("fox:Textures/Creatures/Fox"));
    assert!(valid_asset_ref("fox:Wolf"));
    for bad_ns in ["C:/evil", "c:evil", "fox:../evil", "fox:/abs"] {
        assert!(!valid_asset_ref(bad_ns), "expected rejection for {bad_ns}");
    }

    // Visual asset path validation rejects traversal and empty textures.
    for bad_visual in [
        json!({ "model": "../Secret" }),
        json!({ "model": "/abs/Wolf" }),
        json!({ "texture": "Textures/../../evil" }),
        json!({ "texture": "Textures\\Wolf" }),
        json!({ "texture": "" }),
    ] {
        assert!(
            base.extend(&[CreatureDef {
                name: "test:BadVisual".into(),
                parent: "Wolf_Gray".into(),
                tables: BTreeMap::from([("visual".into(), bad_visual)]),
            }])
            .is_err()
        );
    }
}

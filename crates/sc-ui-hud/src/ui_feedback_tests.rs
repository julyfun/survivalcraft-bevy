use super::*;

#[test]
fn split_labels_use_an_even_outline_above_hotbar_and_inventory_icons() {
    use crate::ui::text_effects::TextOutline;

    let mut app = App::new();
    app.add_plugins(MinimalPlugins)
        .add_systems(Startup, |mut commands: Commands| {
            commands.spawn(Node::default()).with_children(|p| {
                cell(p, 0, 72.);
                cell(p, 10, 72.);
            });
        });
    app.update();
    let world = app.world_mut();
    let mut labels = world
        .query_filtered::<&ZIndex, (With<SplitLabel>, With<TextOutline>, Without<TextShadow>)>();
    assert_eq!(labels.iter(world).filter(|z| z.0 > 0).count(), 2);
}

#[test]
fn dispensers_show_the_interaction_hand_without_a_separate_editor() {
    let hand = Some((
        Rect::new(567., 219., 580., 233.),
        Color::srgb_u8(160, 160, 160),
    ));
    for value in [216, 216 | ((5 | 8 | 16) << 14)] {
        let item = Slot { value, count: 1 };
        assert!(!crate::edit_ui::can_edit_item(0, item));
        assert_eq!(slot_overlay(0, item), hand);
        assert_eq!(slot_overlay(64, item), hand);
        assert_eq!(slot_overlay(0, Slot { count: 0, ..item }), None);
    }
}

#[test]
fn food_badge_follows_freshness_and_keeps_the_creative_grid_clear() {
    let mut fish = Slot {
        value: 161,
        count: 2,
    };
    let badge = Rect::new(582., 219., 593., 233.);
    assert_eq!(
        slot_overlay(0, fish),
        Some((badge, Color::srgb_u8(160, 160, 160)))
    );
    assert_eq!(slot_overlay(64, fish), None);
    fish.value = sc_world::item_damage::set(fish.value, 1);
    assert_eq!(
        slot_overlay(10, fish),
        Some((badge, Color::srgb_u8(128, 64, 0)))
    );
    assert_eq!(
        sc_render::draw_models::model(fish.value).unwrap().value,
        161
    );
    fish.count = 0;
    assert_eq!(slot_overlay(10, fish), None);
}

#[test]
fn crafting_preview_waits_for_its_own_ready_icon_without_atlas_or_stale_flash() {
    let mut game = Session::from_welcome(&sc_client::client::Welcome::menu());
    game.survival = true;
    game.inventory = sc_world::inventory::Inventory::default();
    game.open_bench(2);
    let result = game.crafting.address(4);
    let mut images = Assets::<Image>::default();
    let old = images.add(Image::default());
    let atlas = images.add(Image::default());
    let icons = Icons::new(old.clone());
    let mut app = App::new();
    app.add_plugins(MinimalPlugins)
        .insert_resource(game)
        .insert_resource(icons)
        .insert_resource(sc_world::catalog::Catalog::load(std::path::Path::new("assets")).unwrap())
        .init_resource::<Gesture>()
        .add_systems(Update, display);
    app.world_mut().spawn((Panel, Visibility::Inherited));
    let entity = app
        .world_mut()
        .spawn((CellImage(result), ImageNode::new(old)))
        .id();
    for (value, count, x) in [(21, 4, 0.), (27, 1, 32.)] {
        app.world_mut().resource_mut::<Session>().crafting.slots[4] = Slot { value, count };
        app.update();
        assert_eq!(app.world().get::<ImageNode>(entity).unwrap().color, Color::NONE);
        let rect = Rect::new(x, 0., x + 32., 32.);
        app.world_mut().resource_mut::<Icons>().items.insert(
            value, IconRegion { image: atlas.clone(), rect },
        );
        app.update();
        let image = app.world().get::<ImageNode>(entity).unwrap();
        assert_eq!(image.image, atlas);
        assert_eq!(image.rect, Some(rect));
        assert_eq!(image.color, Color::WHITE);
        assert!(image.texture_atlas.is_none());
    }
}

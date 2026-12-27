use super::*;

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

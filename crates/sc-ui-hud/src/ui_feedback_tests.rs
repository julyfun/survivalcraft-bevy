use super::*;
#[test]
fn crafting_preview_waits_for_its_own_ready_icon_without_atlas_or_stale_flash() {
    let mut game = Session::from_welcome(&sc_client::client::Welcome::menu());
    game.survival = true;
    game.inventory = sc_world::inventory::Inventory::default();
    game.open_bench(2);
    let result = game.crafting.address(4);
    game.crafting.slots[4] = Slot {
        value: 21,
        count: 4,
    };
    let mut images = Assets::<Image>::default();
    let old = images.add(Image::default());
    let ready21 = images.add(Image::default());
    let ready27 = images.add(Image::default());
    let icons = sc_render::item_models::Icons {
        blocks: old.clone(),
        layout: default(),
        items: default(),
        editors: default(),
    };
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
    app.update();
    assert_eq!(
        app.world().get::<ImageNode>(entity).unwrap().color,
        Color::NONE
    );
    app.world_mut()
        .resource_mut::<sc_render::item_models::Icons>()
        .items
        .insert(21, ready21.clone());
    app.update();
    let image = app.world().get::<ImageNode>(entity).unwrap();
    assert_eq!(image.image, ready21);
    assert_eq!(image.color, Color::WHITE);
    app.world_mut().resource_mut::<Session>().crafting.slots[4] = Slot {
        value: 27,
        count: 1,
    };
    app.update();
    assert_eq!(
        app.world().get::<ImageNode>(entity).unwrap().color,
        Color::NONE
    );
    app.world_mut()
        .resource_mut::<sc_render::item_models::Icons>()
        .items
        .insert(27, ready27.clone());
    app.update();
    let image = app.world().get::<ImageNode>(entity).unwrap();
    assert_eq!(image.image, ready27);
    assert!(image.texture_atlas.is_none());
}

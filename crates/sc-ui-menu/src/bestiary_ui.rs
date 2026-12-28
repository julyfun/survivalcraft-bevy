//! Bestiary screens: creature list and description with lightweight live 3D rotating ModelWidget.
use crate::encyclopedia_ui::{self, BESTIARY_BG, BESTIARY_BORDER, MUTED_TEXT, SELECTION_COLOR};
use bevy::{
    camera::{ClearColorConfig, RenderTarget, visibility::RenderLayers},
    ecs::system::SystemParam,
    input_focus::tab_navigation::{TabGroup, TabIndex},
    prelude::*,
    render::render_resource::{Extent3d, TextureFormat, TextureUsages},
    ui_widgets::{Activate, Button, ScrollArea},
};
use sc_client::{Page, Session};
use sc_i18n::i18n::{I18n, Localized};
use sc_ui_hud::ui::frontend;
use serde::Deserialize;

const PREVIEW_LAYER: usize = 31;

#[derive(Deserialize)]
struct BestiaryData {
    creatures: Vec<CreatureInfo>,
}

#[derive(Deserialize)]
struct LootEntry {
    value: u32,
    min: u32,
    max: u32,
    probability: f32,
}

#[derive(Deserialize)]
struct CreatureInfo {
    name_key: String,
    description_key: String,
    model: String,
    texture: String,
    mass: f32,
    resilience: f32,
    attack_power: f32,
    speed: f32,
    jump_height: f32,
    is_herding: bool,
    can_be_ridden: bool,
    has_spawner_egg: bool,
    loot: Vec<LootEntry>,
}

const THUMB_COLS: usize = 10;
const THUMB_W: f32 = 150.;
const THUMB_H: f32 = 120.;
const THUMB_GUTTER: f32 = 2.;

fn thumb_rect(idx: usize) -> Rect {
    let col = (idx % THUMB_COLS) as f32;
    let row = (idx / THUMB_COLS) as f32;
    Rect::new(
        col * THUMB_W + THUMB_GUTTER,
        row * THUMB_H + THUMB_GUTTER,
        (col + 1.) * THUMB_W - THUMB_GUTTER,
        (row + 1.) * THUMB_H - THUMB_GUTTER,
    )
}

#[derive(Resource)]
struct Data(BestiaryData);

#[derive(Resource, Default)]
struct State {
    selected: usize,
    rendered_list: bool,
    rendered_desc: Option<usize>,
    rendered_locale: String,
    preview_image: Option<Handle<Image>>,
}

#[derive(Component)]
struct ListRoot;
#[derive(Component)]
struct DescRoot;
#[derive(Component)]
struct ListContent;
#[derive(Component)]
struct DescContent;
#[derive(Component)]
struct ListRow(usize);
#[derive(Component)]
enum CreatureText {
    RowName(usize),
    RowDesc(usize),
    DescName,
    DescBody,
}
#[derive(Component)]
struct PreviewStage;
#[derive(Component)]
struct PreviewModel {
    texture: String,
}
#[derive(Component)]
struct PrevDescBtn;
#[derive(Component)]
struct NextDescBtn;

#[derive(Component, Clone, Copy)]
enum Action {
    Back,
    Open(usize),
    PrevDesc,
    NextDesc,
}

pub fn install(app: &mut App) {
    let Ok(raw) = serde_json::from_str::<BestiaryData>(include_str!("../../../data/bestiary.json"))
    else {
        return;
    };
    app.insert_resource(Data(raw))
        .init_resource::<State>()
        .add_systems(Startup, setup)
        .add_systems(
            Update,
            (sync, apply_preview_layer, spin_preview)
                .chain()
                .after(sc_ui_hud::ui::navigation),
        );
}

fn setup(mut commands: Commands, assets: Res<AssetServer>, locale: Res<I18n>) {
    // Bestiary list screen
    commands
        .spawn((
            ListRoot,
            frontend::screen(),
            GlobalZIndex(100),
            Visibility::Hidden,
            TabGroup::default(),
        ))
        .with_children(|p| {
            let back = frontend::sidebar(
                p,
                (Text::new(""), Localized("ui-bestiary-title")),
                locale.text("ui-world-back"),
                &assets,
            );
            p.commands()
                .entity(back)
                .insert((Action::Back, TabIndex(0)))
                .observe(activate);
            p.spawn(Node {
                flex_grow: 1.,
                flex_basis: Val::Px(0.),
                height: Val::Percent(100.),
                padding: UiRect::all(Val::Px(10.)),
                flex_direction: FlexDirection::Column,
                ..default()
            })
            .with_children(|p| {
                p.spawn((
                    ListContent,
                    encyclopedia_ui::list_panel(
                        BESTIARY_BG,
                        BESTIARY_BORDER,
                        UiRect::axes(Val::Px(5.), Val::Px(3.)),
                    ),
                ));
            });
        });

    // Bestiary description screen
    commands
        .spawn((
            DescRoot,
            frontend::screen(),
            GlobalZIndex(100),
            Visibility::Hidden,
            TabGroup::default(),
        ))
        .with_children(|p| {
            let back = frontend::sidebar(
                p,
                (Text::new(""), Localized("ui-bestiary-description-title")),
                locale.text("ui-world-back"),
                &assets,
            );
            p.commands()
                .entity(back)
                .insert((Action::Back, TabIndex(0)))
                .observe(activate);
            p.spawn((
                DescContent,
                Node {
                    flex_grow: 1.,
                    flex_basis: Val::Px(0.),
                    height: Val::Percent(100.),
                    padding: UiRect::all(Val::Px(10.)),
                    flex_direction: FlexDirection::Column,
                    align_items: AlignItems::Center,
                    row_gap: Val::Px(16.),
                    ..default()
                },
            ));
        });
}

fn activate(
    event: On<Activate>,
    actions: Query<&Action>,
    mut commands: Commands,
    assets: Res<AssetServer>,
    data: Res<Data>,
    mut game: ResMut<Session>,
    mut state: ResMut<State>,
) {
    if game.playing
        || frontend::transitioning(&game)
        || !matches!(game.page, Page::Bestiary | Page::BestiaryDescription)
    {
        return;
    }
    let Ok(&action) = actions.get(event.entity) else {
        return;
    };
    match action {
        Action::Back => {
            if let Some(parent) = game.page.encyclopedia_parent() {
                frontend::navigate_quietly(&mut game, parent);
            }
        }
        Action::Open(idx) => {
            // Bestiary opens immediately on single click (aligned with original).
            state.selected = idx;
            state.rendered_desc = None;
            frontend::navigate_quietly(&mut game, Page::BestiaryDescription);
        }
        Action::PrevDesc => {
            if state.selected == 0 {
                return;
            }
            state.selected -= 1;
            state.rendered_desc = None;
        }
        Action::NextDesc => {
            if state.selected + 1 >= data.0.creatures.len() {
                return;
            }
            state.selected += 1;
            state.rendered_desc = None;
        }
    }
    if game.sound {
        frontend::click(&mut commands, &assets);
    }
}

fn ensure_preview_target(images: &mut Assets<Image>, state: &mut State) -> Handle<Image> {
    if let Some(h) = &state.preview_image {
        return h.clone();
    }
    let mut img = Image::new_fill(
        Extent3d {
            width: 220,
            height: 150,
            depth_or_array_layers: 1,
        },
        bevy::render::render_resource::TextureDimension::D2,
        &[0, 0, 0, 0],
        TextureFormat::Rgba8UnormSrgb,
        bevy::asset::RenderAssetUsages::default(),
    );
    img.texture_descriptor.usage = TextureUsages::TEXTURE_BINDING
        | TextureUsages::COPY_DST
        | TextureUsages::RENDER_ATTACHMENT;
    let handle = images.add(img);
    state.preview_image = Some(handle.clone());
    handle
}

fn spawn_preview_stage(
    commands: &mut Commands,
    assets: &AssetServer,
    target: Handle<Image>,
    model_path: &str,
    texture_path: &str,
) {
    commands.spawn((
        PreviewStage,
        Camera3d::default(),
        Camera {
            order: -10,
            clear_color: ClearColorConfig::Custom(Color::NONE),
            ..default()
        },
        RenderTarget::Image(target.into()),
        Transform::from_xyz(0., 1.15, 3.3).looking_at(Vec3::new(0., 0.65, 0.), Vec3::Y),
        RenderLayers::layer(PREVIEW_LAYER),
    ));
    commands.spawn((
        PreviewStage,
        DirectionalLight {
            illuminance: 6500.,
            shadow_maps_enabled: false,
            ..default()
        },
        Transform::from_xyz(2., 3., 4.).looking_at(Vec3::ZERO, Vec3::Y),
        RenderLayers::layer(PREVIEW_LAYER),
    ));
    if !model_path.is_empty() {
        let glb = format!("imported/{model_path}.glb#Scene0");
        commands.spawn((
            PreviewStage,
            PreviewModel {
                texture: texture_path.to_owned(),
            },
            WorldAssetRoot(assets.load(glb)),
            Transform::from_xyz(0., 0., 0.),
            RenderLayers::layer(PREVIEW_LAYER),
        ));
    }
}

type UnlayeredPreviewMesh<'w, 's> =
    Query<'w, 's, Has<MeshMaterial3d<StandardMaterial>>, (With<Mesh3d>, Without<RenderLayers>)>;

fn apply_preview_layer(
    mut commands: Commands,
    assets: Res<AssetServer>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    children: Query<&Children>,
    models: Query<(Entity, &PreviewModel)>,
    meshes: UnlayeredPreviewMesh,
) {
    for (root, model) in &models {
        for entity in children.iter_descendants(root) {
            let Ok(has_material) = meshes.get(entity) else { continue };
            commands.entity(entity).insert(RenderLayers::layer(PREVIEW_LAYER));
            if !model.texture.is_empty() && has_material {
                let tex = assets.load(format!("imported/{}.png", model.texture));
                let m = materials.add(StandardMaterial {
                    base_color_texture: Some(tex),
                    perceptual_roughness: 0.9,
                    ..default()
                });
                commands.entity(entity).insert(MeshMaterial3d(m));
            }
        }
    }
}

fn spin_preview(
    time: Res<Time<Real>>,
    game: Res<Session>,
    mut models: Query<&mut Transform, With<PreviewModel>>,
) {
    if game.page != Page::BestiaryDescription {
        return;
    }
    let dt = time.delta_secs();
    for mut tf in &mut models {
        tf.rotate_y(dt * 0.65);
    }
}

type BestiaryRoots<'w, 's> = ParamSet<
    'w,
    's,
    (
        Single<'w, 's, &'static mut Visibility, With<ListRoot>>,
        Single<'w, 's, &'static mut Visibility, With<DescRoot>>,
    ),
>;

#[derive(SystemParam)]
struct SyncUi<'w, 's> {
    roots: BestiaryRoots<'w, 's>,
    list_content: Single<'w, 's, Entity, With<ListContent>>,
    desc_content: Single<'w, 's, Entity, With<DescContent>>,
    rows: Query<'w, 's, (&'static ListRow, &'static mut BackgroundColor)>,
    stage_entities: Query<'w, 's, Entity, With<PreviewStage>>,
    texts: Query<'w, 's, (&'static CreatureText, &'static mut Text, Option<&'static mut encyclopedia_ui::LinePreview>)>,
}

#[derive(SystemParam)]
struct SyncRes<'w> {
    images: ResMut<'w, Assets<Image>>,
    locale: Res<'w, I18n>,
    data: Res<'w, Data>,
    game: Res<'w, Session>,
    state: ResMut<'w, State>,
}

fn sync(
    mut commands: Commands,
    assets: Res<AssetServer>,
    mut r: SyncRes,
    mut ui: SyncUi,
) {
    let is_list = r.game.page == Page::Bestiary;
    let is_desc = r.game.page == Page::BestiaryDescription;
    ui.roots.p0().set_if_neq(if is_list { Visibility::Inherited } else { Visibility::Hidden });
    ui.roots.p1().set_if_neq(if is_desc { Visibility::Inherited } else { Visibility::Hidden });

    if !is_desc && !ui.stage_entities.is_empty() {
        for e in &ui.stage_entities {
            commands.entity(e).despawn();
        }
        r.state.rendered_desc = None;
    }

    let list_entity = *ui.list_content;
    if is_list && !r.state.rendered_list {
        let atlas = assets.load("baked/bestiary_thumbs.png");
        commands.entity(list_entity).despawn_related::<Children>();
        commands.entity(list_entity).with_children(|p| {
            for (idx, c) in r.data.0.creatures.iter().enumerate() {
                let bg = if idx == r.state.selected {
                    SELECTION_COLOR
                } else {
                    Color::NONE
                };
                let cname = r.locale.text(&c.name_key);
                let desc = r.locale.text(&c.description_key);
                let (preview, preview_text) = encyclopedia_ui::LinePreview::new(&desc, 2);
                p.spawn((
                    Button,
                    ListRow(idx),
                    Action::Open(idx),
                    TabIndex(0),
                    Node {
                        width: Val::Percent(100.),
                        height: Val::Px(120.),
                        flex_shrink: 0.,
                        flex_direction: FlexDirection::Row,
                        align_items: AlignItems::Center,
                        column_gap: Val::Px(12.),
                        padding: UiRect::horizontal(Val::Px(8.)),
                        ..default()
                    },
                    BackgroundColor(bg),
                ))
                .with_children(|p| {
                    p.spawn((
                        ImageNode {
                            image: atlas.clone(),
                            rect: Some(thumb_rect(idx)),
                            ..default()
                        },
                        Node {
                            width: Val::Px(150.),
                            height: Val::Px(116.),
                            flex_shrink: 0.,
                            ..default()
                        },
                        Pickable::IGNORE,
                    ));
                    p.spawn(Node {
                        flex_grow: 1.,
                        flex_basis: Val::Px(0.),
                        flex_direction: FlexDirection::Column,
                        justify_content: JustifyContent::Center,
                        row_gap: Val::Px(4.),
                        overflow: Overflow::clip(),
                        ..default()
                    })
                    .with_children(|p| {
                        p.spawn((
                            CreatureText::RowName(idx),
                            sc_ui_hud::ui::label(&cname, 28.),
                            TextColor(Color::WHITE),
                            frontend::shadow(),
                        ));
                        p.spawn((
                            CreatureText::RowDesc(idx),
                            preview,
                            sc_ui_hud::ui::label(&preview_text, 16.),
                            TextColor(MUTED_TEXT),
                            Node {
                                width: Val::Percent(100.),
                                max_height: Val::Px(54.),
                                overflow: Overflow::clip(),
                                ..default()
                            },
                        ));
                    });
                })
                .observe(activate);
            }
        });
        r.state.rendered_list = true;
        r.state.rendered_locale = r.locale.code().to_owned();
    }

    // Refresh translated text in place when switching locale (without rebuilding 3D preview).
    let cur_locale = r.locale.code();
    if r.state.rendered_locale != cur_locale {
        r.state.rendered_locale = cur_locale.to_owned();
        for (kind, mut text, preview) in &mut ui.texts {
            match *kind {
                CreatureText::RowName(i) => {
                    if let Some(c) = r.data.0.creatures.get(i) {
                        sc_i18n::native_fonts::set_text(&mut text, &r.locale.text(&c.name_key));
                    }
                }
                CreatureText::RowDesc(i) => {
                    if let Some(c) = r.data.0.creatures.get(i)
                        && let Some(mut p) = preview
                    {
                        p.reset(&r.locale.text(&c.description_key), &mut text);
                    }
                }
                CreatureText::DescName => {
                    if let Some(c) = r.data.0.creatures.get(r.state.selected) {
                        sc_i18n::native_fonts::set_text(&mut text, &r.locale.text(&c.name_key));
                    }
                }
                CreatureText::DescBody => {
                    if let Some(c) = r.data.0.creatures.get(r.state.selected) {
                        sc_i18n::native_fonts::set_text(&mut text, &r.locale.text(&c.description_key));
                    }
                }
            }
        }
    }

    if is_list {
        for (row, mut bg) in &mut ui.rows {
            bg.0 = if row.0 == r.state.selected {
                SELECTION_COLOR
            } else {
                Color::NONE
            };
        }
    }

    if is_desc && r.state.rendered_desc != Some(r.state.selected) {
        for e in &ui.stage_entities {
            commands.entity(e).despawn();
        }
        let target = *ui.desc_content;
        commands.entity(target).despawn_related::<Children>();
        if let Some(c) = r.data.0.creatures.get(r.state.selected) {
            let preview_handle = ensure_preview_target(&mut r.images, &mut r.state);
            spawn_preview_stage(
                &mut commands,
                &assets,
                preview_handle.clone(),
                &c.model,
                &c.texture,
            );
            let bool_key = |b: bool| {
                encyclopedia_ui::PropValue::Key(if b { "ui-common-yes" } else { "ui-common-no" })
            };
            let col1 = vec![
                ("ui-bestiary-prop-mass", encyclopedia_ui::PropValue::Text(format!("{} kg", encyclopedia_ui::fmt_f32(c.mass)))),
                ("ui-bestiary-prop-resilience", encyclopedia_ui::PropValue::Text(encyclopedia_ui::fmt_f32(c.resilience))),
                ("ui-bestiary-prop-attack", encyclopedia_ui::PropValue::Text(encyclopedia_ui::fmt_f32(c.attack_power))),
                ("ui-bestiary-prop-speed", encyclopedia_ui::PropValue::Text(encyclopedia_ui::fmt_f32(c.speed))),
            ];
            let col2 = vec![
                ("ui-bestiary-prop-jump", encyclopedia_ui::PropValue::Text(format!("{} m", encyclopedia_ui::fmt_f32(c.jump_height)))),
                ("ui-bestiary-prop-herding", bool_key(c.is_herding)),
                ("ui-bestiary-prop-ridden", bool_key(c.can_be_ridden)),
                ("ui-bestiary-prop-egg", bool_key(c.has_spawner_egg)),
            ];
            let desc = r.locale.text(&c.description_key);
            let count = r.data.0.creatures.len();
            let selected = r.state.selected;
            commands.entity(target).with_children(|p| {
                p.spawn(Node {
                    width: Val::Percent(100.),
                    flex_direction: FlexDirection::Row,
                    align_items: AlignItems::Center,
                    justify_content: JustifyContent::SpaceBetween,
                    padding: UiRect::horizontal(Val::Px(10.)),
                    flex_shrink: 0.,
                    ..default()
                })
                .with_children(|p| {
                    let l = encyclopedia_ui::arrow_button(
                        p,
                        &assets,
                        frontend::ARROW_LEFT,
                        (Action::PrevDesc, PrevDescBtn),
                        selected > 0,
                    );
                    p.commands().entity(l).observe(activate);
                    p.spawn(Node {
                        flex_direction: FlexDirection::Row,
                        align_items: AlignItems::Center,
                        column_gap: Val::Px(10.),
                        ..default()
                    })
                    .with_children(|p| {
                        p.spawn((
                            ImageNode::new(preview_handle),
                            Node {
                                width: Val::Px(220.),
                                height: Val::Px(150.),
                                ..default()
                            },
                            Pickable::IGNORE,
                        ));
                        p.spawn((
                            CreatureText::DescName,
                            sc_ui_hud::ui::label(&r.locale.text(&c.name_key), 32.),
                            TextColor(Color::WHITE),
                            frontend::shadow(),
                        ));
                    });
                    let rv = encyclopedia_ui::arrow_button(
                        p,
                        &assets,
                        frontend::ARROW_RIGHT,
                        (Action::NextDesc, NextDescBtn),
                        selected + 1 < count,
                    );
                    p.commands().entity(rv).observe(activate);
                });
                p.spawn(Node {
                    width: Val::Percent(100.),
                    flex_grow: 1.,
                    flex_basis: Val::Px(0.),
                    min_height: Val::Px(0.),
                    position_type: PositionType::Relative,
                    overflow: Overflow::clip(),
                    ..default()
                })
                .with_children(|p| {
                    let scroll = frontend::scroll_area(p, |p| {
                        p.spawn((
                            CreatureText::DescBody,
                            sc_ui_hud::ui::label(&desc, 18.),
                            TextColor(Color::WHITE),
                            TextLayout::justify(Justify::Center),
                            Node {
                                width: Val::Percent(100.),
                                padding: UiRect::horizontal(Val::Px(10.)),
                                ..default()
                            },
                        ));
                    });
                    p.commands().entity(scroll).insert(ScrollArea);
                });
                encyclopedia_ui::spawn_properties(p, &r.locale, &col1, &col2, 40.);
                if !c.loot.is_empty() {
                    p.spawn(Node {
                        flex_direction: FlexDirection::Row,
                        align_items: AlignItems::Center,
                        justify_content: JustifyContent::Center,
                        column_gap: Val::Px(12.),
                        flex_shrink: 0.,
                        ..default()
                    })
                    .with_children(|p| {
                        p.spawn((
                            sc_ui_hud::ui::label(&r.locale.text("ui-bestiary-drops"), 18.),
                            Localized("ui-bestiary-drops"),
                            TextColor(MUTED_TEXT),
                        ));
                        for item in &c.loot {
                            let range = if item.min == item.max {
                                format!("{}", item.min)
                            } else {
                                format!("{}-{}", item.min, item.max)
                            };
                            let pct = if item.probability < 0.999 {
                                format!(" ({}%)", (item.probability * 100.).round() as i32)
                            } else {
                                String::new()
                            };
                            p.spawn(Node {
                                flex_direction: FlexDirection::Row,
                                align_items: AlignItems::Center,
                                column_gap: Val::Px(4.),
                                ..default()
                            })
                            .with_children(|p| {
                                encyclopedia_ui::spawn_item_icon(p, item.value, 32.);
                                p.spawn((
                                    sc_ui_hud::ui::label(&format!("{range}{pct}"), 16.),
                                    TextColor(Color::WHITE),
                                ));
                            });
                        }
                    });
                }
            });
        }
        r.state.rendered_desc = Some(r.state.selected);
    }
}

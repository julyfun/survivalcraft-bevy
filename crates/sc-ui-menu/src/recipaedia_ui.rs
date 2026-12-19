//! Recipaedia screens: category list, block description, and crafting/smelting recipes.
use crate::encyclopedia_ui::{self, AREA_BG, AREA_BORDER, MUTED_TEXT, SELECTION_COLOR};
use bevy::{
    ecs::system::SystemParam,
    input_focus::tab_navigation::{TabGroup, TabIndex},
    prelude::*,
    ui_widgets::{Activate, Button, ScrollArea},
};
use sc_client::{Page, Session};
use sc_i18n::i18n::{I18n, Localized};
use sc_ui_hud::ui::frontend::{self, ButtonStyle};
use sc_world::catalog::{Catalog, Recipe};
use serde::Deserialize;
use std::collections::HashMap;

#[derive(Deserialize)]
struct RecipaediaData {
    categories: Vec<String>,
    entries: Vec<RecipaediaEntry>,
    recipe_desc_keys: Vec<String>,
}

#[derive(Deserialize)]
struct RecipaediaEntry {
    value: u32,
    category: String,
    name: String,
    description_key: String,
    recipe_indices: Vec<usize>,
    props: serde_json::Map<String, serde_json::Value>,
}

#[derive(Resource)]
struct Data {
    raw: RecipaediaData,
    by_category: Vec<Vec<usize>>,
    crafting_lookup: HashMap<String, u32>,
}

#[derive(Resource, Default)]
struct State {
    category: usize,
    selected: usize,
    recipe_index: usize,
    last_click: Option<(usize, f64)>,
    scroll_y: f32,
    rendered_locale: String,
    rendered_cat: Option<usize>,
    rendered_desc: Option<(usize, usize)>,
    rendered_recipe: Option<(usize, usize, usize)>,
}

#[derive(Component)]
struct ListRoot;
#[derive(Component)]
struct DescRoot;
#[derive(Component)]
struct RecipesRoot;
#[derive(Component)]
struct ListContent;
#[derive(Component)]
struct DescContent;
#[derive(Component)]
struct RecipesContent;
#[derive(Component)]
struct CategoryLabel;
#[derive(Component)]
struct ListRow(usize);
#[derive(Component)]
struct PrevCatBtn;
#[derive(Component)]
struct NextCatBtn;
#[derive(Component)]
struct DescBtn;
#[derive(Component)]
struct RecipesBtn;
#[derive(Component)]
struct PrevDescBtn;
#[derive(Component)]
struct NextDescBtn;
#[derive(Component)]
struct PrevRecipeBtn;
#[derive(Component)]
struct NextRecipeBtn;

#[derive(Component, Clone, Copy)]
enum Action {
    Back,
    PrevCategory,
    NextCategory,
    Select(usize),
    OpenDesc,
    OpenRecipes,
    PrevDesc,
    NextDesc,
    PrevRecipe,
    NextRecipe,
}

pub fn install(app: &mut App) {
    let Ok(raw) = serde_json::from_str::<RecipaediaData>(include_str!("../../../data/recipaedia.json"))
    else {
        return;
    };
    let mut by_category = vec![Vec::new(); raw.categories.len()];
    for (idx, e) in raw.entries.iter().enumerate() {
        if let Some(ci) = raw.categories.iter().position(|c| c == &e.category) {
            by_category[ci].push(idx);
        }
    }
    let mut crafting_lookup = HashMap::new();
    for e in &raw.entries {
        crafting_lookup
            .entry(e.name.to_ascii_lowercase().replace(' ', ""))
            .or_insert(e.value);
    }
    app.insert_resource(Data {
        raw,
        by_category,
        crafting_lookup,
    })
    .init_resource::<State>()
    .add_systems(Startup, setup)
    .add_systems(Update, sync.after(sc_ui_hud::ui::navigation));
}

fn current_entry<'a>(data: &'a Data, state: &State) -> Option<&'a RecipaediaEntry> {
    let list = data.by_category.get(state.category)?;
    let &ei = list.get(state.selected)?;
    data.raw.entries.get(ei)
}

fn resolve_ingredient(token: &str, catalog: &Catalog, data: &Data) -> Option<u32> {
    let token = token.trim();
    if token.is_empty() {
        return None;
    }
    let (id_part, data_part) = match token.split_once(':') {
        Some((a, b)) => (a.trim(), b.trim().parse::<u32>().ok()),
        None => (token, None),
    };
    if let Some((&bid, _)) = catalog
        .blocks
        .iter()
        .filter(|(_, b)| b.crafting.eq_ignore_ascii_case(id_part))
        .min_by_key(|&(&bid, _)| bid)
    {
        let dv = data_part.unwrap_or(0);
        return Some((bid as u32) | (dv << 14));
    }
    data.crafting_lookup
        .get(&id_part.to_ascii_lowercase().replace('_', ""))
        .copied()
}

fn setup(mut commands: Commands, assets: Res<AssetServer>, locale: Res<I18n>) {
    // List screen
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
                (Text::new(""), Localized("ui-recipaedia-title")),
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
                align_items: AlignItems::Center,
                row_gap: Val::Px(10.),
                ..default()
            })
            .with_children(|p| {
                // Category selector row
                p.spawn(Node {
                    flex_direction: FlexDirection::Row,
                    align_items: AlignItems::Center,
                    justify_content: JustifyContent::Center,
                    column_gap: Val::Px(20.),
                    flex_shrink: 0.,
                    ..default()
                })
                .with_children(|p| {
                    let prev = encyclopedia_ui::arrow_button(
                        p,
                        &assets,
                        frontend::ARROW_LEFT,
                        (Action::PrevCategory, NavBtn::PrevCat),
                        false,
                    );
                    p.commands().entity(prev).observe(activate);
                    p.spawn(Node {
                        width: Val::Px(340.),
                        height: Val::Px(60.),
                        justify_content: JustifyContent::Center,
                        align_items: AlignItems::Center,
                        ..default()
                    })
                    .with_children(|p| {
                        p.spawn((
                            CategoryLabel,
                            sc_ui_hud::ui::label("", 28.),
                            TextColor(Color::WHITE),
                            frontend::shadow(),
                        ));
                    });
                    let next = encyclopedia_ui::arrow_button(
                        p,
                        &assets,
                        frontend::ARROW_RIGHT,
                        (Action::NextCategory, NavBtn::NextCat),
                        true,
                    );
                    p.commands().entity(next).observe(activate);
                });
                // Blocks list panel (Styles/Area: black alpha 192)
                p.spawn((
                    ListContent,
                    encyclopedia_ui::list_panel(
                        AREA_BG,
                        AREA_BORDER,
                        UiRect::axes(Val::Px(5.), Val::Px(3.)),
                    ),
                ));
                // Bottom Description & Recipes buttons
                p.spawn(Node {
                    flex_direction: FlexDirection::Row,
                    justify_content: JustifyContent::Center,
                    align_items: AlignItems::Center,
                    column_gap: Val::Px(20.),
                    flex_shrink: 0.,
                    ..default()
                })
                .with_children(|p| {
                    p.spawn((
                        Button,
                        NavBtn::Desc,
                        Action::OpenDesc,
                        TabIndex(0),
                        frontend::button(310., 60., ButtonStyle::Neutral),
                    ))
                    .with_children(|p| frontend::label(p, "ui-recipaedia-description-button", 24.))
                    .observe(activate);
                    p.spawn((
                        Button,
                        NavBtn::Recipes,
                        Action::OpenRecipes,
                        TabIndex(0),
                        frontend::button(310., 60., ButtonStyle::Neutral),
                    ))
                    .with_children(|p| frontend::label(p, "ui-recipaedia-recipes-button", 24.))
                    .observe(activate);
                });
            });
        });

    // Description screen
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
                (Text::new(""), Localized("ui-recipaedia-description-title")),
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
                    row_gap: Val::Px(20.),
                    ..default()
                },
            ));
        });

    // Recipes screen
    commands
        .spawn((
            RecipesRoot,
            frontend::screen(),
            GlobalZIndex(100),
            Visibility::Hidden,
            TabGroup::default(),
        ))
        .with_children(|p| {
            let back = frontend::sidebar(
                p,
                (Text::new(""), Localized("ui-recipaedia-recipes-title")),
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
                flex_direction: FlexDirection::Row,
                align_items: AlignItems::Center,
                justify_content: JustifyContent::SpaceBetween,
                column_gap: Val::Px(20.),
                ..default()
            })
            .with_children(|p| {
                let prev = encyclopedia_ui::arrow_button(
                    p,
                    &assets,
                    frontend::ARROW_LEFT,
                    (Action::PrevRecipe, NavBtn::PrevRecipe),
                    false,
                );
                p.commands().entity(prev).observe(activate);
                p.spawn((
                    RecipesContent,
                    Node {
                        flex_grow: 1.,
                        flex_basis: Val::Px(0.),
                        flex_direction: FlexDirection::Column,
                        align_items: AlignItems::Center,
                        justify_content: JustifyContent::Center,
                        row_gap: Val::Px(10.),
                        ..default()
                    },
                ));
                let next = encyclopedia_ui::arrow_button(
                    p,
                    &assets,
                    frontend::ARROW_RIGHT,
                    (Action::NextRecipe, NavBtn::NextRecipe),
                    false,
                );
                p.commands().entity(next).observe(activate);
            });
        });
}

#[derive(SystemParam)]
struct ActivateCtx<'w, 's> {
    time: Res<'w, Time<Real>>,
    data: Res<'w, Data>,
    game: ResMut<'w, Session>,
    state: ResMut<'w, State>,
    list_scroll: Single<'w, 's, &'static ScrollPosition, With<ListContent>>,
}

fn activate(
    event: On<Activate>,
    actions: Query<&Action>,
    mut commands: Commands,
    assets: Res<AssetServer>,
    mut ctx: ActivateCtx,
) {
    let (time, data, game, state, list_scroll) = (
        ctx.time,
        ctx.data,
        &mut ctx.game,
        &mut ctx.state,
        ctx.list_scroll,
    );
    if game.playing
        || frontend::transitioning(game)
        || !matches!(
            game.page,
            Page::Recipaedia | Page::RecipaediaDescription | Page::RecipaediaRecipes
        )
    {
        return;
    }
    let Ok(&action) = actions.get(event.entity) else {
        return;
    };
    let cat_len = data.by_category.get(state.category).map_or(0, Vec::len);
    match action {
        Action::Back => {
            if let Some(parent) = game.page.encyclopedia_parent() {
                frontend::navigate_quietly(game, parent);
            }
        }
        Action::PrevCategory => {
            if state.category == 0 {
                return;
            }
            state.category -= 1;
            state.selected = 0;
            state.recipe_index = 0;
            state.last_click = None;
            state.scroll_y = 0.;
            state.rendered_cat = None;
        }
        Action::NextCategory => {
            if state.category + 1 >= data.raw.categories.len() {
                return;
            }
            state.category += 1;
            state.selected = 0;
            state.recipe_index = 0;
            state.last_click = None;
            state.scroll_y = 0.;
            state.rendered_cat = None;
        }
        Action::Select(idx) => {
            let now = time.elapsed_secs_f64();
            let double = state
                .last_click
                .is_some_and(|(prev, t)| prev == idx && now - t <= 0.45);
            state.selected = idx;
            state.recipe_index = 0;
            state.last_click = Some((idx, now));
            if double {
                state.scroll_y = list_scroll.y;
                state.rendered_desc = None;
                frontend::navigate_quietly(game, Page::RecipaediaDescription);
            }
        }
        Action::OpenDesc => {
            if current_entry(&data, state).is_none() {
                return;
            }
            state.scroll_y = list_scroll.y;
            state.rendered_desc = None;
            frontend::navigate_quietly(game, Page::RecipaediaDescription);
        }
        Action::OpenRecipes => {
            let has_recipes = current_entry(&data, state)
                .is_some_and(|e| !e.recipe_indices.is_empty());
            if !has_recipes {
                return;
            }
            state.scroll_y = list_scroll.y;
            state.recipe_index = 0;
            state.rendered_recipe = None;
            frontend::navigate_quietly(game, Page::RecipaediaRecipes);
        }
        Action::PrevDesc => {
            if state.selected == 0 {
                return;
            }
            state.selected -= 1;
            state.recipe_index = 0;
            state.rendered_desc = None;
        }
        Action::NextDesc => {
            if state.selected + 1 >= cat_len {
                return;
            }
            state.selected += 1;
            state.recipe_index = 0;
            state.rendered_desc = None;
        }
        Action::PrevRecipe => {
            if state.recipe_index == 0 {
                return;
            }
            state.recipe_index -= 1;
            state.rendered_recipe = None;
        }
        Action::NextRecipe => {
            let rlen = current_entry(&data, state).map_or(0, |e| e.recipe_indices.len());
            if state.recipe_index + 1 >= rlen {
                return;
            }
            state.recipe_index += 1;
            state.rendered_recipe = None;
        }
    }
    if game.sound {
        frontend::click(&mut commands, &assets);
    }
}

type Roots<'w, 's> = ParamSet<
    'w,
    's,
    (
        Single<'w, 's, &'static mut Visibility, With<ListRoot>>,
        Single<'w, 's, &'static mut Visibility, With<DescRoot>>,
        Single<'w, 's, &'static mut Visibility, With<RecipesRoot>>,
    ),
>;

#[derive(Component)]
enum NavBtn {
    PrevCat,
    NextCat,
    Desc,
    Recipes,
    PrevRecipe,
    NextRecipe,
}

#[derive(SystemParam)]
struct SyncCtx<'w, 's> {
    roots: Roots<'w, 's>,
    list_content: Single<'w, 's, (Entity, &'static mut ScrollPosition), With<ListContent>>,
    desc_content: Single<'w, 's, Entity, With<DescContent>>,
    recipes_content: Single<'w, 's, Entity, With<RecipesContent>>,
    cat_label: Single<'w, 's, &'static mut Text, With<CategoryLabel>>,
    rows: Query<'w, 's, (&'static ListRow, &'static mut BackgroundColor)>,
    buttons: Query<'w, 's, (Entity, &'static NavBtn)>,
}

#[derive(SystemParam)]
struct SyncData<'w> {
    locale: Res<'w, I18n>,
    catalog: Res<'w, Catalog>,
    data: Res<'w, Data>,
    game: Res<'w, Session>,
    state: ResMut<'w, State>,
}

fn sync(
    mut commands: Commands,
    assets: Res<AssetServer>,
    mut d: SyncData,
    mut ui: SyncCtx,
) {
    let locale = d.locale;
    let catalog = d.catalog;
    let data = d.data;
    let game = d.game;
    let state = &mut d.state;
    let is_list = game.page == Page::Recipaedia;
    let is_desc = game.page == Page::RecipaediaDescription;
    let is_rec = game.page == Page::RecipaediaRecipes;
    ui.roots.p0().set_if_neq(if is_list { Visibility::Inherited } else { Visibility::Hidden });
    ui.roots.p1().set_if_neq(if is_desc { Visibility::Inherited } else { Visibility::Hidden });
    ui.roots.p2().set_if_neq(if is_rec { Visibility::Inherited } else { Visibility::Hidden });

    let (list_entity, mut list_scroll) = ui.list_content.into_inner();
    let cur_locale = locale.code();
    if state.rendered_locale != cur_locale {
        if is_list {
            state.scroll_y = list_scroll.y;
        }
        state.rendered_locale = cur_locale.to_owned();
        state.rendered_cat = None;
        state.rendered_desc = None;
        state.rendered_recipe = None;
    }
    if is_list && state.rendered_cat != Some(state.category) {
        let cat_name = data
            .raw
            .categories
            .get(state.category)
            .map(|c| {
                let key = format!("ui-recipaedia-cat-{}", c.to_ascii_lowercase());
                locale.text(&key)
            })
            .unwrap_or_default();
        sc_i18n::native_fonts::set_text(&mut ui.cat_label, &cat_name);
        commands.entity(list_entity).despawn_related::<Children>();
        let indices = &data.by_category[state.category];
        commands.entity(list_entity).with_children(|p| {
            for (row_idx, &ei) in indices.iter().enumerate() {
                let entry = &data.raw.entries[ei];
                let name = locale.item_name(entry.value, &entry.name);
                let detail = if entry.description_key.is_empty() {
                    String::new()
                } else {
                    locale.text(&entry.description_key)
                };
                let bg = if row_idx == state.selected {
                    SELECTION_COLOR
                } else {
                    Color::NONE
                };
                p.spawn((
                    Button,
                    ListRow(row_idx),
                    Action::Select(row_idx),
                    TabIndex(0),
                    Node {
                        width: Val::Percent(100.),
                        height: Val::Px(70.),
                        flex_shrink: 0.,
                        flex_direction: FlexDirection::Row,
                        align_items: AlignItems::Center,
                        column_gap: Val::Px(10.),
                        padding: UiRect::horizontal(Val::Px(6.)),
                        ..default()
                    },
                    BackgroundColor(bg),
                ))
                .with_children(|p| {
                    encyclopedia_ui::spawn_item_icon(p, entry.value, 64.);
                    p.spawn(Node {
                        flex_grow: 1.,
                        flex_basis: Val::Px(0.),
                        flex_direction: FlexDirection::Column,
                        justify_content: JustifyContent::Center,
                        overflow: Overflow::clip(),
                        ..default()
                    })
                    .with_children(|p| {
                        p.spawn((
                            sc_ui_hud::ui::label(&name, 26.),
                            TextColor(Color::WHITE),
                            frontend::shadow(),
                            TextLayout::no_wrap(),
                        ));
                        if !detail.is_empty() {
                            let (preview, preview_text) = encyclopedia_ui::LinePreview::new(&detail, 1);
                            p.spawn((
                                preview,
                                sc_ui_hud::ui::label(&preview_text, 16.),
                                TextColor(MUTED_TEXT),
                                Node {
                                    width: Val::Percent(100.),
                                    max_height: Val::Px(26.),
                                    overflow: Overflow::clip(),
                                    ..default()
                                },
                            ));
                        }
                    });
                })
                .observe(activate);
            }
        });
        list_scroll.y = state.scroll_y;
        state.rendered_cat = Some(state.category);
    }

    if is_list {
        for (row, mut bg) in &mut ui.rows {
            bg.0 = if row.0 == state.selected {
                SELECTION_COLOR
            } else {
                Color::NONE
            };
        }
    }

    let entry = current_entry(&data, state);
    let has_entry = entry.is_some();
    let rlen = entry.map_or(0, |e| e.recipe_indices.len());
    for (e, btn) in &ui.buttons {
        let enabled = match btn {
            NavBtn::PrevCat => state.category > 0,
            NavBtn::NextCat => state.category + 1 < data.raw.categories.len(),
            NavBtn::Desc => has_entry,
            NavBtn::Recipes => rlen > 0,
            NavBtn::PrevRecipe => state.recipe_index > 0,
            NavBtn::NextRecipe => state.recipe_index + 1 < rlen,
        };
        if enabled {
            commands.entity(e).remove::<bevy::ui::InteractionDisabled>();
        } else {
            commands.entity(e).insert(bevy::ui::InteractionDisabled);
        }
    }

    if is_desc && state.rendered_desc != Some((state.category, state.selected)) {
        let target = *ui.desc_content;
        commands.entity(target).despawn_related::<Children>();
        if let Some(entry) = entry {
            let cat_len = data.by_category[state.category].len();
            let desc_text = if entry.description_key.is_empty() {
                String::new()
            } else {
                locale.text(&entry.description_key)
            };
            let mut props = Vec::new();
            for (json_k, ftl_k) in [
                ("stack", "ui-recipaedia-prop-stack"),
                ("dig_resilience", "ui-recipaedia-prop-dig"),
                ("explosion_resilience", "ui-recipaedia-prop-blast"),
                ("fuel_heat", "ui-recipaedia-prop-fuel-heat"),
                ("fuel_duration", "ui-recipaedia-prop-fuel-time"),
                ("melee_power", "ui-recipaedia-prop-melee"),
                ("projectile_power", "ui-recipaedia-prop-projectile"),
                ("durability", "ui-recipaedia-prop-durability"),
                ("nutrition", "ui-recipaedia-prop-nutrition"),
                ("rot_period", "ui-recipaedia-prop-rot"),
            ] {
                if let Some(v) = entry.props.get(json_k) {
                    props.push((ftl_k, encyclopedia_ui::PropValue::Text(encyclopedia_ui::fmt_num(v))));
                }
            }
            let mid = props.len().div_ceil(2);
            let (col1, col2) = props.split_at(mid);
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
                        state.selected > 0,
                    );
                    p.commands().entity(l).observe(activate);
                    p.spawn(Node {
                        flex_direction: FlexDirection::Row,
                        align_items: AlignItems::Center,
                        column_gap: Val::Px(20.),
                        ..default()
                    })
                    .with_children(|p| {
                        encyclopedia_ui::spawn_item_icon(p, entry.value, 112.);
                        p.spawn((
                            sc_ui_hud::ui::label(&locale.item_name(entry.value, &entry.name), 32.),
                            TextColor(Color::WHITE),
                            frontend::shadow(),
                        ));
                    });
                    let r = encyclopedia_ui::arrow_button(
                        p,
                        &assets,
                        frontend::ARROW_RIGHT,
                        (Action::NextDesc, NextDescBtn),
                        state.selected + 1 < cat_len,
                    );
                    p.commands().entity(r).observe(activate);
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
                            sc_ui_hud::ui::label(&desc_text, 18.),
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
                encyclopedia_ui::spawn_properties(p, &locale, col1, col2, 60.);
            });
        }
        state.rendered_desc = Some((state.category, state.selected));
    }

    if is_rec && state.rendered_recipe != Some((state.category, state.selected, state.recipe_index)) {
        let target = *ui.recipes_content;
        commands.entity(target).despawn_related::<Children>();
        if let Some(entry) = entry
            && let Some(&ri) = entry.recipe_indices.get(state.recipe_index)
            && let Some(recipe) = catalog.recipes.get(ri)
        {
            let desc = data
                .raw
                .recipe_desc_keys
                .get(ri)
                .filter(|k| !k.is_empty())
                .map(|k| locale.text(k))
                .unwrap_or_default();
            spawn_recipe_view(&mut commands, target, recipe, &desc, &locale, &catalog, &data);
        }
        state.rendered_recipe = Some((state.category, state.selected, state.recipe_index));
    }
}

fn spawn_recipe_view(
    commands: &mut Commands,
    target: Entity,
    recipe: &Recipe,
    desc: &str,
    locale: &I18n,
    catalog: &Catalog,
    data: &Data,
) {
    let smelting = recipe.heat > 0.;
    let title_key = if smelting {
        "ui-recipaedia-smelt-title"
    } else {
        "ui-recipaedia-craft-title"
    };
    let flat: Vec<Option<u32>> = recipe
        .pattern
        .iter()
        .flat_map(|row| row.iter())
        .map(|tok| resolve_ingredient(tok, catalog, data))
        .collect();
    commands.entity(target).with_children(|p| {
        p.spawn((
            sc_ui_hud::ui::label(&locale.text(title_key), 32.),
            Localized(title_key),
            TextColor(Color::WHITE),
            frontend::shadow(),
        ));
        p.spawn(Node {
            width: Val::Px(400.),
            min_height: Val::Px(44.),
            justify_content: JustifyContent::Center,
            align_items: AlignItems::Start,
            ..default()
        })
        .with_children(|p| {
            p.spawn((
                sc_ui_hud::ui::label(desc, 18.),
                TextColor(Color::WHITE),
                TextLayout::justify(Justify::Center),
            ));
        });
        p.spawn((
            Node {
                width: Val::Px(400.),
                height: Val::Px(280.),
                border: UiRect::all(Val::Px(3.)),
                flex_direction: FlexDirection::Row,
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                column_gap: Val::Px(14.),
                ..default()
            },
            BackgroundColor(Color::srgb_u8(120, 120, 120)),
            BorderColor {
                top: Color::srgb_u8(180, 180, 180),
                left: Color::srgb_u8(160, 160, 160),
                right: Color::srgb_u8(80, 80, 80),
                bottom: Color::srgb_u8(60, 60, 60),
            },
        ))
        .with_children(|p| {
            if smelting {
                p.spawn(Node {
                    flex_direction: FlexDirection::Column,
                    align_items: AlignItems::Center,
                    row_gap: Val::Px(10.),
                    ..default()
                })
                .with_children(|p| {
                    p.spawn(Node {
                        flex_direction: FlexDirection::Row,
                        column_gap: Val::Px(4.),
                        ..default()
                    })
                    .with_children(|p| {
                        for i in 0..2 {
                            encyclopedia_ui::spawn_recipe_slot(p, flat.get(i).copied().flatten(), 1);
                        }
                    });
                    // Recessed fuel fire slots matching SmeltingRecipe.xml (3x 24x44)
                    p.spawn(Node {
                        flex_direction: FlexDirection::Row,
                        ..default()
                    })
                    .with_children(|p| {
                        for _ in 0..3 {
                            p.spawn((
                                Node {
                                    width: Val::Px(24.),
                                    height: Val::Px(44.),
                                    border: UiRect::all(Val::Px(2.)),
                                    ..default()
                                },
                                BackgroundColor(Color::srgba(1., 0.42, 0.08, 0.55)),
                                BorderColor::all(Color::srgba(0., 0., 0., 0.45)),
                            ));
                        }
                    });
                });
            } else {
                p.spawn(Node {
                    display: Display::Grid,
                    grid_template_columns: RepeatedGridTrack::px(3, 72.),
                    grid_template_rows: RepeatedGridTrack::px(3, 72.),
                    row_gap: Val::Px(2.),
                    column_gap: Val::Px(2.),
                    ..default()
                })
                .with_children(|p| {
                    for i in 0..9 {
                        encyclopedia_ui::spawn_recipe_slot(p, flat.get(i).copied().flatten(), 1);
                    }
                });
            }
            encyclopedia_ui::spawn_recipe_arrow(p, 36.);
            encyclopedia_ui::spawn_recipe_slot(p, Some(recipe.result), recipe.count);
        });
    });
}

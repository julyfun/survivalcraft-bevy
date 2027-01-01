use super::*;
use bevy::ui_widgets::{
    Slider, SliderDragState, SliderRange, SliderStep, SliderThumb, SliderValue, TrackClick,
    ValueChange,
};
use protocol_core::{MAX_SIZE, MIN_SIZE};
use sc_client::bridge::WorldScoped;
use sc_i18n::i18n::Localized;
use sc_ui_hud::{
    inventory_skin::Skin,
    ui::frontend::{self, ButtonStyle},
};

pub fn install(app: &mut App) {
    app.add_systems(
        Update,
        sync.after(keyboard)
            .before(sc_client::bridge::CursorSet)
            .run_if(world_active),
    );
}

#[derive(Component, Clone, Copy, PartialEq)]
enum Tab {
    Params,
    Abilities,
    Limits,
}

#[derive(Component)]
struct Panel(Tab);

#[derive(Component)]
struct Page(Tab);

#[derive(Component)]
struct Tick;

#[derive(Component, Clone, Copy)]
struct Axis(u8);

fn rect(x: f32, y: f32, w: f32, h: f32) -> Node {
    Node {
        position_type: PositionType::Absolute,
        left: px(x),
        top: px(y),
        width: px(w),
        height: px(h),
        align_items: AlignItems::Center,
        justify_content: JustifyContent::Center,
        ..default()
    }
}

fn cabinet(editor: &edit_ui::State, client: &Client) -> Option<Cabinet> {
    let cell = editor.external_block()?;
    let eye = client.avatar?.eye;
    client
        .protocols
        .cabinets
        .iter()
        .copied()
        .find(|c| c.cell == cell && c.accessible(client.id, eye))
}

fn activate(
    event: On<Activate>,
    mut commands: Commands,
    assets: Res<AssetServer>,
    game: Res<Session>,
    editor: Res<edit_ui::State>,
    mut client: ResMut<Client>,
    (tabs, mut panel): (Query<&Tab>, Single<&mut Panel>),
) {
    if let Ok(tab) = tabs.get(event.entity) {
        if panel.0 == *tab {
            return;
        }
        panel.0 = *tab;
    } else if let Some(c) = cabinet(&editor, &client) {
        client.queue(Intent::ProtocolCore(Action::Enable(c.cell, !c.enabled)));
    } else {
        return;
    }
    if game.sound {
        frontend::click(&mut commands, &assets);
    }
}

#[derive(Component)]
enum Pending {
    Editing,
    Sent(u64),
}

fn slide(event: On<ValueChange<f32>>, mut commands: Commands) {
    let value = event.value.round();
    commands
        .entity(event.source)
        .insert((SliderValue(value), Pending::Editing));
}

fn build(commands: &mut Commands, assets: &AssetServer, c: Cabinet) {
    commands
        .spawn((
            WorldScoped,
            Panel(Tab::Abilities),
            ui::inventory_panel_root(),
            Pickable::IGNORE,
            ZIndex(51),
            ui::panel_motion::Motion::opening(),
        ))
        .with_children(|root| {
            root.spawn(Node {
                width: px(614.),
                height: px(382.),
                ..default()
            })
            .with_children(|p| {
                p.spawn((Skin("inventory-panel"), Pickable::IGNORE));
                for (i, (tab, key)) in [
                    (Tab::Params, "protocol-params"),
                    (Tab::Abilities, "protocol-abilities"),
                    (Tab::Limits, "protocol-limits"),
                ]
                .into_iter()
                .enumerate()
                {
                    p.spawn(rect(28. + i as f32 * 128., 36., 120., 52.))
                        .with_children(|wrap| {
                            wrap.spawn((
                                tab,
                                Button,
                                frontend::button(120., 52., ButtonStyle::Neutral),
                            ))
                            .observe(activate)
                            .with_child((frontend::button_text("", 21.), Localized(key)));
                        });
                }
                p.spawn((
                    Page(Tab::Params),
                    Node {
                        display: Display::None,
                        ..rect(28., 115., 376., 220.)
                    },
                ))
                .with_children(|params| {
                    for (i, (axis, key)) in [
                        (0, "protocol-length"),
                        (2, "protocol-width"),
                        (1, "protocol-height"),
                    ]
                    .into_iter()
                    .enumerate()
                    {
                        let y = i as f32 * 74.;
                        params
                            .spawn(rect(0., y, 82., 50.))
                            .with_child((Localized(key), ui::label("", 20.)));
                        params
                            .spawn((
                                Axis(axis),
                                Slider {
                                    track_click: TrackClick::Snap,
                                    ..default()
                                },
                                SliderRange::new(MIN_SIZE.ilog2() as f32, MAX_SIZE.ilog2() as f32),
                                SliderStep(1.),
                                SliderValue(c.size[axis as usize].max(MIN_SIZE).ilog2() as f32),
                                rect(90., y, 207., 50.),
                            ))
                            .observe(slide)
                            .with_children(|bar| {
                                bar.spawn((
                                    rect(0., 22., 207., 6.),
                                    BackgroundColor(Color::srgb_u8(24, 112, 0)),
                                    Pickable::IGNORE,
                                ));
                                bar.spawn((SliderThumb, frontend::slider_thumb()));
                            });
                        params
                            .spawn(rect(302., y, 74., 50.))
                            .with_child((Axis(axis), ui::label("", 19.)));
                    }
                });
                p.spawn((
                    Page(Tab::Limits),
                    Node {
                        display: Display::None,
                        ..rect(28., 100., 376., 240.)
                    },
                ))
                .with_child((
                    Localized("protocol-empty"),
                    ui::label("", 20.),
                    TextColor(frontend::DISABLED_TEXT),
                ));
                p.spawn((Page(Tab::Abilities), Button, rect(40., 122., 350., 64.)))
                    .observe(activate)
                    .with_children(|row| {
                        row.spawn((
                            reload_icon(assets),
                            rect(4., 10., 44., 44.),
                            Pickable::IGNORE,
                        ));
                        row.spawn((rect(56., 0., 212., 64.), Pickable::IGNORE))
                            .with_child((Localized("protocol-quick"), ui::label("", 24.)));
                        row.spawn((
                            Node {
                                border: UiRect::all(px(2.)),
                                ..rect(295., 12., 40., 40.)
                            },
                            BorderColor::all(Color::WHITE),
                            Pickable::IGNORE,
                        ))
                        .with_child((
                            Tick,
                            ImageNode {
                                image: assets.load("imported/Atlases/AtlasTexture.png"),
                                rect: Some(Rect::new(141., 425., 205., 489.)),
                                ..default()
                            },
                            Node {
                                width: px(34.),
                                height: px(34.),
                                ..default()
                            },
                            Pickable::IGNORE,
                        ));
                    });
                p.spawn(rect(436., 12., 144., 38.)).with_child((
                    Localized("protocol-fuel"),
                    ui::label("", 19.),
                    TextColor(frontend::DISABLED_TEXT),
                ));
                for i in 0..8 {
                    p.spawn(rect(
                        436. + (i % 2) as f32 * 72.,
                        52. + (i / 2) as f32 * 72.,
                        72.,
                        72.,
                    ))
                    .with_child((Skin("slot"), Pickable::IGNORE));
                }
            });
        });
}

type Sliders<'w, 's> = Query<
    'w,
    's,
    (
        Entity,
        &'static Axis,
        Ref<'static, SliderValue>,
        &'static SliderDragState,
        Has<bevy::ui::Pressed>,
        Option<&'static Pending>,
    ),
>;

#[allow(clippy::too_many_arguments)]
fn sync(
    mut commands: Commands,
    assets: Res<AssetServer>,
    mut editor: ResMut<edit_ui::State>,
    mut client: ResMut<Client>,
    panel: Query<(Entity, &Panel)>,
    mut pages: Query<(&Page, &mut Node)>,
    mut tabs: Query<(&Tab, &mut ButtonStyle)>,
    mut ticks: Query<&mut Visibility, With<Tick>>,
    sliders: Sliders,
    mut labels: Query<(&Axis, &mut Text)>,
) {
    let Some(c) = cabinet(&editor, &client) else {
        if editor.external_block().is_some() {
            editor.close();
        }
        for (id, _) in &panel {
            commands.entity(id).despawn();
        }
        return;
    };
    let Ok((_, panel)) = panel.single() else {
        build(&mut commands, &assets, c);
        return;
    };
    for (page, mut node) in &mut pages {
        node.reborrow()
            .map_unchanged(|n| &mut n.display)
            .set_if_neq(if page.0 == panel.0 {
                Display::Flex
            } else {
                Display::None
            });
    }
    for (tab, mut style) in &mut tabs {
        style.set_if_neq(if *tab == panel.0 {
            ButtonStyle::Green
        } else {
            ButtonStyle::Neutral
        });
    }
    for mut tick in &mut ticks {
        tick.set_if_neq(if c.enabled {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        });
    }
    for (id, axis, v, drag, pressed, pending) in &sliders {
        let size = c.size[axis.0 as usize].max(MIN_SIZE);
        let diameter = 1u16 << v.0 as u32;
        match pending {
            Some(Pending::Editing) if !pressed && !drag.dragging => {
                let request = Action::Resize(c.cell, axis.0, diameter);
                if let Some(seq) = client.queue_tracked(Intent::ProtocolCore(request)) {
                    client.forget_tracked(seq);
                    commands.entity(id).insert(Pending::Sent(seq));
                } else {
                    commands.entity(id).remove::<Pending>();
                }
            }
            Some(Pending::Sent(seq)) if client.snapshot_acknowledged >= *seq => {
                commands.entity(id).remove::<Pending>();
            }
            None if size.ilog2() != v.0 as u32 => {
                commands.entity(id).insert(SliderValue(size.ilog2() as f32));
            }
            _ => {}
        }
        if v.is_changed() {
            for (a, mut label) in &mut labels {
                if a.0 == axis.0 {
                    label.0 = format!("{diameter} m");
                }
            }
        }
    }
}

use super::*;

pub(super) fn request(
    browser: &Browser,
    directory: &mut crate::server_directory::Directory,
    delete: Option<PlayerId>,
) -> Result<(), String> {
    let server = browser
        .server_properties
        .as_ref()
        .ok_or("ui-server-management-unavailable")?;
    let world = server.world.as_ref().ok_or("ui-server-world-missing")?.id;
    let password = server.password.clone();
    let action = match delete {
        Some(id) => Remote::DeleteSavedCharacter {
            world,
            password,
            id,
        },
        None => Remote::ListCharacters { world, password },
    };
    directory.manage(
        &browser.library.root,
        ServerTarget::Direct(server.address),
        action,
    )
}

pub(super) fn draw(
    p: &mut ChildSpawnerCommands,
    actors: &[CharacterSummary],
    local_tokens: Option<&std::collections::BTreeMap<PlayerId, String>>,
    locale: &I18n,
    assets: &AssetServer,
    scroll: (MenuScroll, ScrollPosition),
) {
    p.spawn((frontend::list_panel(), scroll))
        .with_children(|p| {
            if actors.is_empty() {
                super::list_hint(p, "ui-characters-empty");
            }
            for actor in actors {
                let mut args = fluent_bundle::FluentArgs::new();
                args.set("level", actor.level.floor() as u32);
                args.set("respawns", actor.respawns);
                args.set(
                    "status",
                    locale.text(if actor.online {
                        "ui-character-online"
                    } else {
                        "ui-character-offline"
                    }),
                );
                let stats = locale.format("ui-character-stats", Some(&args));
                p.spawn(Node {
                    width: percent(100.),
                    padding: UiRect::axes(px(16.), px(10.)),
                    align_items: AlignItems::Center,
                    column_gap: px(16.),
                    flex_shrink: 0.,
                    ..default()
                })
                .with_children(|p| {
                    let path = sc_core::player_profile::texture_path(&actor.skin, actor.female);
                    p.spawn((
                        ImageNode {
                            image: assets.load(format!("imported/{path}")),
                            rect: Some(Rect::new(7., 1., 15., 9.)),
                            ..default()
                        },
                        Node {
                            width: px(56.),
                            height: px(56.),
                            flex_shrink: 0.,
                            ..default()
                        },
                    ));
                    p.spawn(Node {
                        flex_direction: FlexDirection::Column,
                        flex_grow: 1.,
                        min_width: px(0.),
                        ..default()
                    })
                    .with_children(|p| {
                        p.spawn(text(&actor.name, 24.));
                        p.spawn((text(&stats, 18.), TextColor(Color::srgb_u8(160, 160, 160))));
                        if let Some(token) = local_tokens.and_then(|map| map.get(&actor.id)) {
                            p.spawn((
                                text(&sc_world::server_management::mask_token(token), 16.),
                                TextColor(Color::srgb_u8(140, 175, 140)),
                            ));
                        }
                    });
                    if local_tokens.is_some_and(|map| map.contains_key(&actor.id)) {
                        p.spawn((
                            Button,
                            Action::CopyCharacterKey(actor.id),
                            frontend::button(96., 48., frontend::ButtonStyle::Neutral),
                        ))
                        .with_children(|p| frontend::label(p, "ui-character-key-copy", 18.))
                        .observe(activate);
                    }
                    let mut delete = p.spawn((
                        Button,
                        Action::DeleteSavedCharacter(actor.id),
                        frontend::button(118., 48., frontend::ButtonStyle::Neutral),
                    ));
                    if actor.online {
                        delete.insert(InteractionDisabled);
                    }
                    delete
                        .with_children(|p| frontend::label(p, "ui-world-delete", 21.))
                        .observe(activate);
                });
            }
        });
    error_label(p);
}

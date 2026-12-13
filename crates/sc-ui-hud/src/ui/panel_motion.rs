use bevy::{
    prelude::*,
    render::{Extract, ExtractSchedule, RenderApp},
    ui::UiSystems,
    ui_render::{ExtractedUiItem, ExtractedUiNodes, RenderUiSystems},
};

#[derive(Component, Default)]
#[require(Visibility, UiTransform)]
pub struct Motion {
    pub open: bool,
    progress: f32,
    dialog: bool,
}

#[derive(Component)]
#[require(BackgroundColor, Visibility)]
pub struct Backdrop(pub Entity);

/// Despawns a backdrop root once its target [`Motion`] finishes closing (or disappears).
#[derive(Component)]
pub struct DespawnWhenClosed;

pub(super) const BACKDROP_ALPHA: f32 = 0.78;

pub(super) fn fade_backdrop(
    mut commands: Commands,
    panels: Query<&Motion>,
    mut backdrops: Query<(
        Entity,
        &Backdrop,
        Has<DespawnWhenClosed>,
        &mut BackgroundColor,
        &mut Visibility,
    )>,
) {
    for (entity, backdrop, despawn, mut color, mut visibility) in &mut backdrops {
        let motion = panels.get(backdrop.0).ok();
        let alpha = BACKDROP_ALPHA * motion.map_or(0., Motion::progress);
        if despawn && motion.is_none_or(|m| !m.open && m.progress() <= 0.) {
            commands.entity(entity).despawn();
            continue;
        }
        color.set_if_neq(BackgroundColor(Color::srgba(0., 0., 0., alpha)));
        visibility.set_if_neq(if alpha > 0. {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        });
    }
}

impl Motion {
    pub fn opening() -> Self {
        Self {
            open: true,
            ..default()
        }
    }

    pub fn dialog() -> Self {
        Self {
            dialog: true,
            ..default()
        }
    }

    pub fn hide(&mut self) {
        self.open = false;
        self.progress = 0.;
    }

    pub fn show(&mut self) {
        self.open = true;
        self.progress = 1.;
    }

    pub fn progress(&self) -> f32 {
        self.progress
    }
}

#[derive(bevy::ecs::system::SystemParam)]
pub struct ActivePanel<'w, 's> {
    parents: Query<'w, 's, &'static ChildOf>,
    panels: Query<'w, 's, &'static Motion>,
}

impl ActivePanel<'_, '_> {
    pub fn contains(&self, entity: Entity) -> bool {
        self.parents
            .iter_ancestors(entity)
            .all(|parent| self.panels.get(parent).ok().is_none_or(|panel| panel.open))
    }
}

pub fn install(app: &mut App) {
    app.add_systems(
        PostUpdate,
        (advance, fade_backdrop)
            .chain()
            .before(UiSystems::Layout)
            .before(bevy::camera::visibility::VisibilitySystems::VisibilityPropagate),
    );
    if let Some(render) = app.get_sub_app_mut(RenderApp) {
        render.add_systems(
            ExtractSchedule,
            opacity.after(RenderUiSystems::ExtractInlineImages),
        );
    }
}

pub fn advance(
    time: Res<Time<Real>>,
    mut panels: Query<(&mut Motion, &mut Visibility, &mut UiTransform)>,
) {
    let dt = time.delta_secs();
    for (mut motion, mut visible, mut transform) in &mut panels {
        let step = 6. * if motion.dialog { dt } else { dt.min(0.1) };
        let progress = if motion.open {
            (motion.progress + step).min(1.)
        } else {
            (motion.progress - step).max(0.)
        };
        if motion.progress != progress {
            motion.progress = progress;
        }
        visible.set_if_neq(if progress > 0. {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        });
        // Dialogs use a different scale curve from HUD modal panels.
        let scale = if motion.dialog {
            0.75 + 0.25 * progress.powf(0.25)
        } else {
            0.5 + 0.5 * progress.powf(0.1)
        };
        transform
            .reborrow()
            .map_unchanged(|transform| &mut transform.scale)
            .set_if_neq(Vec2::splat(scale));
    }
}

fn opacity(
    nodes: ResMut<ExtractedUiNodes>,
    parents: Extract<Query<&ChildOf>>,
    panels: Extract<Query<&Motion>>,
) {
    if !panels
        .iter()
        .any(|motion| motion.progress > 0. && motion.progress < 1.)
    {
        return;
    }
    let nodes = nodes.into_inner();
    // The changing scale re-extracts every affected node, so these colors are
    // fresh source colors each frame rather than the previous frame's tint.
    for &entity in &nodes.changed {
        let amount = std::iter::once(entity.entity())
            .chain(parents.iter_ancestors(entity.entity()))
            .find_map(|ancestor| panels.get(ancestor).ok())
            .map_or(1., |motion| motion.progress);
        if amount >= 1. {
            continue;
        }
        if let Some((_, entries)) = nodes.uinodes.get_mut(&entity) {
            for node in entries.values_mut() {
                match &mut node.item {
                    ExtractedUiItem::Node { color, .. } => color.alpha *= amount,
                    ExtractedUiItem::Glyphs { glyphs } => {
                        for glyph in glyphs {
                            glyph.color.alpha *= amount;
                        }
                    }
                }
            }
        }
    }
}

#[test]
fn modal_stays_visible_during_its_exit_animation() {
    let mut app = App::new();
    app.add_plugins(MinimalPlugins)
        .insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(
            std::time::Duration::from_millis(20),
        ))
        .add_systems(PostUpdate, advance);
    let panel = app.world_mut().spawn(Motion::opening()).id();
    for _ in 0..12 {
        app.update();
    }
    assert_eq!(
        app.world().get::<UiTransform>(panel).unwrap().scale,
        Vec2::ONE
    );
    app.world_mut().get_mut::<Motion>(panel).unwrap().open = false;
    app.update();
    assert_eq!(
        app.world().get::<Visibility>(panel),
        Some(&Visibility::Inherited)
    );
    assert!((0. ..1.).contains(&app.world().get::<Motion>(panel).unwrap().progress));
    for _ in 0..9 {
        app.update();
    }
    assert_eq!(
        app.world().get::<Visibility>(panel),
        Some(&Visibility::Hidden)
    );
}

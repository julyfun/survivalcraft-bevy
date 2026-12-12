use bevy::{
    prelude::*,
    text::{EmSize, RemSize},
    ui::{
        ComputedStackIndex, ComputedUiRenderTargetInfo, ContentSize, FixedNode, IgnoreScroll,
        LayoutConfig, UiSystems,
    },
};

pub fn install(app: &mut App) {
    app.configure_sets(PostUpdate, UiSystems::Stack.after(UiSystems::Layout))
        .configure_sets(
            PostUpdate,
            (UiSystems::Layout, UiSystems::Stack).run_if(ui_changed),
        );
}

type LayoutInputs = (
    Changed<Node>,
    Changed<UiTransform>,
    Changed<Children>,
    Changed<ChildOf>,
    Changed<ContentSize>,
    Changed<ComputedUiRenderTargetInfo>,
    Changed<EmSize>,
    Changed<LayoutConfig>,
    Changed<Outline>,
    Changed<ScrollPosition>,
    Changed<IgnoreScroll>,
    Added<FixedNode>,
    Changed<ZIndex>,
    Changed<GlobalZIndex>,
    Added<ComputedStackIndex>,
);

type LayoutRemovals<'w, 's> = (
    RemovedComponents<'w, 's, Node>,
    RemovedComponents<'w, 's, Children>,
    RemovedComponents<'w, 's, FixedNode>,
    RemovedComponents<'w, 's, LayoutConfig>,
    RemovedComponents<'w, 's, Outline>,
    RemovedComponents<'w, 's, ScrollPosition>,
    RemovedComponents<'w, 's, IgnoreScroll>,
    RemovedComponents<'w, 's, ZIndex>,
    RemovedComponents<'w, 's, GlobalZIndex>,
    RemovedComponents<'w, 's, ComputedStackIndex>,
);

fn take_removals<C: Component>(removed: &mut RemovedComponents<C>) -> bool {
    let changed = !removed.is_empty();
    if changed {
        removed.clear();
    }
    changed
}

fn ui_changed(
    changed: Query<(), (With<Node>, Or<LayoutInputs>)>,
    rem_size: Res<RemSize>,
    (
        mut nodes,
        mut children,
        mut fixed,
        mut layout,
        mut outlines,
        mut scroll,
        mut ignore_scroll,
        mut z,
        mut global_z,
        mut stack,
    ): LayoutRemovals,
    ui_nodes: Query<(), With<Node>>,
) -> bool {
    // Content measurement and propagation run before Layout. Paint-only changes
    // still reach the renderer, while stable geometry and hit order stay cached.
    let removed = take_removals(&mut nodes)
        | take_removals(&mut fixed)
        | take_removals(&mut layout)
        | take_removals(&mut outlines)
        | take_removals(&mut scroll)
        | take_removals(&mut ignore_scroll)
        | take_removals(&mut z)
        | take_removals(&mut global_z)
        | take_removals(&mut stack);
    let children_removed = children.read().any(|entity| ui_nodes.contains(entity));
    // Consume the whole batch so a second removal cannot invalidate the next frame.
    children.clear();
    removed || children_removed || rem_size.is_changed() || !changed.is_empty()
}

#[cfg(test)]
#[test]
fn stable_ui_keeps_layout_and_stack_until_geometry_or_order_changes() {
    #[derive(Resource, Default)]
    struct Runs([u32; 2]);

    let mut app = App::new();
    app.init_resource::<RemSize>()
        .init_resource::<Runs>()
        .add_systems(
            PostUpdate,
            (|mut runs: ResMut<Runs>| runs.0[0] += 1).in_set(UiSystems::Layout),
        )
        .add_systems(
            PostUpdate,
            (|mut runs: ResMut<Runs>| runs.0[1] += 1).in_set(UiSystems::Stack),
        );
    install(&mut app);

    let [child, other_child] = std::array::from_fn(|_| {
        let parent = app.world_mut().spawn(Node::default()).id();
        app.world_mut()
            .spawn((Node::default(), ChildOf(parent)))
            .id()
    });
    app.update();
    app.update();
    assert_eq!(app.world().resource::<Runs>().0, [1, 1]);

    app.world_mut()
        .entity_mut(child)
        .insert(BackgroundColor(Color::WHITE));
    app.update();
    assert_eq!(app.world().resource::<Runs>().0, [1, 1]);

    app.world_mut()
        .entity_mut(child)
        .insert(ScrollPosition(Vec2::X));
    app.update();
    assert_eq!(app.world().resource::<Runs>().0, [2, 2]);

    app.world_mut().entity_mut(child).remove::<ChildOf>();
    app.world_mut().entity_mut(other_child).remove::<ChildOf>();
    app.update();
    app.update();
    assert_eq!(app.world().resource::<Runs>().0, [3, 3]);
}

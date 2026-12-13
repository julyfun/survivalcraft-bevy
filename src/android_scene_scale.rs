use sc_client::{
    Player,
    UiCamera,
};
use sc_ui_menu::client_options::Options;
use bevy::{
    camera::{CameraUpdateSystems, RenderTarget},
    image::ImageSampler,
    picking::Pickable,
    prelude::*,
    render::render_resource::TextureFormat,
    window::PrimaryWindow,
};

#[derive(Resource)]
struct Override(Option<u32>);

struct Display {
    size: UVec2,
    image: Handle<Image>,
    native_target: RenderTarget,
    background: Entity,
}

pub(crate) fn install(app: &mut App, preset: Option<u32>) {
    if preset == Some(100) {
        #[cfg(feature = "android-profile")]
        bevy::log::info!("SCB benchmark scene scale: 100%");
        return;
    }
    app.insert_resource(Override(preset)).add_systems(
        PostUpdate,
        resize
            .before(sc_render::first_person::sync_overlay_camera)
            .before(CameraUpdateSystems),
    );
}

#[allow(clippy::too_many_arguments)]
fn resize(
    mut commands: Commands,
    preset: Res<Override>,
    options: Res<Options>,
    window: Single<&Window, With<PrimaryWindow>>,
    player: Option<Single<(Entity, &mut RenderTarget), With<Player>>>,
    mut ui_camera: Single<&mut Camera, With<UiCamera>>,
    mut images: ResMut<Assets<Image>>,
    mut display: Local<Option<Display>>,
) {
    let percent = preset.0.unwrap_or_else(|| options.scene_resolution());
    let Some(player) = player else {
        if let Some(old) = display.take() {
            commands.entity(old.background).despawn();
            images.remove(&old.image);
        }
        ui_camera.clear_color = ClearColorConfig::Default;
        return;
    };
    let (_, mut target) = player.into_inner();
    if percent == 100 {
        if let Some(old) = display.take() {
            *target = old.native_target;
            commands.entity(old.background).despawn();
            images.remove(&old.image);
        }
        ui_camera.clear_color = ClearColorConfig::None;
        return;
    }
    let native = window.resolution.physical_size();
    let size = native * percent / 100;
    if size.min_element() == 0 {
        return;
    }
    if let Some(view) = display.as_ref()
        && view.size == size
    {
        if !matches!(*target, RenderTarget::Image(_)) {
            *target = RenderTarget::Image(view.image.clone().into());
        }
        ui_camera.clear_color = ClearColorConfig::Default;
        return;
    }

    let mut image = Image::new_target_texture(size.x, size.y, TextureFormat::Rgba8UnormSrgb, None);
    image.sampler = ImageSampler::linear();
    let handle = images.add(image);
    let previous = std::mem::replace(&mut *target, RenderTarget::Image(handle.clone().into()));
    let background_image = ImageNode::new(handle.clone());
    if let Some(view) = display.as_mut() {
        let old = std::mem::replace(&mut view.image, handle);
        images.remove(&old);
        view.size = size;
        commands.entity(view.background).insert(background_image);
    } else {
        let background = commands
            .spawn((
                background_image,
                Node {
                    position_type: PositionType::Absolute,
                    width: Val::Percent(100.),
                    height: Val::Percent(100.),
                    ..default()
                },
                GlobalZIndex(-1000),
                Pickable::IGNORE,
            ))
            .id();
        *display = Some(Display {
            size,
            image: handle,
            native_target: previous,
            background,
        });
    }
    ui_camera.clear_color = ClearColorConfig::Default;
    #[cfg(feature = "android-profile")]
    bevy::log::info!(
        "SCB benchmark scene scale: {percent}% ({}x{} -> {}x{})",
        native.x,
        native.y,
        size.x,
        size.y,
    );
}

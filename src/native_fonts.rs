//! Original bitmap-backed Pericles faces for native Text, with per-glyph Unicode fallback.
use bevy::{prelude::*, text::FontSource};
#[derive(Resource)]
pub struct Fonts(pub Vec<(f32, Handle<Font>)>);
#[derive(Component)]
pub struct Managed;
pub fn setup(mut commands: Commands, assets: Res<AssetServer>) {
    commands.insert_resource(Fonts(
        [12, 18, 24, 32]
            .into_iter()
            .map(|size| {
                (
                    size as f32,
                    assets.load(format!("imported/Fonts/Pericles{size}.ttf")),
                )
            })
            .collect(),
    ));
}
impl Fonts {
    pub fn source(&self, size: f32) -> FontSource {
        self.0
            .iter()
            .min_by(|a, b| (a.0 - size).abs().total_cmp(&(b.0 - size).abs()))
            .unwrap()
            .1
            .clone()
            .into()
    }
}
pub fn asset<'a>(source: &'a FontSource, path: &str) -> Option<&'a Handle<Font>> {
    match source {
        FontSource::Handle(handle)
            if handle
                .path()
                .is_some_and(|p| p.path() == std::path::Path::new(path)) =>
        {
            Some(handle)
        }
        FontSource::List(list) => list.iter().find_map(|s| asset(s, path)),
        _ => None,
    }
}

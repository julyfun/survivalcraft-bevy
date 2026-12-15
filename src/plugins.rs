//! Compile-time composition for the authority and presentation apps.

pub(super) fn register() {
    #[cfg(feature = "wind")]
    sc_world::extensions::register(&[sc_wind::ENABLED]);
    #[cfg(feature = "wind")]
    sc_sim::simulation::register_authority_plugins(|app| {
        app.add_plugins(sc_wind::authority);
    });
}

#[cfg(feature = "client")]
pub(super) fn install_client(_app: &mut bevy::app::App) {
    #[cfg(feature = "wind")]
    _app.add_plugins(sc_wind::client);
}

#[cfg(feature = "client")]
pub(super) fn locale(
    requested: Option<&str>,
    preference: Option<&std::path::Path>,
) -> Result<sc_i18n::i18n::I18n, String> {
    sc_i18n::i18n::I18n::with_resources(
        requested,
        preference,
        &[
            #[cfg(feature = "wind")]
            sc_wind::LOCALES,
        ],
    )
}

//! Compile-time composition for the authority and presentation apps.

pub(super) fn register_authority() {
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

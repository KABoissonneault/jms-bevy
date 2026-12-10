#![allow(unused_imports)]

use bevy::prelude::*;

mod components;
mod movement;
mod plugins;
mod projection;
mod reflection;
mod resources;
mod styles;
mod third_party;

/// Use this module instead of importing the `components`, `plugins`, `resources`, and `utils`
/// modules directly.
mod prelude {
    pub use super::*;
    pub use {
        components::*, movement::*, plugins::*, projection::*, reflection::*, resources::*,
        styles::*,
    };
}

pub struct AppPlugin;

/// Dev-only: exports the registered types matching the exporter's filters as
/// Tiled custom property types. See `plugins::dev::tiled_types_export`.
#[cfg(feature = "dev")]
pub use plugins::dev::tiled_types_export::export_tiled_types;

impl Plugin for AppPlugin {
    fn build(&self, app: &mut App) {
        // Reflected types: the unconditionally reflected ones the Tiled→game
        // flow names by class, plus the dev-reflected components the world
        // inspector shows (see `components::register_reflected`).
        components::register_reflected(app);

        app.add_plugins((
            plugins::defaults::plugin,
            // After the default plugins: third-party crates register assets,
            // which needs the asset server they set up.
            third_party::plugin,
            plugins::camera::plugin,
            plugins::game::plugin,
            plugins::input::plugin,
            plugins::tiling::plugin,
            plugins::entity::plugin,
        ));

        // Enable dev tools for dev builds.
        #[cfg(feature = "dev")]
        app.add_plugins(plugins::dev::debug::plugin);
    }
}

use bevy::prelude::*;

use jms::AppPlugin;

mod cli;

fn main() {
    match cli::Command::from_env() {
        cli::Command::Run => {
            App::new().add_plugins(AppPlugin).run();
        }
        // Dev tooling: export Tiled custom property types and exit instead
        // of starting the game. See `plugins::dev::tiled_types_export`.
        #[cfg(feature = "dev")]
        cli::Command::ExportTiledTypes(path) => {
            if let Err(err) = jms::export_tiled_types(&path) {
                eprintln!("Failed to export Tiled types to {}: {err}", path.display());
                std::process::exit(1);
            }
        }
    }
}

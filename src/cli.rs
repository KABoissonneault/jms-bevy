//! Command line interface, parsed in one place so every build diagnoses the
//! arguments it was passed. Dev builds parse with `clap`, which fails on
//! unknown flags (suggesting close matches) and supports `--help`; release
//! builds have no flags, so they warn about anything flag-shaped instead of
//! silently ignoring it.
//!
//! `clap` itself is a dev-only dependency: release and web builds parse
//! nothing.

#[cfg(feature = "dev")]
use std::path::PathBuf;

/// What the game was asked to do on the command line.
#[derive(Debug, PartialEq, Eq)]
pub enum Command {
    /// Run the game.
    Run,
    /// Export Tiled custom property types to this path, then exit. Dev
    /// builds only; see `plugins::dev::tiled_types_export`.
    #[cfg(feature = "dev")]
    ExportTiledTypes(PathBuf),
}

impl Command {
    /// The command for the process arguments. Invalid arguments exit the
    /// process with a diagnostic.
    pub fn from_env() -> Self {
        #[cfg(feature = "dev")]
        {
            let cli = Cli::parse();
            match cli.export_tiled_properties {
                Some(path) => Self::ExportTiledTypes(path),
                None => Self::Run,
            }
        }

        #[cfg(not(feature = "dev"))]
        {
            let flag = std::env::args()
                .skip(1)
                .find(|arg| arg.starts_with('-') && arg != "-");
            if let Some(flag) = flag {
                eprintln!("warning: this build accepts no flags; ignoring '{flag}'");
            }
            Self::Run
        }
    }
}

/// The dev-build flags.
#[cfg(feature = "dev")]
#[derive(clap::Parser)]
struct Cli {
    /// Export Tiled custom property types for Tiled's Custom Types Editor,
    /// then exit. The value is the output file, relative to the working
    /// directory (or absolute).
    #[arg(
        long,
        value_name = "PATH",
        num_args = 0..=1,
        default_missing_value = "tiled_properties.json"
    )]
    export_tiled_properties: Option<PathBuf>,
}

#[cfg(feature = "dev")]
use clap::Parser as _;

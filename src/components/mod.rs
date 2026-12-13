//! Components used within this project. Consider importing components using
//! the `crate::prelude::*` method instead of directly referencing the
//! `components` module.

use crate::prelude::*;
use bevy::app::App;

pub(super) mod entity;
pub(super) mod game_pos;
pub(super) mod grid_pos;
pub(super) mod tile;

pub(super) use entity::*;
pub(super) use game_pos::*;
pub(super) use grid_pos::*;
pub(super) use tile::*;

/// Registers the reflected types with the type registry
pub(super) fn register_reflected(app: &mut App) {
    // Types whose reflection is needed in all builds.
    // Flows that depend on it:
    // - Map import (Object class)
    app.register_type::<PlayerSpawn>();

    #[cfg(feature = "inspector")]
    app.register_type::<DynamicPosEntity>()
        .register_type::<Character>()
        .register_type::<Player>()
        .register_type::<GamePos>()
        .register_type::<GridPos>()
        .register_type::<Tile>()
        .register_type::<TileState>()
        .register_type::<EdgeState>()
        .register_type::<TileEdges>();
}

//! Components used within this project. Consider importing components using
//! the `crate::prelude::*` method instead of directly referencing the
//! `components` module.

// Declared before the modules below, so the macros are in scope inside them.
// Both use `bevy::prelude` paths for `Reflect`/`Component`/`Default`, so the
// wrapping files only need the standard `bevy::prelude::*` import.

/// Defines a component reflected in every build. Required for the types the
/// Tiled→game flow names by class — a Tiled object whose class is the
/// component's type path spawns it on an entity — since that lookup must
/// resolve in release and web builds too. The type must derive `Default`,
/// and must be listed in the `register_reflected!` list in
/// `register_reflected`.
macro_rules! reflect_component {
    ($item:item) => {
        #[derive(Reflect)]
        #[reflect(Component, Default)]
        $item
    };
}

/// Defines a type that is reflected only in dev builds.
/// The type must derive `Default`. It only needs to be added to the
/// `register_dev_reflected!` list in `register_reflected` if something must
/// resolve it by name through the registry; field types are registered
/// recursively by the types that use them.
macro_rules! dev_reflect_default {
    ($item:item) => {
        #[cfg_attr(feature = "dev", derive(Reflect), reflect(Default))]
        $item
    };
}

/// Defines a component that is reflected only in dev builds, so the world
/// inspector can show and edit its fields without weighing down release and
/// web builds. The type must derive `Default`, and must be added to the
/// `register_dev_reflected!` list in `register_reflected`.
macro_rules! dev_reflect_component {
    ($item:item) => {
        #[cfg_attr(feature = "dev", derive(Reflect), reflect(Component, Default))]
        $item
    };
}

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

/// Registers the reflected components with the type registry: the
/// unconditional `register_reflected!` list holds the types the Tiled→game
/// flow names by class, which must resolve there in every build; the
/// `register_dev_reflected!` list holds the dev-reflected components the
/// world inspector shows. Add every type wrapped in `reflect_component!` or
/// `dev_reflect_component!` to the matching list.
pub(super) fn register_reflected(app: &mut App) {
    // Unconditional: the Tiled→game flow names these by class.
    register_reflected! { app,
        PlayerSpawn,
    }

    // Dev-only: the world inspector's types.
    register_dev_reflected! { app,
        Character,
        DynamicPosEntity,
        GamePos,
        GridPos,
        Player,
        Tile,
        TileState,
        EdgeState,
        TileEdges,
    }
}

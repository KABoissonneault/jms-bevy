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
/// and must be listed in [`register_reflected`]'s unconditional
/// registrations.
macro_rules! reflect_component {
    ($item:item) => {
        #[derive(Reflect)]
        #[reflect(Component, Default)]
        $item
    };
}

/// Defines a component that is reflected only in dev builds, so the world
/// inspector can show and edit its fields without weighing down release and
/// web builds. The type must derive `Default`, and must be added to
/// [`register_reflected`]'s dev registrations.
macro_rules! dev_reflect_component {
    ($item:item) => {
        #[cfg_attr(feature = "dev", derive(Reflect), reflect(Component, Default))]
        $item
    };
}

use bevy::app::App;

pub(super) mod entity;
pub(super) mod game_pos;
pub(super) mod grid_pos;
pub(super) mod tile;

pub(super) use entity::*;
pub(super) use game_pos::*;
pub(super) use grid_pos::*;
pub(super) use tile::*;

/// Registers the reflected components with the type registry. The
/// unconditional registrations are the types the Tiled→game flow names by
/// class, which must resolve there in every build; the dev registrations
/// let the world inspector show and edit the dev-reflected components. Add
/// every type wrapped in `reflect_component!` or `dev_reflect_component!`
/// here, in the matching section.
pub(super) fn register_reflected(app: &mut App) {
    // Unconditional: the Tiled→game flow names these by class.
    app.register_type::<PlayerSpawn>();

    // Dev-only: the world inspector's types.
    #[cfg(feature = "dev")]
    app.register_type::<Character>()
        .register_type::<DynamicPosEntity>()
        .register_type::<GamePos>()
        .register_type::<GridPos>()
        .register_type::<Player>()
        .register_type::<Tile>()
        .register_type::<TileIndex>()
        .register_type::<TileState>();
}

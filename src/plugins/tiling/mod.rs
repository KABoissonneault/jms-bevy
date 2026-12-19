//! The hex map, loaded from a Tiled map and spawned as the entity hierarchy of
//! `Tiling.md` §Entities, and the `HexStorage` observers that make the spawned
//! grid queryable. The player then stands on the map's `Player Spawn` point
//! (see `entity.rs`), and `QWEASD` steps it one hex per press through the
//! [`MoveEntity`] command. See `doc/vault/jms/Tech Design/Tiling.md` and
//! `Tiled Editor.md`, which decide everything below.
//!
//! Maps are authored in Tiled as "Hexagonal (Staggered)" maps whose odd
//! columns are offset by half a hex, matching [`GridPos::from_offset`], with
//! square tiles in each tileset image. Two conventions bridge Tiled to the
//! game's grid:
//!
//! - Tiled has no elevation, so each Tiled layer declares the z it adds to its
//!   parents' through its [`LayerType`] class, and backs it with a vertical
//!   offset (see [`parse::layer_z`]).
//! - Tiled's y axis points down; rows are flipped and the map is offset so
//!   its middle tile is the world origin (see [`parse::tile_grid_pos`]).
//!
//! The import runs in three steps, one module each:
//!
//! - [`classes`]: the two Tiled classes the plugin reads ([`LayerType`] on
//!   layers, [`TileType`] on tileset tiles), and how tiles drawn on the same
//!   hexagon combine.
//! - [`parse`]: the Tiled map read into what to spawn, with no entity in
//!   sight. A map breaking a rule of `Tiled Editor.md` fails here, which fails
//!   its load (see [`validate_map`]).
//! - [`spawn`]: that read turned into entities — one `Tile Layer` per z layer,
//!   holding a `Tile` per hexagon with its `Tile Sprite` children, and the
//!   map's objects.
//!
//! A point object whose Tiled class names one of the registered components
//! spawns with that component too — and, through Bevy's required components,
//! with everything the component needs.

mod classes;
mod parse;
mod spawn;

use bevy::prelude::*;

use crate::prelude::*;

use classes::{LayerType, TileType};
use spawn::{HexMap, load_map, spawn_map};

/// The Tiled map spawned as the hex map.
const TEST_MAP_PATH: &str = "tiled/Test.tmx";

/// Tiled class of a Tiled layer, as map data names it: [`LayerType`].
const LAYER_TYPE_PATH: &str = "jms::plugins::tiling::LayerType";
/// Tiled class of a tileset tile, as tileset data names it: [`TileType`].
const TILE_TYPE_PATH: &str = "jms::plugins::tiling::TileType";

pub(crate) fn plugin(app: &mut App) {
    app.insert_resource(HexStorage::default())
        .add_observer(on_insert_tile)
        .add_observer(on_remove_tile)
        .add_systems(Startup, load_map)
        .add_systems(Update, spawn_map);

    #[cfg(feature = "tiled_export")]
    app.register_type::<TileType>();
}

/// Checks that `map` is one the game can spawn: a map breaking a rule of
/// `Tiled Editor.md` fails here. The map loader calls this so that such a map
/// fails to load — through the asset server, leaving whatever is already
/// spawned in place — instead of half-spawning. The map is read again when
/// spawned; the walk is cheap next to loading.
pub(crate) fn validate_map(map: &tiled::Map) -> tiled::Result<()> {
    parse::parse_map(map).map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The class strings Tiled data names the plugin's types by must be the
    /// ones reflection reports, or the export and the import disagree.
    #[cfg(feature = "tiled_export")]
    #[test]
    fn tiled_classes_match_the_reflected_type_paths() {
        assert_eq!(LayerType::type_path(), LAYER_TYPE_PATH);
        assert_eq!(TileType::type_path(), TILE_TYPE_PATH);
    }
}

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
    use std::collections::HashSet;

    use bevy::camera::visibility::InheritedVisibility;
    use bevy::image::{CompressedImageFormats, ImageLoader};
    use bevy::reflect::TypePath;

    use super::*;
    use crate::third_party::tiled::TiledMap;

    /// The class strings Tiled data names the plugin's types by must be the
    /// ones reflection reports, or the export and the import disagree.
    #[cfg(feature = "tiled_export")]
    #[test]
    fn tiled_classes_match_the_reflected_type_paths() {
        assert_eq!(LayerType::type_path(), LAYER_TYPE_PATH);
        assert_eq!(TileType::type_path(), TILE_TYPE_PATH);
    }

    /// What `TEST_MAP_PATH` should spawn, once its asset is loaded.
    fn expected(world: &World) -> Option<parse::ParsedMap> {
        let source = &world.resource::<HexMap>().source;
        world
            .resource::<Assets<TiledMap>>()
            .get(source)
            // The loader let this map through: it reads.
            .map(|map| parse::parse_map(map.map()).expect("the map was loaded"))
    }

    /// How many game tiles `map` holds.
    fn tile_count(map: &parse::ParsedMap) -> usize {
        map.layers.iter().map(|layer| layer.tiles.len()).sum()
    }

    /// Translation of `entity` in world space: its own plus its ancestors',
    /// summed up the `Tile Sprite` → `Tile` → `Tile Layer` chain. (No
    /// transform plugin runs headless to compute it.)
    fn world_translation(entity: Entity, world: &World) -> Vec3 {
        let mut translation = Vec3::ZERO;
        let mut current = Some(entity);
        while let Some(entity) = current {
            translation += world
                .get::<Transform>(entity)
                .map_or(Vec3::ZERO, |t| t.translation);
            current = world.get::<ChildOf>(entity).map(ChildOf::parent);
        }
        translation
    }

    /// An app that loads and spawns the map, minus everything that needs a
    /// display or a renderer.
    fn app() -> App {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, AssetPlugin::default()));
        // What the renderer's texture plugin sets up, minus the renderer.
        app.init_asset::<Image>()
            .register_asset_loader(ImageLoader::new(CompressedImageFormats::default()));
        crate::third_party::tiled::plugin(&mut app);
        // Normally registered by the sprite plugin, which needs a renderer.
        app.init_asset::<TextureAtlasLayout>();
        plugin(&mut app);
        // Normally registered by the app plugin: the reflected components
        // that Tiled object classes can name.
        crate::components::register_reflected(&mut app);
        app
    }

    /// Whether `world` has spawned all of `TEST_MAP_PATH`.
    fn fully_spawned(world: &mut World) -> bool {
        expected(world).is_some_and(|expected| {
            world.resource::<HexStorage>().tile_count() == tile_count(&expected)
                && world.query::<&PlayerSpawn>().iter(world).count() == 1
        })
    }

    /// Runs `app` until `done` holds on its world, and hands it to `check`.
    fn run_until(app: &mut App, check: impl FnOnce(&mut World)) {
        // Frames are near-instant headless, so wait on the clock while the
        // asset server's threads do the actual loading.
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        while std::time::Instant::now() < deadline {
            app.update();
            if fully_spawned(app.world_mut()) {
                check(app.world_mut());
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        let world = app.world_mut();
        panic!(
            "{TEST_MAP_PATH} did not fully spawn: {} tiles on the grid, {} layers, {} player spawns",
            world.resource::<HexStorage>().tile_count(),
            world.resource::<HexStorage>().layer_count(),
            world.query::<&PlayerSpawn>().iter(world).count(),
        );
    }

    #[test]
    fn spawns_every_tiled_tile_and_point_onto_the_grid() {
        run_until(&mut app(), |world| {
            let expected = expected(world).unwrap();
            // Queries first: they need the world mutably, unlike the storage.
            let mut sprites = world.query::<&Sprite>();
            let mut tiles = world.query::<&Tile>();
            let mut layers = world.query_filtered::<
                (Entity, &Transform, &Children),
                (With<spawn::MapSpawned>, Without<Tile>, Without<GamePos>),
            >();
            let mut spawns =
                world.query_filtered::<(&Name, &GamePos, &ChildOf), With<PlayerSpawn>>();
            let storage = world.resource::<HexStorage>();

            // The map's groups all import: one game layer per z, from -1
            // (below ground) to 3.
            let zs: Vec<i32> = expected.layers.iter().map(|layer| layer.z).collect();
            assert_eq!(zs, [-1, 0, 1, 2, 3]);
            assert_eq!(storage.layer_count(), zs.len());

            // Every game tile is on the grid, once, with the state and the
            // edges the parse read for it, and one sprite per Tiled tile
            // drawn on it.
            let mut sprite_total = 0;
            for tile in expected.layers.iter().flat_map(|layer| &layer.tiles) {
                let at = tile.grid_pos;
                let entity = storage
                    .tile_at(at)
                    .unwrap_or_else(|| panic!("no tile at {at:?}"));
                // The sprites inherit visibility through their tile: the tile
                // and its layer carry the visibility components (Bevy's B0004).
                assert!(world.get::<InheritedVisibility>(entity).is_some(), "{at:?}");
                assert_eq!(
                    *world.get::<TileState>(entity).unwrap(),
                    tile.state,
                    "{at:?}"
                );
                assert_eq!(
                    *world.get::<TileEdges>(entity).unwrap(),
                    tile.edges,
                    "{at:?}"
                );
                let children = world
                    .get::<Children>(entity)
                    .unwrap_or_else(|| panic!("the tile at {at:?} has no sprite"));
                assert_eq!(children.len(), tile.sprites.len(), "sprites at {at:?}");
                for sprite in children.iter() {
                    assert!(
                        world
                            .get::<Sprite>(sprite)
                            .is_some_and(|sprite| sprite.texture_atlas.is_some()),
                        "the child of a tile is one of its sprites"
                    );
                }
                sprite_total += children.len();
            }
            assert_eq!(sprites.iter(world).count(), sprite_total);
            assert_eq!(tiles.iter(world).count(), tile_count(&expected));

            // Each z has its Tile Layer entity, risen by its z and holding
            // that z's tiles and objects: everything else the map spawns is
            // one or the other.
            assert_eq!(layers.iter(world).count(), zs.len());
            for (entity, transform, children) in layers.iter(world) {
                assert!(world.get::<InheritedVisibility>(entity).is_some());
                let child_zs: HashSet<i32> = children
                    .iter()
                    .filter_map(|child| world.get::<GridPos>(child))
                    .map(|pos| pos.layer)
                    .collect();
                assert_eq!(child_zs.len(), 1, "a Tile Layer's tiles all sit on one z");
                let z = *child_zs.iter().next().unwrap();
                assert_eq!(
                    transform.translation,
                    Vec3::new(
                        0.0,
                        HEX_Z_HEIGHT_OFFSET_PX * z as f32,
                        HEX_Z_LAYER_DEPTH * z as f32
                    ),
                    "the Tile Layer of z {z}"
                );
                let layer = expected
                    .layers
                    .iter()
                    .find(|layer| layer.z == z)
                    .unwrap_or_else(|| panic!("no parsed layer at z {z}"));
                assert_eq!(
                    children.len(),
                    layer.tiles.len() + layer.objects.len(),
                    "children of the Tile Layer of z {z}"
                );
            }

            // A hexagon two Tiled layers draw on: one tile, two sprites. The
            // three transforms add up to where its pixels land — `pixel_delta`
            // for the position, plus the sprite's offset within the tile, in
            // the order the sprites were stacked.
            let stacked = parse::tile_grid_pos(11, 3, 1, 30, 20);
            let tile = storage
                .tile_at(stacked)
                .unwrap_or_else(|| panic!("no tile at {stacked:?}"));
            let game_pos = GamePos::from(stacked);
            let px = pixel_delta(game_pos);
            let depth = get_coord_depth(game_pos);
            // The wall tileset: 32x32 cells, with a tileoffset of (0, 12).
            let sprite_y_offset = -((32.0 - HEX_HEIGHT_PX) / 2.0) - 12.0;
            let children = world.get::<Children>(tile).unwrap();
            assert_eq!(children.len(), 2, "sprites stacked at {stacked:?}");
            for (index, sprite) in children.iter().enumerate() {
                let landed = world_translation(sprite, world);
                let expected = Vec3::new(
                    px.x,
                    px.y + sprite_y_offset,
                    depth + spawn::SPRITE_ORDER_STEP * index as f32,
                );
                // Summed in another order than `pixel_delta` computes in, the
                // floats may differ by an ulp: nothing a pixel could show.
                assert!(
                    (landed - expected).abs().max_element() < 1e-4,
                    "sprite {index} of the tile at {stacked:?}: {landed}, expected {expected}"
                );
            }

            // The player spawn, named as in Tiled, under the Tile Layer of
            // its z, with the component its class names.
            let mut spawns = spawns.iter(world);
            let (name, game_pos, child_of) = spawns.next().expect("a player spawn");
            assert!(spawns.next().is_none(), "one player spawn on the map");
            assert_eq!(name.as_str(), "Player Spawn");
            assert_eq!(*game_pos, GamePos::new(9, 10, 1));
            assert_eq!(
                world_translation(child_of.parent(), world).y,
                HEX_Z_HEIGHT_OFFSET_PX
            );
        });
    }
}

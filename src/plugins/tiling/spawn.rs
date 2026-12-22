//! The parsed map turned into entities — the hierarchy of `Tiling.md`
//! §Entities, one branch per z layer:
//!
//! ```text
//! Tile Layer                       one per z, carrying the whole rise of z
//! ├─ Tile                          one per hexagon; merges every Tiled tile on it
//! │  └─ Tile Sprite                one per Tiled tile drawn on the hexagon
//! └─ Map Object                    one per point object, spawned with its class
//! ```
//!
//! Each level's `Transform` is local to its parent, and the three add up to
//! where a tile's pixels land: `pixel_delta` and `get_coord_depth` of its
//! [`GamePos`], plus its sprite's offsets. The layer carries the z terms and
//! the tile the xy ones, so neither repeats the other and a sprite only offsets
//! itself within its tile.

use bevy::{asset::AssetEvent, prelude::*};

use crate::plugins::camera::BackgroundCamera;
use crate::prelude::*;
use crate::third_party::tiled::TiledMap;

use super::{
    TEST_MAP_PATH,
    classes::TileCategory,
    parse::{self, ParsedLayer},
};

/// Render-depth step between the categories of the sprites stacked on one
/// tile (`Tiled Editor.md` §Category): the north wall draws two steps behind
/// a decoration's one, both behind the entities at no offset, which draw
/// behind a south wall's one step forward. Obstacles sit at no offset — they
/// overlap nothing on their hexagon. Each step stays well under one grid
/// row's worth of depth (four game y), so no offset lets a sprite catch up
/// with the row above it.
pub(super) const SPRITE_ORDER_STEP: f32 = 0.001;

/// Render-depth step between the sprites of one category stacked on a tile,
/// keeping the order their layers were met in without crossing into the
/// neighboring category's band ([`SPRITE_ORDER_STEP`]). A thousand sprites of
/// one category on one hexagon would cross it; nothing caps how many stack.
const SPRITE_TIEBREAK_STEP: f32 = 0.000001;

/// The map being shown: its asset, and what rendering its tiles needs.
#[derive(Resource)]
pub(crate) struct HexMap {
    /// Keeps the map asset loaded, and identifies it in asset events.
    pub(crate) source: Handle<TiledMap>,
    /// Atlas of each tileset of the map, in the same order.
    tilesets: Vec<TilesetAtlas>,
}

/// One tileset of the loaded map, its image sliced into tile cells, and where
/// a tile's sprite sits on its hexagon.
struct TilesetAtlas {
    layout: Handle<TextureAtlasLayout>,
    /// Horizontal offset from a tile's position (its hexagon center) to the
    /// center of its sprite, in pixels: the tileset's `tileoffset`.
    sprite_x_offset: f32,
    /// Vertical offset of the sprite's center, in pixels. The sprite is one
    /// square tile cell: the hexagon occupies the top `HEX_HEIGHT` pixels and
    /// the foundation the rest, so the cell center sits half the foundation
    /// below the hexagon center — then the tileset's `tileoffset` moves it. Its
    /// +y is down in Tiled, so it is subtracted: world +y is up.
    sprite_y_offset: f32,
}

/// Marks everything spawned from the map asset, so a reload can replace it
/// all without touching entities the game spawned itself (the player). The
/// sprites die with their tile.
#[derive(Component, Default)]
pub(crate) struct MapSpawned;

/// Loads the map asset. Spawning waits for it, in [`spawn_map`].
pub(super) fn load_map(mut commands: Commands, assets: Res<AssetServer>) {
    commands.insert_resource(HexMap {
        source: assets.load(TEST_MAP_PATH),
        tilesets: Vec::new(),
    });
}

/// Spawns the map once its asset reports loaded, and again whenever the map
/// (or a tileset it reads) changes on disk, replacing the previous one.
/// Scheduled on `Update` because the asset arrives a few frames after
/// `Startup`; the asset-event reader keeps every frame without a relevant
/// event a no-op.
pub(super) fn spawn_map(
    mut commands: Commands,
    maps: Res<Assets<TiledMap>>,
    mut asset_events: MessageReader<AssetEvent<TiledMap>>,
    mut hex_map: ResMut<HexMap>,
    mut layouts: ResMut<Assets<TextureAtlasLayout>>,
    mut background_cameras: Query<&mut Camera, With<BackgroundCamera>>,
) {
    let source = hex_map.source.clone();
    let Some(tiled_map) = asset_events.read().find_map(|event| match event {
        // `LoadedWithDependencies`: the tileset images are decoded too.
        AssetEvent::LoadedWithDependencies { id } | AssetEvent::Modified { id }
            if *id == source.id() =>
        {
            maps.get(&source)
        }
        _ => None,
    }) else {
        return;
    };

    // The loader already read the map through the same rules
    // (`validate_map`), so this cannot fail on a loaded asset. Were it to,
    // the map already spawned stays: better a stale map than none.
    let Ok(map) = parse::parse_map(tiled_map.map()) else {
        error!("{TEST_MAP_PATH} no longer reads as a game map; keeping the map already spawned");
        return;
    };

    // Children go with their parents when these are despawned.
    commands.despawn_all::<With<MapSpawned>>();
    for tileset in &hex_map.tilesets {
        layouts.remove(tileset.layout.id());
    }

    hex_map.tilesets = tiled_map
        .map()
        .tilesets()
        .iter()
        .map(|tileset| TilesetAtlas {
            layout: layouts.add(TextureAtlasLayout::from_grid(
                UVec2::new(tileset.tile_width, tileset.tile_height),
                tileset.columns.max(1),
                tileset.tilecount.div_ceil(tileset.columns.max(1)).max(1),
                Some(UVec2::splat(tileset.spacing)),
                Some(UVec2::splat(tileset.margin)),
            )),
            sprite_x_offset: tileset.offset_x as f32,
            sprite_y_offset: -((tileset.tile_height as f32 - HEX_HEIGHT_PX as f32) / 2.0)
                - tileset.offset_y as f32,
        })
        .collect();

    // A map without a background color leaves the camera's as it is.
    if let Some(color) = map.background_color {
        // No background camera: nothing to clear.
        if let Ok(mut camera) = background_cameras.single_mut() {
            camera.clear_color = ClearColorConfig::Custom(color);
        }
    }

    for layer in map.layers {
        commands
            .spawn((
                Name::new(format!("Tile Layer {}", layer.z)),
                MapSpawned,
                layer_transform(layer.z),
                // The tiles below inherit visibility up this chain, and a whole
                // layer shows and hides through it (Bevy's B0004).
                Visibility::default(),
            ))
            .with_children(|layer_commands| {
                spawn_tiles(layer_commands, &layer, tiled_map, &hex_map.tilesets);
                spawn_objects(layer_commands, &layer);
            });
    }
}

/// `Transform` of the entity of z layer `z`: the whole rise of `z`, on screen
/// and in render depth, since its children only place themselves within the
/// layer.
fn layer_transform(z: i32) -> Transform {
    let rise = GamePos::new(0, 0, z);
    let px = pixel_delta(rise);
    Transform::from_xyz(px.x, px.y, get_coord_depth(rise))
}

/// `Transform` of a tile within its layer: `pixel_delta` and
/// `get_coord_depth` of its position, less the z terms the layer entity
/// already carries.
fn tile_transform(game_pos: GamePos) -> Transform {
    let within_layer = pixel_delta(game_pos.at_layer(0));
    Transform::from_xyz(
        within_layer.x,
        within_layer.y,
        get_coord_depth(game_pos.at_layer(0)),
    )
}

/// Render-depth offset of a sprite of `category`, relative to its tile: the
/// category's place in `Tiled Editor.md`'s rendering order — north wall <
/// decoration < the entities at 0 < south wall.
fn sprite_category_offset(category: TileCategory) -> f32 {
    match category {
        TileCategory::NorthWall => -2.0 * SPRITE_ORDER_STEP,
        TileCategory::Decoration => -SPRITE_ORDER_STEP,
        TileCategory::Obstacle => 0.0,
        TileCategory::SouthWall => SPRITE_ORDER_STEP,
    }
}

/// Spawns a `Tile` entity per game tile of `layer`, each holding one `Tile
/// Sprite` child per Tiled tile drawn on its hexagon, bottom first — the
/// parse ordered them by category (`Tiled Editor.md` §Category).
fn spawn_tiles(
    commands: &mut ChildSpawnerCommands,
    layer: &ParsedLayer,
    tiled_map: &TiledMap,
    tilesets: &[TilesetAtlas],
) {
    for tile in &layer.tiles {
        commands
            .spawn((
                Name::new("Tile"),
                tile.grid_pos,
                Tile,
                tile.state,
                tile.edges,
                MapSpawned,
                tile_transform(GamePos::from(tile.grid_pos)),
                // Its sprites inherit visibility through it (Bevy's B0004).
                Visibility::default(),
            ))
            .with_children(|tile_commands| {
                // The sprites arrive in category order, so the sprites of a
                // category are contiguous: the ties count from 0 per category.
                let mut ties = 0_u32;
                let mut last_category = None;
                for sprite in &tile.sprites {
                    match last_category {
                        Some(same) if same == sprite.category => ties += 1,
                        _ => {
                            ties = 0;
                            last_category = Some(sprite.category);
                        }
                    }
                    let atlas = &tilesets[sprite.tileset];
                    tile_commands.spawn((
                        Sprite {
                            image: tiled_map.tileset_image(sprite.tileset).clone(),
                            texture_atlas: Some(TextureAtlas {
                                layout: atlas.layout.clone(),
                                index: sprite.tile as usize,
                            }),
                            flip_x: sprite.flip_h,
                            flip_y: sprite.flip_v,
                            ..default()
                        },
                        Transform::from_xyz(
                            atlas.sprite_x_offset,
                            atlas.sprite_y_offset,
                            sprite_category_offset(sprite.category)
                                + SPRITE_TIEBREAK_STEP * ties as f32,
                        ),
                    ));
                }
            });
    }
}

/// Spawns a `Map Object` entity per point object of `layer`, named as in
/// Tiled.
fn spawn_objects(commands: &mut ChildSpawnerCommands, layer: &ParsedLayer) {
    for object in &layer.objects {
        let entity = commands
            .spawn((Name::new(object.name.clone()), object.game_pos, MapSpawned))
            .id();
        // A point whose class names one of our registered components spawns
        // with that component — and, through Bevy's required components, with
        // everything the component needs.
        if let Some(class) = &object.class {
            commands.commands_mut().queue(InsertClassComponent {
                entity,
                class: class.clone(),
            });
        }
    }
}

/// Inserts the component named by a Tiled object's class on the object's
/// entity, via reflection: the class is a registered component's type path,
/// and its [`ReflectDefault`] value is inserted like any component, which
/// also inserts the components it requires. Classes that name nothing
/// registered leave the object a plain point.
struct InsertClassComponent {
    entity: Entity,
    class: String,
}

impl Command for InsertClassComponent {
    type Out = ();

    fn apply(self, world: &mut World) {
        // A clone: the registry handle outlives the world borrow below.
        let registry = world.resource::<AppTypeRegistry>().clone();
        let registry = registry.read();
        let Some(registration) = registry.get_with_type_path(&self.class) else {
            warn!(
                "Skipping Tiled object class {:?}: not a registered component; the object stays a plain point",
                self.class
            );
            return;
        };
        let Some(component) = registration.data::<ReflectComponent>() else {
            warn!(
                "Skipping Tiled object class {:?}: the registered type is not a component",
                self.class
            );
            return;
        };
        let Some(default) = registration.data::<ReflectDefault>() else {
            warn!(
                "Skipping Tiled object class {:?}: the component has no Default to spawn with",
                self.class
            );
            return;
        };

        let Ok(mut entity) = world.get_entity_mut(self.entity) else {
            return; // The point went away before the command ran.
        };
        let default = default.default();
        component.insert(&mut entity, default.as_partial_reflect(), &registry);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The layer and the tile transforms split one flat transform between
    /// them: for any game position, the translations a sprite inherits add up
    /// to exactly where it landed before the map had a hierarchy —
    /// `pixel_delta` for the position, `get_coord_depth` for the render depth,
    /// plus the sprite's own offset.
    #[test]
    fn layer_and_tile_transforms_add_up_to_the_world_position() {
        for (x, y, z) in [
            (0, 0, 0),
            (9, 10, 1),
            (-42, -36, 0),
            (-9, 26, 1),
            (3, -100, -4),
        ] {
            let game_pos = GamePos::new(x, y, z);
            let px = pixel_delta(game_pos);
            let sprite_offset = Vec3::new(3.0, -18.0, SPRITE_ORDER_STEP);

            let landed = layer_transform(z).translation
                + tile_transform(game_pos).translation
                + sprite_offset;

            assert_eq!(
                landed,
                Vec3::new(
                    px.x + 3.0,
                    px.y - 18.0,
                    get_coord_depth(game_pos) + SPRITE_ORDER_STEP
                ),
                "a sprite on {game_pos:?}"
            );
        }
    }
}

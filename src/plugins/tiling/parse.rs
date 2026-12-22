//! A parsed Tiled map read as the game's hex map, before any entity exists:
//! the intermediate between `tiled`'s data structures and the entities
//! `spawn.rs` builds. Tiled has no elevation and its y axis points down; both
//! are bridged here (`Tiled Editor.md`).
//!
//! Tiled's layer tree is walked here, since `tiled` only hands out a map's
//! top-level layers and leaves the layers of its groups, and what those pass
//! down to their children, to the user of the library.
//!
//! A rule the map breaks fails the conversion, which is what fails the map's
//! load: "specified fields may have requirements that must fail map load".
//! What is merely unread — an unknown property — is warned about and skipped.

use std::collections::{BTreeMap, HashMap};

use bevy::prelude::*;

use crate::prelude::*;

use super::classes::{self, TileCategory, TileType};

/// A Tiled map as the game spawns it.
pub(crate) struct ParsedMap {
    /// Every z layer holding at least one tile or object, in ascending z.
    pub layers: Vec<ParsedLayer>,
    /// The color Tiled paints behind the map, for the background camera to
    /// clear with.
    pub background_color: Option<Color>,
}

/// Everything the map places on one z layer.
pub(crate) struct ParsedLayer {
    pub z: i32,
    /// One per hexagon holding a tile, in the order of the first Tiled tile
    /// met on each; the empty tiles minted for blocked edges
    /// ([`mint_empty_tiles`]) come last.
    pub tiles: Vec<ParsedTile>,
    /// The map's point objects, in Tiled's order.
    pub objects: Vec<ParsedObject>,
}

/// One game tile: every Tiled tile drawn on one hexagon of one z layer,
/// combined.
pub(crate) struct ParsedTile {
    pub grid_pos: GridPos,
    /// The strictest state of the contributing Tiled tiles.
    pub state: TileState,
    /// The tile's three northern edges, each blocked when either tile sharing
    /// it blocks it.
    pub edges: TileEdges,
    /// What to draw, bottom first: one Tiled tile each, ordered by the
    /// render category of its tileset tile (`Tiled Editor.md` §Category),
    /// ties keeping the order their layers were met.
    pub sprites: Vec<ParsedSprite>,
}

/// One Tiled tile drawn on a game tile.
pub(crate) struct ParsedSprite {
    /// The tile's tileset: its index among the map's tilesets.
    pub tileset: usize,
    /// The tile's graphic, as an index in its tileset.
    pub tile: u32,
    pub flip_h: bool,
    pub flip_v: bool,
    /// How the tile draws among the sprites sharing its hexagon, from its
    /// tileset tile's [`TileType`] (`Tiled Editor.md` §Category).
    pub category: TileCategory,
}

/// A point object of the map, placed on the game grid.
pub(crate) struct ParsedObject {
    pub name: String,
    pub game_pos: GamePos,
    /// The object's Tiled class, when it has one: the type path of one of our
    /// components, which the object spawns with.
    pub class: Option<String>,
}

/// Reads `map` as the game's hex map: what to spawn on every z layer. Fails
/// when the map breaks a rule of `Tiled Editor.md`.
pub(crate) fn parse_map(map: &tiled::Map) -> tiled::Result<ParsedMap> {
    for tileset in map.tilesets() {
        // Tiles stretched to their grid cell would be scaled by the map's
        // layout, which the atlas slicing of `spawn.rs` cannot follow.
        if tileset.tile_render_size != tiled::TileRenderSize::Tile {
            return Err(classes::malformed(format!(
                "tileset {}: tilerendersize must be \"tile\"",
                tileset.name
            )));
        }
    }

    // Every tileset tile is read before the layers (`Tiled Editor.md` §Tile
    // Layer): a tile breaking a rule of its class fails the map whether a
    // layer uses it yet or not, and each tile's render category — which
    // orders the sprites stacked on a hexagon — must exist (§Category).
    let mut tile_types = HashMap::new();
    for (index, tileset) in map.tilesets().iter().enumerate() {
        // In tile id order, so the same map fails the same way whatever
        // order `tiled` hands its tiles out in.
        let mut tiles: Vec<_> = tileset.tiles().collect();
        tiles.sort_by_key(|&(id, _)| id);
        for (id, tile) in tiles {
            let tile_type = TileType::parse(&tile.user_type, &tile.properties, id)?;
            let category = tile_type.category().ok_or_else(|| {
                classes::malformed(format!(
                    "tileset {}: tileset tile {id} fits no tile category: a free tile must not block edges on both its north and south sides",
                    tileset.name
                ))
            })?;
            tile_types.insert((index, id), (tile_type, category));
        }
    }

    let mut layers = MapLayers::new(map, tile_types);
    walk(map.layers(), 0, &mut layers)?;
    Ok(ParsedMap {
        layers: layers.finish(),
        background_color: map.background_color.map(background_color),
    })
}

/// Walks `layers` — in display order, bottom first — each adding to the z
/// `parent_z` it inherits from the groups above it, and gathers what they
/// hold. The layers carry their map.
fn walk<'a>(
    layers: impl Iterator<Item = tiled::Layer<'a>>,
    parent_z: i32,
    into: &mut MapLayers<'_>,
) -> tiled::Result<()> {
    for layer in layers {
        // `visible` is an editor-only setting (`Tiled Editor.md`): a layer
        // hidden in Tiled is still part of the map.
        match layer.layer_type() {
            // An editor-only backdrop: not part of the map, whatever its
            // class, its offsets or its properties.
            tiled::LayerType::Image(_) => {}
            tiled::LayerType::Group(group) => {
                walk(group.layers(), parent_z + local_z(&layer)?, into)?;
            }
            tiled::LayerType::Tiles(tiles) => {
                into.add_tiles(tiles, parent_z + local_z(&layer)?)?;
            }
            tiled::LayerType::Objects(objects) => {
                into.add_objects(objects, parent_z + local_z(&layer)?)?;
            }
        }
    }
    Ok(())
}

/// The z the Tiled layer `layer` adds to its parent's, from its
/// [`classes::LayerType`] — which its vertical offset must back, Tiled having
/// no elevation and showing the layer at the height the game puts it on.
fn local_z(layer: &tiled::Layer) -> tiled::Result<i32> {
    let name = layer.name.as_str();
    let z = classes::LayerType::parse(&layer.user_type, &layer.properties, name)?.z;
    // "must be 0" (`Tiled Editor.md`, every layer kind): a horizontal offset
    // would slide the layer off the hex lattice.
    if layer.offset_x != 0.0 {
        return Err(classes::malformed(format!(
            "Tiled layer {name:?}: offsetx {} is not 0",
            layer.offset_x
        )));
    }
    if layer_z(layer.offset_y) != Some(z) {
        return Err(classes::malformed(format!(
            "Tiled layer {name:?}: offsety {} px does not match its z {z}, which Tiled shows at {} px",
            layer.offset_y,
            -(HEX_Z_HEIGHT_OFFSET_PX as i32) * z
        )));
    }
    Ok(z)
}

/// z layer of a Tiled layer with vertical offset `offset_y`: whole layer
/// steps only, with negative (up on screen, since Tiled's y points down)
/// rising in z. `None` when the offset falls between two layers.
pub(super) fn layer_z(offset_y: f32) -> Option<i32> {
    let steps = -offset_y / HEX_Z_HEIGHT_OFFSET_PX as f32;
    let steps = steps.round() as i32;
    (-offset_y == HEX_Z_HEIGHT_OFFSET_PX as f32 * steps as f32).then_some(steps)
}

/// What the walk gathers, per z layer.
struct MapLayers<'a> {
    map: &'a tiled::Map,
    /// The type and render category of every tileset tile of the map, read
    /// before the walk ([`parse_map`]). Keyed by tileset index and tile id.
    tile_types: HashMap<(usize, u32), (TileType, TileCategory)>,
    /// Keyed by z, so the layers come out in z order whatever the map's.
    layers: BTreeMap<i32, LayerTiles>,
}

/// A game tile while the walk still stacks it: the Tiled tiles landing on its
/// hexagon merge into `tile_type` as they are met.
struct TileStack {
    grid_pos: GridPos,
    tile_type: TileType,
    sprites: Vec<ParsedSprite>,
}

/// Everything the walk gathered on one z layer.
#[derive(Default)]
struct LayerTiles {
    /// One per hexagon, in the order of the first Tiled tile met on each.
    stacks: Vec<TileStack>,
    /// Where in `stacks` the tile of each grid position is.
    stack_at: HashMap<GridPos, usize>,
    objects: Vec<ParsedObject>,
}

impl<'a> MapLayers<'a> {
    fn new(
        map: &'a tiled::Map,
        tile_types: HashMap<(usize, u32), (TileType, TileCategory)>,
    ) -> Self {
        Self {
            map,
            tile_types,
            layers: BTreeMap::new(),
        }
    }

    /// Stacks the Tiled tiles of `tiles` on the z layer `z`.
    fn add_tiles(&mut self, tiles: tiled::TileLayer, z: i32) -> tiled::Result<()> {
        // Infinite maps are rejected when loading; the layers that get here
        // are finite.
        let tiled::TileLayer::Finite(tiles) = tiles else {
            return Err(classes::malformed("infinite tile layers are not supported"));
        };
        let layer = self.layers.entry(z).or_default();
        for y in 0..tiles.height() {
            for x in 0..tiles.width() {
                let Some(layer_tile) = tiles.get_tile(x as i32, y as i32) else {
                    continue;
                };
                // Tiled's 60° hex rotation flag. Its 120° one is not exposed by
                // rs-tiled 0.16: it stays in the gid, so such a tile reads as
                // another tile, or as none, and cannot be rejected here.
                if layer_tile.flip_d {
                    return Err(classes::malformed(format!(
                        "Tiled tile at ({x}, {y}) of z layer {z}: rotated tiles are not supported"
                    )));
                }
                // The tileset tile was read before the layers, so its type
                // and render category are already in hand. A tile the file
                // says nothing about has neither class nor properties: the
                // default type, solid and obstacle.
                let &(tile_type, category) = self
                    .tile_types
                    .get(&(layer_tile.tileset_index(), layer_tile.id()))
                    .unwrap_or(&(TileType::default(), TileCategory::Obstacle));
                let sprite = ParsedSprite {
                    tileset: layer_tile.tileset_index(),
                    tile: layer_tile.id(),
                    flip_h: layer_tile.flip_h,
                    flip_v: layer_tile.flip_v,
                    category,
                };
                let grid_pos =
                    tile_grid_pos(x as i32, y as i32, z, self.map.width, self.map.height);
                // Tiled tiles from several layers on one hexagon make one game
                // tile; `finish_tiles` orders their sprites by category.
                match layer.stack_at.get(&grid_pos) {
                    Some(&index) => {
                        let stack = &mut layer.stacks[index];
                        stack.tile_type = stack.tile_type.merged_with(tile_type);
                        stack.sprites.push(sprite);
                    }
                    None => {
                        layer.stack_at.insert(grid_pos, layer.stacks.len());
                        layer.stacks.push(TileStack {
                            grid_pos,
                            tile_type,
                            sprites: vec![sprite],
                        });
                    }
                }
            }
        }
        Ok(())
    }

    /// Places the point objects of `objects` on the z layer `z`.
    fn add_objects(&mut self, objects: tiled::ObjectLayer, z: i32) -> tiled::Result<()> {
        let layer = self.layers.entry(z).or_default();
        for object in objects.objects() {
            let name = object.name.as_str();
            // `width` and `height` must be 0 (`Tiled Editor.md` §Object).
            // rs-tiled only keeps them on its sized shapes, which are all
            // rejected here: a point object has none left to check.
            let sized = match &object.shape {
                tiled::ObjectShape::Point(..) => None,
                shape => Some(shape),
            };
            if let Some(shape) = sized {
                return Err(classes::malformed(format!(
                    "Tiled object {name:?}: only point objects are supported, not {shape:?}"
                )));
            }
            // The owning group's offset is the rise of its z, not a move on
            // the grid: it does not enter this.
            let Some(game_pos) =
                point_game_pos(object.x, object.y, z, self.map.width, self.map.height)
            else {
                return Err(classes::malformed(format!(
                    "Tiled object {name:?}: ({}, {}) px is not on the game's lattice of points {DX_PX} px apart in x and {DY_PX} px in y from the origin tile's center",
                    object.x, object.y
                )));
            };
            // A Tiled object's class is its `type` attribute; `user_type` is
            // empty when the object has none.
            let class = (!object.user_type.is_empty()).then(|| object.user_type.clone());
            layer.objects.push(ParsedObject {
                name: object.name.clone(),
                game_pos,
                class,
            });
        }
        Ok(())
    }

    /// The gathered layers as they are spawned, each tile's edges resolved
    /// against its neighbors.
    fn finish(self) -> Vec<ParsedLayer> {
        self.layers
            .into_iter()
            .map(|(z, mut layer)| {
                mint_empty_tiles(&mut layer);
                ParsedLayer {
                    tiles: finish_tiles(layer.stacks),
                    objects: layer.objects,
                    z,
                }
            })
            .collect()
    }
}

/// The stacked tiles of a layer with their edges resolved against one
/// another, in `stacks` order.
fn finish_tiles(stacks: Vec<TileStack>) -> Vec<ParsedTile> {
    let types: HashMap<GridPos, TileType> = stacks
        .iter()
        .map(|stack| (stack.grid_pos, stack.tile_type))
        .collect();
    stacks
        .into_iter()
        .map(|mut stack| {
            // Bottom first is the category order (Tiled Editor.md §Category);
            // a stable sort keeps the layers' order within a category.
            stack.sprites.sort_by_key(|sprite| sprite.category);
            ParsedTile {
                grid_pos: stack.grid_pos,
                state: stack.tile_type.state,
                edges: tile_edges(stack.grid_pos, &types),
                sprites: stack.sprites,
            }
        })
        .collect()
}

/// The traversal flags the tile at `grid_pos` stores, given the merged type of
/// every tile of its z layer in `types`.
///
/// A tile only stores its three northern edges; its southern ones are the
/// northern copies of its southern neighbors ([`TileEdges::owner`]). So each
/// stored edge combines the tile's own flag with the neighbor's flag for the
/// same edge: the neighbor to the north in that direction, on its opposite
/// side. A neighbor with no tile contributes nothing: a grid position with no
/// tile is free on all accounts.
fn tile_edges(grid_pos: GridPos, types: &HashMap<GridPos, TileType>) -> TileEdges {
    let own = types[&grid_pos].with_solid_edges();
    // The neighbor in `direction`'s flag for the edge it shares with the tile.
    let shared = |direction: Direction| {
        types
            .get(&grid_pos.neighbor(direction))
            .map_or(EdgeState::Free, |&other| {
                other.with_solid_edges().edge(direction.opposite())
            })
    };
    TileEdges {
        north_west: classes::blocked_wins(
            own.edge(Direction::NorthWest),
            shared(Direction::NorthWest),
        ),
        north: classes::blocked_wins(own.edge(Direction::North), shared(Direction::North)),
        north_east: classes::blocked_wins(
            own.edge(Direction::NorthEast),
            shared(Direction::NorthEast),
        ),
    }
}

/// Gives every blocked edge with no tile to store it an owner (`Tile Edges.md`):
/// appends an empty tile to `layer` on each hexagon that owns one and holds no
/// stack of its own.
///
/// A tile's southern edges are stored by its southern neighbors
/// ([`TileEdges::owner`]), so an authored blocked southern edge facing a gap
/// would be stored nowhere — and movement, which reads the owner's copy, would
/// step through it. The owner then gets a stack: free, every edge free but the
/// mirrored one, and nothing to draw. Where the owner already holds a stack,
/// nothing is minted: [`tile_edges`] merges both sides into its stored edge.
///
/// Only authored edges are read. A solid tile's are all blocked too
/// ([`TileType::with_solid_edges`]), but the edge governing a move never
/// touches a solid tile, so minting for those would only waste entities. The
/// empty tiles minted here block no southern edge: nothing cascades, and the
/// mints are collected before any is inserted.
fn mint_empty_tiles(layer: &mut LayerTiles) {
    let mut mints: HashMap<GridPos, TileType> = HashMap::new();
    for stack in &layer.stacks {
        for direction in [Direction::SouthWest, Direction::South, Direction::SouthEast] {
            if stack.tile_type.edge(direction) != EdgeState::Blocked {
                continue;
            }
            let (owner_pos, owner_dir) = TileEdges::owner(stack.grid_pos, direction);
            if layer.stack_at.contains_key(&owner_pos) {
                continue;
            }
            // Blocked wins, so a repeated edge stays blocked.
            let mint = mints.entry(owner_pos).or_insert(empty_tile_type());
            match owner_dir {
                Direction::NorthWest => mint.north_west = EdgeState::Blocked,
                Direction::North => mint.north = EdgeState::Blocked,
                Direction::NorthEast => mint.north_east = EdgeState::Blocked,
                // `owner` hands southern directions back as northern copies.
                Direction::SouthWest | Direction::South | Direction::SouthEast => {
                    unreachable!("the owner holds the edge on its north side")
                }
            }
        }
    }
    // Spawned in a stable order, whatever the map's: the same map gives the
    // same tiles.
    let mut mints: Vec<_> = mints.into_iter().collect();
    mints.sort_by_key(|&(grid_pos, _)| (grid_pos.col, grid_pos.drow));
    for (grid_pos, tile_type) in mints {
        layer.stack_at.insert(grid_pos, layer.stacks.len());
        layer.stacks.push(TileStack {
            grid_pos,
            tile_type,
            sprites: vec![],
        });
    }
}

/// The type of an empty tile: free to occupy, every edge free — [`TileType`]'s
/// defaults but for the state, which is solid.
fn empty_tile_type() -> TileType {
    TileType {
        state: TileState::Free,
        ..TileType::default()
    }
}

/// The Tiled tile the world origin sits on for a map `width` by `height`
/// tiles: a tile near the middle.
///
/// When the middle falls between two tiles (even width or height), the left
/// column and the bottom row are the origin (`Tiled Editor.md` §Map). The
/// column origin then stays on an even column: the stagger has to keep
/// matching Tiled's (odd columns shifted down), which an odd shift would flip.
fn origin_tile(width: u32, height: u32) -> (i32, i32) {
    ((width as i32 / 2) & !1, height as i32 / 2)
}

/// Grid cell of the tile at Tiled `(x, y)` in a map `width` by `height`
/// tiles, on layer `z`.
///
/// Rows are flipped, since Tiled's y points down and world +y is screen-up.
pub(super) fn tile_grid_pos(x: i32, y: i32, z: i32, width: u32, height: u32) -> GridPos {
    let (origin_col, origin_row) = origin_tile(width, height);
    GridPos::from_offset(x - origin_col, origin_row - y, z)
}

/// Game position of a Tiled map point at pixel `(x, y)` on z layer `z`, for a
/// map `width` by `height` tiles. `None` when the point is off the game's
/// lattice.
///
/// Tile centers of the 32x20 tiles of `Tiling.md` sit `2*DX_PX +
/// 3*DX_PX*column` px right and `2*DY_PX + 4*DY_PX*row + 2*DY_PX` px down for
/// odd columns, from the map's top-left. Hexagon vertices then sit `2*DX_PX`
/// or `DX_PX` px and `2*DY_PX` px away from a center, so every center and
/// every vertex has x a multiple of [`DX_PX`] and y a multiple of [`DY_PX`]
/// from the origin tile's center — the rule of `Tiled Editor.md` §Object.
fn point_game_pos(x: f32, y: f32, z: i32, width: u32, height: u32) -> Option<GamePos> {
    let (origin_col, origin_row) = origin_tile(width, height);
    // Tiled's y points down, the game's up.
    let dx = x - 2.0 * DX_PX as f32 - 3.0 * DX_PX as f32 * origin_col as f32;
    let dy = 2.0 * DY_PX as f32 + 4.0 * DY_PX as f32 * origin_row as f32 - y;
    (dx % DX_PX as f32 == 0.0 && dy % DY_PX as f32 == 0.0)
        .then(|| GamePos::new(dx as i32 / DX_PX as i32, dy as i32 / DY_PX as i32, z))
}

/// A Tiled color as the game renders it: Tiled colors are sRGB.
fn background_color(color: tiled::Color) -> Color {
    Color::srgba_u8(color.red, color.green, color.blue, color.alpha)
}

#[cfg(test)]
mod tests {
    use std::{
        collections::HashMap,
        path::{Path, PathBuf},
    };

    use super::*;

    /// The `class` attribute of a Tiled layer the plugin reads a z from.
    const LAYER_CLASS: &str = r#"class="jms::plugins::tiling::LayerType""#;
    /// The `type` attribute of a tileset tile the plugin reads a type from.
    const TILE_CLASS: &str = "jms::plugins::tiling::TileType";
    /// Tiled's name for the exported [`TileState`] enum.
    const TILE_STATE: &str = "jms::components::tile::TileState";
    /// Tiled's name for the exported [`EdgeState`] enum.
    const EDGE_STATE: &str = "jms::components::tile::EdgeState";

    /// Every cell of a 4x4 map, empty.
    const EMPTY: [[u32; 4]; 4] = [[0; 4]; 4];

    /// A 4x4 map with the game's layout, holding `layers`.
    fn map_xml(layers: &str) -> String {
        format!(
            r#"<?xml version="1.0" encoding="UTF-8"?>
<map version="1.11" orientation="hexagonal" renderorder="right-down" width="4" height="4" tilewidth="32" tileheight="20" infinite="0" hexsidelength="16" staggeraxis="x" staggerindex="odd">
 <tileset firstgid="1" source="tiles.tsx"/>
 {layers}
</map>"#
        )
    }

    /// The map's tileset: six 32x32 tiles in one image, `tiles` being its
    /// `<tile>` elements. A tile's gid is its id plus one.
    fn tileset_xml(tiles: &str) -> String {
        format!(
            r#"<tileset version="1.11" name="tiles" tilewidth="32" tileheight="32" tilecount="6" columns="2">
 <image source="tiles.png" width="64" height="96"/>
 {tiles}
</tileset>"#
        )
    }

    /// Parses the map `map` over the tileset `tileset`. Both are inline: no
    /// asset file is read, only what the loader's own parse makes of them.
    fn parse_with(map: &str, tileset: &str) -> tiled::Result<ParsedMap> {
        let sources = HashMap::from([
            (PathBuf::from("tiled/map.tmx"), map.as_bytes().to_vec()),
            (
                PathBuf::from("tiled/tiles.tsx"),
                tileset.as_bytes().to_vec(),
            ),
        ]);
        let (map, _) = crate::third_party::tiled::parse_map(Path::new("tiled/map.tmx"), &sources);
        parse_map(&map?)
    }

    /// Parses a 4x4 map holding `layers` over a tileset of `tiles`.
    fn parse(layers: &str, tiles: &str) -> tiled::Result<ParsedMap> {
        parse_with(&map_xml(layers), &tileset_xml(tiles))
    }

    /// [`parse`], for a map that must be accepted.
    fn parsed(layers: &str, tiles: &str) -> ParsedMap {
        parse(layers, tiles).unwrap_or_else(|err| panic!("the map was rejected: {err}"))
    }

    /// Why the map was rejected, as the loader reports it.
    fn rejection(result: tiled::Result<ParsedMap>) -> String {
        match result {
            Ok(_) => panic!("the map was accepted"),
            Err(err) => err.to_string(),
        }
    }

    /// A 4x4 tile layer named `name`: `attrs` on its element, `properties` as
    /// its `<properties>` element, and `rows` as its tiles — the gid of each,
    /// 0 for none.
    fn tile_layer(name: &str, attrs: &str, properties: &str, rows: [[u32; 4]; 4]) -> String {
        let gids: Vec<String> = rows.iter().flatten().map(u32::to_string).collect();
        format!(
            r#"<layer name="{name}" width="4" height="4" {attrs}>{properties}<data encoding="csv">{}</data></layer>"#,
            gids.join(",")
        )
    }

    /// A layer of class [`LAYER_CLASS`] at local z `z`, offset to the height
    /// Tiled shows that z at, holding `rows`.
    fn z_layer(z: i32, rows: [[u32; 4]; 4]) -> String {
        tile_layer(
            &format!("z {z}"),
            &format!(r#"{LAYER_CLASS} offsety="{}""#, -11 * z),
            &format!(r#"<properties><property name="z" type="float" value="{z}"/></properties>"#),
            rows,
        )
    }

    /// A group of class [`LAYER_CLASS`] at local z `z`, holding `layers`.
    fn z_group(z: i32, layers: &str) -> String {
        format!(
            r#"<group name="z {z}" {LAYER_CLASS} offsety="{}"><properties><property name="z" type="float" value="{z}"/></properties>{layers}</group>"#,
            -11 * z
        )
    }

    /// A 4x4 tile layer's tiles from `cells` of ((x, y), gid); every other
    /// cell is empty.
    fn tiles(cells: &[((usize, usize), u32)]) -> [[u32; 4]; 4] {
        let mut rows = EMPTY;
        for &((x, y), gid) in cells {
            rows[y][x] = gid;
        }
        rows
    }

    /// A tileset tile of class [`TILE_CLASS`] with `properties`; none when
    /// empty.
    fn typed_tile(id: u32, properties: &str) -> String {
        let properties = if properties.is_empty() {
            String::new()
        } else {
            format!("<properties>{properties}</properties>")
        };
        format!(r#"<tile id="{id}" type="{TILE_CLASS}">{properties}</tile>"#)
    }

    /// A class-typed enum property `name` of Tiled class `class`, choosing
    /// `variant`. Tiled leaves the `:variant` member out when it is the
    /// enum's default, which an empty `variant` stands for.
    fn enum_property(name: &str, class: &str, variant: &str) -> String {
        if variant.is_empty() {
            format!(r#"<property name="{name}" type="class" propertytype="{class}"/>"#)
        } else {
            format!(
                r#"<property name="{name}" type="class" propertytype="{class}"><properties><property name=":variant" value="{variant}"/></properties></property>"#
            )
        }
    }

    /// A tileset tile of class [`TILE_CLASS`] in the tile state `state`, with
    /// `edges` as the edge properties to add to its `state`.
    fn state_tile(id: u32, state: &str, edges: &str) -> String {
        typed_tile(
            id,
            &format!("{}{edges}", enum_property("state", TILE_STATE, state)),
        )
    }

    /// A tileset tile of class [`TILE_CLASS`] that is free.
    fn free_tile(id: u32, edges: &str) -> String {
        state_tile(id, "Free", edges)
    }

    /// A point object named `name` at `(x, y)` px, of Tiled class `class`.
    fn point(name: &str, x: i32, y: i32, class: &str) -> String {
        let class = if class.is_empty() {
            String::new()
        } else {
            format!(r#" type="{class}""#)
        };
        format!(r#"<object name="{name}"{class} x="{x}" y="{y}"><point/></object>"#)
    }

    /// An object layer holding `objects`.
    fn object_layer(objects: &str) -> String {
        format!(r#"<objectgroup name="objects">{objects}</objectgroup>"#)
    }

    /// The z of every layer of `map`, in order.
    fn zs(map: &ParsedMap) -> Vec<i32> {
        map.layers.iter().map(|layer| layer.z).collect()
    }

    /// The tile `map` puts at Tiled `(x, y)` on z layer `z` of a 4x4 map.
    fn tile(map: &ParsedMap, x: i32, y: i32, z: i32) -> &ParsedTile {
        let grid_pos = tile_grid_pos(x, y, z, 4, 4);
        map.layers
            .iter()
            .flat_map(|layer| &layer.tiles)
            .find(|tile| tile.grid_pos == grid_pos)
            .unwrap_or_else(|| panic!("no tile at Tiled ({x}, {y}) on z {z}"))
    }

    /// The tile ids `map` draws on the tile at Tiled `(x, y)` on z layer `z`,
    /// bottom first.
    fn sprites(map: &ParsedMap, x: i32, y: i32, z: i32) -> Vec<u32> {
        tile(map, x, y, z)
            .sprites
            .iter()
            .map(|sprite| sprite.tile)
            .collect()
    }

    #[test]
    fn z_is_inherited_additively_through_groups() {
        let map = parsed(
            &format!(
                "{}{}{}",
                z_group(
                    1,
                    &z_group(1, &tile_layer("high", "", "", tiles(&[((0, 0), 1)])))
                ),
                // A layer with no class adds nothing: it sits on z 0.
                tile_layer("ground", "", "", tiles(&[((1, 0), 1)])),
                // A group hands its z down to a layer that has none.
                z_group(-1, &tile_layer("basement", "", "", tiles(&[((2, 0), 1)])))
            ),
            "",
        );

        // Two nested groups add up, a group alone is handed down, and the
        // layers come out in z order whatever the map's.
        assert_eq!(zs(&map), [-1, 0, 2]);
        assert_eq!(sprites(&map, 0, 0, 2), [0]);
        assert_eq!(sprites(&map, 1, 0, 0), [0]);
        assert_eq!(sprites(&map, 2, 0, -1), [0]);
    }

    #[test]
    fn a_tiled_tile_layer_carries_its_own_z() {
        // The top-level form of `Test.tmx`: a tile layer holding the class.
        let map = parsed(&z_layer(-1, tiles(&[((2, 3), 1)])), "");
        assert_eq!(zs(&map), [-1]);
        assert_eq!(sprites(&map, 2, 3, -1), [0]);
    }

    #[test]
    fn layer_offsets_must_match_their_z() {
        let one = tiles(&[((0, 0), 1)]);

        // z 1, shown at the height of z 2.
        let wrong_height = tile_layer(
            "a",
            &format!(r#"{LAYER_CLASS} offsety="-22""#),
            r#"<properties><property name="z" type="float" value="1"/></properties>"#,
            one,
        );
        assert!(
            rejection(parse(&wrong_height, "")).contains("offsety -22 px does not match its z 1"),
            "an offsety contradicting z must fail"
        );

        // A layer with no class is at z 0, however its author moved it.
        let unclassed = tile_layer("a", r#"offsety="-11""#, "", one);
        assert!(
            rejection(parse(&unclassed, "")).contains("does not match its z 0"),
            "an offset on an unclassed layer must fail"
        );

        // Between two z layers.
        let fractional = tile_layer(
            "a",
            LAYER_CLASS,
            r#"<properties><property name="z" type="float" value="0.5"/></properties>"#,
            one,
        );
        assert!(
            rejection(parse(&fractional, "")).contains("must be whole"),
            "a fractional z must fail"
        );

        // A z the grid cannot number.
        let huge = tile_layer(
            "a",
            LAYER_CLASS,
            r#"<properties><property name="z" type="float" value="99999999999"/></properties>"#,
            one,
        );
        assert!(
            rejection(parse(&huge, "")).contains("must be whole"),
            "a z out of range must fail"
        );

        let shifted = tile_layer("a", r#"offsetx="4""#, "", one);
        assert!(
            rejection(parse(&shifted, "")).contains("offsetx 4 is not 0"),
            "an offsetx must fail"
        );
    }

    #[test]
    fn layer_classes_must_be_layertype() {
        // An empty layer is still checked: nothing in it depends on its class.
        let other = tile_layer(
            "a",
            r#"class="jms::components::entity::PlayerSpawn""#,
            "",
            EMPTY,
        );
        assert!(rejection(parse(&other, "")).contains("is not supported"));
    }

    #[test]
    fn tile_classes_must_be_tiletype() {
        let other = r#"<tile id="1" type="jms::components::tile::TileState"/>"#;
        let map = z_layer(0, tiles(&[((0, 0), 2)]));
        assert!(rejection(parse(&map, other)).contains("is not supported"));
    }

    #[test]
    fn tile_enum_properties_must_be_of_the_expected_class() {
        let swapped = typed_tile(1, &enum_property("state", EDGE_STATE, "Free"));
        let map = z_layer(0, tiles(&[((0, 0), 2)]));
        assert!(rejection(parse(&map, &swapped)).contains("expected"));
    }

    #[test]
    fn tile_types_are_read_from_their_class() {
        let tileset = [
            // Explicitly free.
            free_tile(1, ""),
            // The member left at the enum's default, which Tiled omits.
            typed_tile(2, &enum_property("state", TILE_STATE, "")),
            // No properties at all.
            typed_tile(3, ""),
            // A variant the enum no longer has: a stale export.
            typed_tile(4, &enum_property("state", TILE_STATE, "Blocked")),
            // Obstructed, one edge blocked, next to an unknown property.
            state_tile(
                5,
                "Obstructed",
                &format!(
                    "{}{}",
                    enum_property("north_east", EDGE_STATE, "Blocked"),
                    r#"<property name="floor" type="bool" value="true"/>"#
                ),
            ),
        ]
        .join("");
        let map = parsed(
            &z_layer(
                0,
                tiles(&[
                    ((0, 0), 2),
                    ((1, 0), 3),
                    ((2, 0), 4),
                    ((3, 0), 5),
                    ((0, 2), 6),
                ]),
            ),
            &tileset,
        );

        // A property left out is the enum's default (Free), not the TileType
        // field's: only a tile without the property at all is Solid.
        assert_eq!(tile(&map, 0, 0, 0).state, TileState::Free);
        assert_eq!(tile(&map, 1, 0, 0).state, TileState::Free);
        assert_eq!(tile(&map, 2, 0, 0).state, TileState::Solid);
        assert_eq!(tile(&map, 2, 0, 0).edges, TileEdges::BLOCKED);
        // The stale variant falls back on the enum's default, with a warning.
        assert_eq!(tile(&map, 3, 0, 0).state, TileState::Free);
        // The unknown property is skipped, with a warning; the rest is read.
        let obstructed = tile(&map, 0, 2, 0);
        assert_eq!(obstructed.state, TileState::Obstructed);
        assert_eq!(
            obstructed.edges,
            TileEdges {
                north_east: EdgeState::Blocked,
                ..TileEdges::FREE
            }
        );
        // Nothing else declares a blocked edge.
        assert_eq!(tile(&map, 0, 0, 0).edges, TileEdges::FREE);
    }

    #[test]
    fn unknown_properties_do_not_fail_the_map() {
        // A stray z on a layer without the class that reads it, an extra
        // property next to a read one, an unknown one on a tile: all reported,
        // none fatal.
        let map = parsed(
            &format!(
                "{}{}",
                tile_layer(
                    "a",
                    "",
                    r#"<properties><property name="z" type="float" value="7"/></properties>"#,
                    tiles(&[((0, 0), 2)])
                ),
                tile_layer(
                    "b",
                    &format!(r#"{LAYER_CLASS} offsety="-11""#),
                    r#"<properties><property name="z" type="float" value="1"/><property name="elevation" type="int" value="9"/></properties>"#,
                    tiles(&[((0, 0), 1)])
                )
            ),
            &typed_tile(1, r#"<property name="floor" type="bool" value="true"/>"#),
        );
        assert_eq!(zs(&map), [0, 1]);
        // The stray z is not read: the layer stays at z 0.
        assert_eq!(tile(&map, 0, 0, 0).state, TileState::Solid);
        // The read z is: the other layer rose to z 1, with its tile.
        assert_eq!(sprites(&map, 0, 0, 1), [0]);
    }

    #[test]
    fn tiles_stack_across_tiled_layers_on_one_hexagon() {
        let tileset = [
            // Free.
            free_tile(1, ""),
            // Free, its north edge blocked.
            free_tile(2, &enum_property("north", EDGE_STATE, "Blocked")),
            // Obstructed.
            state_tile(3, "Obstructed", ""),
            // Free, its south and south-west edges blocked.
            free_tile(
                4,
                &format!(
                    "{}{}",
                    enum_property("south", EDGE_STATE, "Blocked"),
                    enum_property("south_west", EDGE_STATE, "Blocked")
                ),
            ),
        ]
        .join("");
        let lower = z_layer(
            0,
            tiles(&[
                ((0, 0), 2),
                ((1, 0), 3),
                ((1, 1), 5),
                ((1, 2), 2),
                ((0, 2), 2),
                ((3, 2), 2),
                ((3, 3), 2),
            ]),
        );
        // The same z, later in the map: drawn on top of the lower layer.
        let upper = z_layer(0, tiles(&[((0, 0), 4), ((3, 2), 1)]));
        let map = parsed(&format!("{lower}{upper}"), &tileset);

        // One hexagon, two Tiled tiles: one game tile holding both sprites,
        // with the strictest state.
        assert_eq!(tile(&map, 0, 0, 0).state, TileState::Obstructed);
        assert_eq!(sprites(&map, 0, 0, 0), [1, 3]);
        assert_eq!(sprites(&map, 3, 2, 0), [1, 0]);
        assert_eq!(map.layers[0].tiles.len(), 7);

        // An edge one side blocks is the edge both sides share.
        assert_eq!(
            tile(&map, 1, 0, 0).edges,
            TileEdges {
                north: EdgeState::Blocked,
                ..TileEdges::FREE
            }
        );

        // A tile's southern edges are its southern neighbors' northern ones:
        // the tile blocking south hands it to the tile below it, and the one
        // blocking south-west to that neighbor's north-east copy.
        assert_eq!(
            tile(&map, 1, 2, 0).edges,
            TileEdges {
                north: EdgeState::Blocked,
                ..TileEdges::FREE
            }
        );
        assert_eq!(
            tile(&map, 0, 2, 0).edges,
            TileEdges {
                north_east: EdgeState::Blocked,
                ..TileEdges::FREE
            }
        );

        // A solid tile, stacked over a free one, blocks the edge it shares
        // with the free tile south of it.
        assert_eq!(tile(&map, 3, 2, 0).state, TileState::Solid);
        assert_eq!(
            tile(&map, 3, 3, 0).edges,
            TileEdges {
                north: EdgeState::Blocked,
                ..TileEdges::FREE
            }
        );
    }

    #[test]
    fn sprites_stack_by_their_tile_category_not_layer_order() {
        let tileset = [
            // Free, every edge free: a decoration.
            free_tile(1, ""),
            // Free, its north edge blocked: a north wall.
            free_tile(2, &enum_property("north", EDGE_STATE, "Blocked")),
            // Free, its south edge blocked: a south wall.
            free_tile(3, &enum_property("south", EDGE_STATE, "Blocked")),
            // Obstructed: an obstacle.
            state_tile(4, "Obstructed", ""),
        ]
        .join("");
        // Three layers on one z, in the order they are met: the first draws
        // a south wall over an obstacle, the second a decoration over
        // another decoration, the last a north wall.
        let walls = z_layer(0, tiles(&[((0, 0), 4), ((1, 0), 5)]));
        let floors = z_layer(0, tiles(&[((0, 0), 2), ((1, 0), 2)]));
        let north = z_layer(0, tiles(&[((0, 0), 3)]));
        let map = parsed(&format!("{walls}{floors}{north}"), &tileset);

        // Bottom first is the category order, whatever the layers' order: a
        // wall met last draws under a decoration met first, and the later
        // decoration under the first layer's obstacle. (Tile ids, not gids.)
        assert_eq!(sprites(&map, 0, 0, 0), [2, 1, 3]);
        assert_eq!(sprites(&map, 1, 0, 0), [1, 4]);
    }

    #[test]
    fn tileset_tiles_must_fit_a_render_category() {
        // Free while blocking edges on both its north and south sides: no
        // category says how it draws.
        let questionable = free_tile(
            3,
            &format!(
                "{}{}",
                enum_property("north", EDGE_STATE, "Blocked"),
                enum_property("south", EDGE_STATE, "Blocked")
            ),
        );
        // A layer drawing the questionable tile fails.
        let used = z_layer(0, tiles(&[((0, 0), 4)]));
        assert!(
            rejection(parse(&used, &questionable)).contains("fits no tile category"),
            "a used tile of no category must fail"
        );
        // So does one no layer draws: every tileset tile is read before the
        // layers, and questionable data is diagnosed however hidden.
        let unused = z_layer(0, tiles(&[((0, 0), 1)]));
        assert!(
            rejection(parse(&unused, &questionable)).contains("fits no tile category"),
            "an unused tile of no category must fail too"
        );
    }

    #[test]
    fn blocked_southern_edges_facing_a_gap_mint_an_empty_tile() {
        let tileset = [
            // Free, its south edge blocked.
            free_tile(1, &enum_property("south", EDGE_STATE, "Blocked")),
            // Free, its south-west edge blocked.
            free_tile(2, &enum_property("south_west", EDGE_STATE, "Blocked")),
            // Free, every edge free.
            free_tile(3, ""),
        ]
        .join("");
        let map = parsed(
            &z_layer(
                0,
                tiles(&[((1, 2), 2), ((2, 1), 3), ((3, 1), 2), ((3, 2), 4)]),
            ),
            &tileset,
        );
        // The four tiles Tiled draws, and one empty tile per gap a blocked
        // edge faces.
        assert_eq!(map.layers[0].tiles.len(), 6);

        // The gap south of (1, 2): free, nothing to draw, and holding the
        // edge as its own northern copy.
        let south = tile(&map, 1, 3, 0);
        assert_eq!(south.state, TileState::Free);
        assert_eq!(
            south.edges,
            TileEdges {
                north: EdgeState::Blocked,
                ..TileEdges::FREE
            }
        );
        assert!(south.sprites.is_empty());

        // Same, mirrored, on the gap south-west of (2, 1).
        let south_west = tile(&map, 1, 1, 0);
        assert_eq!(south_west.state, TileState::Free);
        assert_eq!(
            south_west.edges,
            TileEdges {
                north_east: EdgeState::Blocked,
                ..TileEdges::FREE
            }
        );
        assert!(south_west.sprites.is_empty());

        // The south edge of (3, 1) faces a tile, (3, 2): no empty tile there,
        // and the tile itself stores the edge. Nothing else is minted: the
        // count above holds.
        assert_eq!(
            tile(&map, 3, 2, 0).edges,
            TileEdges {
                north: EdgeState::Blocked,
                ..TileEdges::FREE
            }
        );
    }

    #[test]
    fn solid_tiles_block_all_their_edges() {
        let map = parsed(
            &z_layer(0, tiles(&[((0, 0), 1), ((0, 1), 2)])),
            &free_tile(1, ""),
        );

        // Tile id 0 (gid 1) has no `<tile>` element: the default type, Solid,
        // which blocks all six of its edges...
        assert_eq!(tile(&map, 0, 0, 0).edges, TileEdges::BLOCKED);
        // ...including the one it shares with the free tile south of it,
        // which that tile stores as its northern edge.
        assert_eq!(
            tile(&map, 0, 1, 0).edges,
            TileEdges {
                north: EdgeState::Blocked,
                ..TileEdges::FREE
            }
        );

        // Gaps all around them, every edge blocked, and no empty tile: a
        // solid tile's edges are never the ones a move is governed by.
        assert_eq!(map.layers[0].tiles.len(), 2);
    }

    #[test]
    fn flipped_tiles_are_kept_and_rotated_ones_rejected() {
        const FLIP_H: u32 = 0x8000_0000;
        const FLIP_V: u32 = 0x4000_0000;
        const FLIP_D: u32 = 0x2000_0000;

        let map = parsed(&z_layer(0, tiles(&[((0, 0), FLIP_H | FLIP_V | 1)])), "");
        let sprite = &tile(&map, 0, 0, 0).sprites[0];
        assert!(sprite.flip_h && sprite.flip_v);

        let map = z_layer(0, tiles(&[((0, 0), FLIP_D | 1)]));
        let why = rejection(parse(&map, ""));
        assert!(why.contains("rotated tiles are not supported"), "{why}");
        assert!(why.contains("(0, 0) of z layer 0"), "{why}");
    }

    #[test]
    fn points_land_on_the_game_lattice() {
        // 30x20 like `Test.tmx`: the origin tile's center is at (352, 210) px.
        let pos = |x: f32, y: f32, z: i32| point_game_pos(x, y, z, 30, 20);

        // "Lower Left", on the map's bottom-left tile.
        assert_eq!(pos(16.0, 390.0, 0), Some(GamePos::new(-42, -36, 0)));
        // Odd columns sit half a tile lower in Tiled: the tile right of the
        // bottom-left one.
        assert_eq!(pos(40.0, 400.0, 0), Some(GamePos::new(-39, -38, 0)));
        // One hex north of "Lower Left": north is up on screen, and world
        // +y is up.
        assert_eq!(pos(16.0, 370.0, 0), Some(GamePos::new(-42, -32, 0)));
        // A raised layer keeps the tile indexes; only z changes.
        assert_eq!(pos(328.0, 120.0, 1), Some(GamePos::new(-3, 18, 1)));
        // A vertex: (2, 2) is no hexagon center.
        assert_eq!(pos(368.0, 200.0, 0), Some(GamePos::new(2, 2, 0)));
        assert!(!GamePos::new(2, 2, 0).is_grid_pos());
        // "Player Spawn" of `Test.tmx`.
        assert_eq!(pos(424.0, 160.0, 1), Some(GamePos::new(9, 10, 1)));

        // Off the lattice: no position, and so a failed load.
        assert_eq!(pos(20.0, 390.0, 0), None);
        assert_eq!(pos(16.0, 386.0, 0), None);
        // Only the multiples matter: an odd y is neither a center nor a
        // vertex, and is still a lattice point.
        assert_eq!(pos(16.0, 385.0, 0), Some(GamePos::new(-42, -35, 0)));
        assert!(!GamePos::new(-42, -35, 0).is_grid_pos());
    }

    #[test]
    fn every_tile_center_is_a_lattice_point() {
        // The lattice points may sit on is the one tiles are placed on.
        for (width, height) in [(4u32, 4u32), (30, 20)] {
            for y in 0..height {
                for x in 0..width {
                    let center = (
                        16.0 + 24.0 * x as f32,
                        10.0 + 20.0 * y as f32 + 10.0 * (x & 1) as f32,
                    );
                    assert_eq!(
                        point_game_pos(center.0, center.1, 0, width, height),
                        Some(GamePos::from(tile_grid_pos(
                            x as i32, y as i32, 0, width, height
                        ))),
                        "tile ({x}, {y}) of a {width}x{height} map"
                    );
                }
            }
        }
    }

    #[test]
    fn objects_are_placed_from_the_map_origin() {
        // A 4x4 map: the center of tile (3, 1) — an odd column, half a tile
        // lower — is at (88, 40) px.
        let map = parsed(
            &object_layer(&point(
                "Spawn",
                88,
                40,
                "jms::components::entity::PlayerSpawn",
            )),
            "",
        );
        let [object] = map.layers[0].objects.as_slice() else {
            panic!("one object expected, found {}", map.layers[0].objects.len());
        };
        assert_eq!(object.name, "Spawn");
        assert_eq!(
            object.class.as_deref(),
            Some("jms::components::entity::PlayerSpawn")
        );
        assert_eq!(object.game_pos, GamePos::from(tile_grid_pos(3, 1, 0, 4, 4)));
    }

    #[test]
    fn objects_take_the_z_of_their_layer_and_share_its_tile_layer() {
        // The object group's offset is the rise of its z: the object stays at
        // the origin tile's center, (64, 50) px in a 4x4 map.
        let map = parsed(
            &z_group(
                2,
                &format!(
                    "{}{}",
                    object_layer(&point("Spawn", 64, 50, "")),
                    tile_layer("floor", "", "", tiles(&[((0, 0), 1)]))
                ),
            ),
            "",
        );
        // Objects and tiles of one z go under the same Tile Layer.
        assert_eq!(zs(&map), [2]);
        assert_eq!(map.layers[0].objects.len(), 1);
        assert_eq!(map.layers[0].objects[0].class, None);
        assert_eq!(map.layers[0].objects[0].game_pos, GamePos::new(0, 0, 2));
        assert_eq!(map.layers[0].tiles.len(), 1);
    }

    #[test]
    fn objects_must_be_lattice_points() {
        let off_x = object_layer(&point("Spawn", 68, 50, ""));
        let why = rejection(parse(&off_x, ""));
        assert!(why.contains("not on the game's lattice"), "{why}");
        assert!(why.contains("Spawn"), "{why}");

        let off_y = object_layer(&point("Spawn", 64, 52, ""));
        assert!(
            rejection(parse(&off_y, "")).contains("not on the game's lattice"),
            "a y off the lattice must fail"
        );
    }

    #[test]
    fn only_point_objects_are_supported() {
        for (name, object) in [
            // Sized, even at the origin tile's center.
            (
                "rect",
                r#"<object name="rect" x="64" y="50" width="8" height="5"/>"#,
            ),
            (
                "ellipse",
                r#"<object name="ellipse" x="64" y="50"><ellipse/></object>"#,
            ),
            (
                "polygon",
                r#"<object name="polygon" x="64" y="50"><polygon points="0,0 8,0 0,5"/></object>"#,
            ),
        ] {
            let why = rejection(parse(&object_layer(object), ""));
            assert!(why.contains("only point objects are supported"), "{why}");
            assert!(why.contains(name), "{why}");
        }
    }

    #[test]
    fn image_layers_are_ignored() {
        // An editor backdrop is neither validated nor spawned, whatever it
        // declares.
        let map = parsed(
            &format!(
                r#"<imagelayer name="backdrop" class="jms::components::entity::PlayerSpawn" offsetx="12" offsety="40"><image source="back.png" width="64" height="64"/></imagelayer>{}"#,
                tile_layer("a", "", "", tiles(&[((0, 0), 1)]))
            ),
            "",
        );
        assert_eq!(zs(&map), [0]);
        assert_eq!(map.layers[0].tiles.len(), 1);
        assert_eq!(map.layers[0].objects.len(), 0);
    }

    #[test]
    fn hidden_layers_are_still_imported() {
        // `visible` is for the editor only.
        let map = parsed(
            &tile_layer("a", r#"visible="0""#, "", tiles(&[((1, 1), 1)])),
            "",
        );
        assert_eq!(sprites(&map, 1, 1, 0), [0]);
    }

    #[test]
    fn tilesets_must_render_tiles_at_tile_size() {
        let grid =
            tileset_xml("").replace(r#"columns="2""#, r#"columns="2" tilerendersize="grid""#);
        let why = rejection(parse_with(&map_xml(""), &grid));
        assert!(why.contains("tilerendersize must be \"tile\""), "{why}");
    }

    #[test]
    fn the_background_color_is_read() {
        let colored = map_xml("").replace(
            "renderorder",
            r##"backgroundcolor="#80FF8000" renderorder"##,
        );
        // Tiled writes alpha first: #AARRGGBB.
        assert_eq!(
            parse_with(&colored, &tileset_xml(""))
                .unwrap()
                .background_color,
            Some(Color::srgba_u8(255, 128, 0, 128))
        );
        assert_eq!(parsed("", "").background_color, None);
    }

    /// Map sizes covering even and odd widths and heights.
    const MAP_SIZES: [(u32, u32); 4] = [(30, 20), (31, 20), (30, 21), (1, 1)];

    #[test]
    fn tiled_tiles_land_on_hex_centers() {
        for (width, height) in MAP_SIZES {
            for y in 0..height as i32 {
                for x in 0..width as i32 {
                    assert!(
                        GamePos::from(tile_grid_pos(x, y, 0, width, height)).is_grid_pos(),
                        "tile ({x}, {y}) of a {width}x{height} map is not on a hex center"
                    );
                }
            }
        }
    }

    #[test]
    fn tiled_tiles_keep_their_neighbors() {
        let (width, height) = MAP_SIZES[0];
        for y in 0..height as i32 {
            for x in 0..width as i32 {
                let tile = tile_grid_pos(x, y, 0, width, height);
                let is_neighbor =
                    |other: GridPos| tile.neighbors().any(|(_, neighbor)| neighbor == other);
                // The Tiled tiles to the right and below are hex neighbors.
                if x + 1 < width as i32 {
                    assert!(is_neighbor(tile_grid_pos(x + 1, y, 0, width, height)));
                }
                if y + 1 < height as i32 {
                    assert!(is_neighbor(tile_grid_pos(x, y + 1, 0, width, height)));
                }
            }
        }
    }

    #[test]
    fn tiled_top_rows_stand_further_north() {
        // Tiled's y points down, so its first row is the top of the map.
        assert!(
            GamePos::from(tile_grid_pos(0, 0, 0, 30, 20)).y
                > GamePos::from(tile_grid_pos(0, 19, 0, 30, 20)).y
        );
    }

    #[test]
    fn the_middle_tile_is_the_world_origin() {
        // For the even-sized test map, the origin is the left column and the
        // bottom row of the middle: tile 14 of 0..29, row 10 of 0..19.
        assert_eq!(
            GamePos::from(tile_grid_pos(14, 10, 0, 30, 20)),
            GamePos::new(0, 0, 0)
        );
        // The tile right of it steps one column right and, being an odd
        // column in Tiled, half a tile down.
        assert_eq!(
            GamePos::from(tile_grid_pos(15, 10, 0, 30, 20)),
            GamePos::new(3, -2, 0)
        );
        // Odd widths have a single middle column, but the column origin
        // stays even to keep the stagger matching Tiled, so it centers one
        // column left of the middle.
        assert_eq!(
            GamePos::from(tile_grid_pos(14, 10, 0, 31, 20)),
            GamePos::new(0, 0, 0)
        );
    }

    #[test]
    fn layers_rise_with_negative_offsets() {
        assert_eq!(layer_z(0.0), Some(0));
        assert_eq!(layer_z(-(HEX_Z_HEIGHT_OFFSET_PX as f32)), Some(1));
        assert_eq!(layer_z(-2.0 * HEX_Z_HEIGHT_OFFSET_PX as f32), Some(2));
        assert_eq!(layer_z(HEX_Z_HEIGHT_OFFSET_PX as f32), Some(-1));
        // Between two layers: not a layer of the grid.
        assert_eq!(layer_z(-(HEX_Z_HEIGHT_OFFSET_PX as f32) / 2.0), None);
    }
}

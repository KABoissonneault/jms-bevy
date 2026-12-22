---
name: jms-coordinate
description: Reference for JMS's two coordinate systems — GamePos game-grid coordinates and Bevy world-space pixels — covering the pixel mapping, screen orientation, z-layer semantics, and render ordering rules. Use when writing or reviewing code that converts grid positions to transforms or reasons about screen direction and layer/depth ordering. For the Tiled import/export conventions, see jms-tiled.
---

# JMS Coordinate Systems

JMS has exactly **two** coordinate systems. There is deliberately no intermediate
"map pixel" frame: earlier code defined a y-down pixel frame that the tiling
plugin then negated into world space. That frame was removed on purpose; do not
reintroduce it or a `center.y - px.y` style flip.

Authoritative sources: `src/projection.rs` (pixel constants + mapping),
`src/plugins/tiling/spawn.rs` (entity hierarchy, transforms + render
ordering), `doc/vault/jms/Tech Design/Tiling.md` (design authority; wiki
format). The Tiled-side conventions (map layout, import, export) live in the
`jms-tiled` skill.

## 1. GamePos — game/grid coordinates

`(x, y, z)` where x/y are quarter-hex units (dx, dy) on the horizontal slice and
z is the hex grid layer index. Hexagon centers and vertices sit on even y.

Key constants (pixel ones in `src/projection.rs`, grid steps in
`src/components/game_pos.rs`):

- `DX_PX` = 8 px per dx, `DY_PX` = 5 px per dy (`HEX_WIDTH_PX`/4, `HEX_HEIGHT_PX`/4)
- Neighbor steps: `COLUMN_DX` = 3, `ROW_DY` = 4, `DROW_DY` = 2
- `HEX_Z_HEIGHT_OFFSET_PX` = 11 px vertical distance between layers (doc calls it S)

`GamePos::from` (via `GridPos::from_offset`) staggers odd columns by
`-COLUMN_DY`, so those columns sit **below** the even-column row line on
screen (grid +y is screen-up; see below) — mirroring Tiled's own odd-column
down-shift, so a tile's GamePos matches where Tiled shows it.

## 2. Bevy world space — pixels

`pixel_delta` (`src/projection.rs`) is the **only** grid-to-pixel mapping and
returns world-space pixels directly (a `Vec2` usable in a `Transform`):

```rust
Vec2::new(DX_PX * x, DY_PX * y + HEX_Z_HEIGHT_OFFSET_PX * z)
```

Screen conventions (deliberate choices, don't "fix" them):

- +x renders right, **+y renders upward** — same as `Transform`. A map's origin
  tile `(0,0)` sits at the bottom-left of the extent.
- Higher z rises: `z=1` is `HEX_Z_HEIGHT_OFFSET_PX` above `z=0` and draws in
  front of it; `z=-1` sinks and draws behind. This matches Tiling.md's dimetric
  projection ("further on the y axis … display as 'higher' on the screen").
- Consumers must NOT negate y when using `pixel_delta` output.

Map tiles are a three-level hierarchy (`Tiling.md` §Entities), and each
`Transform` is local to its parent. Their translations add up to the one flat
transform of a tile sprite:

```rust
// Tile Layer: the whole rise of z
pixel_delta(GamePos::new(0, 0, z)).x, .y, get_coord_depth(GamePos::new(0, 0, z))
// Tile: its position, with no z term — the layer carries it
pixel_delta(game_pos.at_layer(0)).x, .y, get_coord_depth(game_pos.at_layer(0))
// Tile Sprite: its offset within the tile
sprite_x_offset, sprite_y_offset, category_offset + SPRITE_TIEBREAK_STEP * ties
// = (DX_PX * x, DY_PX * y + HEX_Z_HEIGHT_OFFSET_PX * z + sprite_y_offset,
//    get_coord_depth(game_pos) + category_offset + SPRITE_TIEBREAK_STEP * ties)
```

`sprite_y_offset` is applied in world space, where negative = down: the
square tile cell hangs a foundation strip below the 20 px hexagon, and the
tileset's `tileoffset` moves it. It is
`-((cell_height - HEX_HEIGHT_PX) / 2) - tileoffset_y` per tileset (-18 for the
32x32 cells of `Test.tmx`, whose tileoffset is 12 px down); `sprite_x_offset`
is `tileoffset_x`. Characters (`plugins/entity.rs`) are not map tiles: they
keep one flat transform.

## 3. Tiled maps — bridged, not a third system

Tiled map files are converted to `GridPos`/`GamePos` at import time (rows
flipped, middle-tile origin, each layer's `LayerType` class supplying the z its
`offsety` backs); the conventions live in the `jms-tiled` skill. Once spawned,
map entities use the same two systems above — no separate map-pixel frame
exists.

## Render ordering rules

Depth is `get_coord_depth` = `HEX_Z_LAYER_DEPTH * z - HEX_Y_DEPTH * y`, split
between the hierarchy levels above (`HEX_Z_LAYER_DEPTH` = 1.0 in
`projection.rs`).

- Layers never interleave: one z is a whole `HEX_Z_LAYER_DEPTH`, far more than
  the `HEX_Y_DEPTH` (0.001) a layer's rows span.
- Within a layer, tiles lower on the screen draw over tiles above them
  (Tiling.md: a tile's top must cover the bottom of the tile above). Grid +y is
  screen-up, so screen-lower means smaller y — hence the negated depth term
  `- HEX_Y_DEPTH * y`.
- Sprites stacked on one tile are ordered by their tileset tile's render
  category (`Tiled Editor.md` §Category), not by layer order: `SPRITE_ORDER_STEP`
  (0.001) bands of north wall (-2 steps) < decoration (-1) < obstacle and the
  entities (0) < south wall (+1), with ties within a category
  `SPRITE_TIEBREAK_STEP` (0.000001) apart, later layers on top. Every step
  stays far under one grid row's worth of depth, so no offset lets a sprite
  catch up with the row above it.

## Pitfalls

- No sign flips when consuming `pixel_delta`; it already emits world space.
- Don't flip z's sign in `pixel_delta`: layers would sink while still drawing in
  front, disagreeing with the elevation illusion.
- Grid +y is the opposite of image/atlas row order (atlas indices still traverse
  top-left, row by row downward). Grid direction and image direction are
  unrelated.
- Test comments in `game_pos.rs` describe directions in screen terms ("below
  the row line"); keep them consistent if you touch the stagger.
- `GridPos::to_offset` must stay the exact inverse of `from_offset`: the
  `+ (col & 1)` before the division keeps negative odd drows from truncating
  onto the even drow above them (they would collide in `HexStorage`).
- Sprite stacking offsets stay tiny (a few `SPRITE_ORDER_STEP`s), but nothing
  caps how many stack: a thousand sprites of one category on one hexagon would
  tie into the neighboring category's band.

If conventions ever change, update together: `pixel_delta` and its doc comment,
the transform/depth term in `tiling/spawn.rs`, the `projection.rs` tests, and reflect
the decision in `Tiling.md` (its Projection section currently leaves the y
screen direction unspecified; the code interprets it as +y up).

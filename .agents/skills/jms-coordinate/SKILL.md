---
name: jms-coordinate
description: Reference for JMS's two coordinate systems — GamePos game-grid coordinates and Bevy world-space pixels — covering the pixel mapping, screen orientation, z-layer semantics, and render ordering rules. Use when writing or reviewing code that converts grid positions to transforms or reasons about screen direction and layer/depth ordering. For the Tiled import/export conventions, see jms-tiled.
---

# JMS Coordinate Systems

JMS has exactly **two** coordinate systems. There is deliberately no intermediate
"map pixel" frame: earlier code defined a y-down pixel frame that `tiling.rs`
then negated into world space. That frame was removed on purpose; do not
reintroduce it or a `center.y - px.y` style flip.

Authoritative sources: `src/projection.rs` (pixel constants + mapping),
`src/plugins/tiling.rs` (transform + render ordering),
`doc/vault/jms/Tech Design/Tiling.md` (design authority; wiki format). The
Tiled-side conventions (map layout, import, export) live in the `jms-tiled`
skill.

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

`tiling.rs` composes the transform as:

```rust
Transform::from_xyz(
    px.x,
    px.y + atlas.sprite_y_offset,
    get_coord_depth(game_pos),
)
```

`sprite_y_offset` is applied in world space, where negative = down: the
square tile cell hangs a foundation strip below the 20 px hexagon. It is
`-(cell_height - HEX_HEIGHT_PX) / 2`, per tileset (-6 for the 32x32 cells of
`Tiling.md`).

## 3. Tiled maps — bridged, not a third system

Tiled map files are converted to `GridPos`/`GamePos` at import time (rows
flipped, middle-tile origin, layer `offsety` as z); the conventions live in
the `jms-tiled` skill. Once spawned, map entities use the same two systems
above — no separate map-pixel frame exists.

## Render ordering rules

- Layers are separated in render-z by `LAYER_ORDER_STEP` (1.0), which must stay
  larger than one layer's whole y-order span — enforced by the compile-time
  `TILE_ORDER_Y_RANGE < LAYER_ORDER_STEP` assert, so layers never interleave.
- Within a layer, tiles lower on the screen draw over tiles above them
  (Tiling.md: a tile's top 10 px must cover the bottom 22 px of the tile above).
  Grid +y is screen-up, so screen-lower means smaller y — hence the negated
  depth term `- pos.y * TILE_ORDER_Y_SCALE`.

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

If conventions ever change, update together: `pixel_delta` and its doc comment,
the transform/depth term in `tiling.rs`, the `projection.rs` tests, and reflect
the decision in `Tiling.md` (its Projection section currently leaves the y
screen direction unspecified; the code interprets it as +y up).

---
name: jms-tiled
description: Reference for the Tiled integration — map import conventions (hexagonal staggered layout, layer z inherited through groups, tile merging, empty tiles minted for blocked edges, exact point positions, object classes spawning components) and the dev export of custom property types (regex filters, use-as contexts, the Tiled JSON format). Use when expanding or debugging Tiled import or export, adding new object classes, or authoring maps for the game.
---

# JMS Tiled integration

Maps are authored in Tiled, imported into the game as entities, and the game's
reflected types are exported back for Tiled's Custom Types Editor. Class
strings are **full Rust type paths** (e.g.
`jms::components::entity::PlayerSpawn`) — that exactness is what the whole
flow keys on, in both directions.

Authoritative sources: `src/third_party/tiled.rs` (map loading),
`src/plugins/tiling/` (import: `parse.rs` reads the map, `classes.rs` holds the
`LayerType`/`TileType` classes, `spawn.rs` builds the entities),
`src/plugins/entity.rs` (player spawn),
`src/plugins/dev/tiled_types_export.rs`
(type export), `src/cli.rs` (`--export-tiled-properties`), and the
`jms-type` skill (which types reflect and register in which builds). Design
authority: `doc/vault/jms/Tech Design/Tiling.md` and `Tiled Editor.md`.

## Map layout (loader constraints)

Maps must be Tiled 1.11 "Hexagonal (Staggered)" maps, stagger axis x, odd
stagger index, finite, with 32x20 tiles and a 16 px hex side; anything else
fails to load (`third_party/tiled.rs`). External tilesets resolve through the
asset server and each tileset needs a single image, rendered at tile size.

**A rule the map breaks fails its load.** The loader also runs the tiling
plugin's parse (`validate_map`): a map with a layer off its z, an unknown layer
or tile class, a tileset tile fitting no render category, a rotated tile, or an
off-lattice point does not load at all —
the asset server reports the error and whatever was already spawned stays.
Only what is merely unread (an unknown property) is warned about and skipped.
The editor-side twin of these rules is Tiled's `Validate Map` command
(`assets/tiled/extensions/jms-layers.js`); when `validate_map` or the loader's
rules change, update that extension's checks in the same change.

## Import conventions (`plugins/tiling/`)

Tiled has no elevation and its y points down; the game bridges both:

- A Tiled tile `(x, y)` is a map-file index; `tile_grid_pos` converts it to a
  `GridPos` before anything else. Rows are flipped (Tiled's first row is the
  top of the map on screen), and the map is offset so its middle tile is
  GamePos (0, 0, 0). When the middle falls between two tiles (even
  width/height), the **left column / bottom row** is the origin. The column
  origin stays on an even column — an odd shift flips the stagger against
  Tiled and shears the map — so odd widths center one column left.
- Tiled has no elevation: a layer's class `jms::plugins::tiling::LayerType`
  declares the z it **adds** to its parent groups' (`z` property, default 0),
  and its `offsety` must back it — `-11` px per z, since negative is up on
  screen. `Map::layers()` only returns top-level layers: the walk recurses into
  groups itself. A layer of any other class, or whose offsets disagree with its
  z (including any `offsetx`), fails the load. Image layers are ignored.
- Tiles land on the entity hierarchy of `Tiling.md` §Entities: a `Tile Layer`
  entity per z, holding a `Tile` per hexagon and the layer's map objects. Tiled
  - Tiled tiles from several layers on one hexagon **stack on one game tile** as
  several `Tile Sprite` children, ordered by the render category of each
  contributing tileset tile (`Tiled Editor.md` §Category): north wall <
  decoration < obstacles and the entities at 0 < south wall, ties keeping the
  layers' order; their `TileType`s merge — strictest state
  (Solid > Obstructed > Free), an edge blocked on either side stays blocked.
- A tile with an authored Blocked south edge facing a hexagon with no tile
  mints an **empty tile** there (`mint_empty_tiles` in `parse.rs`): a `Tile`
  with `TileState::Free`, no `Tile Sprite` children, carrying the mirrored
  blocked edge on its north side (`TileEdges::owner` gives the owner position
  and direction). Solid-derived edges mint nothing (Solid counts as
  all-blocked, but no legal move's governing edge touches a solid tile), and
  when the neighbor exists `tile_edges` already merges both sides — the mint
  only fills missing owners, so every blocked edge is stored by some tile.
  Empty tiles are otherwise normal tiles: registered in `HexStorage`,
  replaced on hot reload. Movement (`can_traverse`) reads the shared edge at
  the **highest** of the two tiles' z layers (`Tiling.md` §Character).
- Tile classes are `jms::plugins::tiling::TileType` (or none = all defaults):
  `state` defaults to Solid, the six edges to Free. A `state`/edge property is
  the exported enum's class with a `:variant` member; Tiled omits the member
  when it is the enum's default (Free).
- Point objects on object layers become entities with the object's `Name` and
  a `GamePos`: `point_game_pos` maps the raw pixel from the origin tile's
  center, and x must be an exact multiple of 8 px and y of 5 px (centers
  *and* vertices; no even-y rule). The owning layer's z supplies the z of the
  `GamePos`; its `offsety` is only that rise. An off-lattice point, a non-point
  shape, or a sized object fails the load.
- Everything the map spawns directly (layers, tiles, objects) carries
  `MapSpawned`, so a hot reload replaces map entities without touching what the
  game spawned itself (the player). Sprites die with their tile.

### Object classes → components (the Tiled→game flow)

A point whose Tiled class is a component's **type path** spawns with that
component on top of the plain marker bundle (`Name`, `GamePos`, `MapSpawned`):

- The class is looked up by type path in `AppTypeRegistry`; its
  `ReflectDefault` value is inserted through `ReflectComponent::insert`
  (`InsertClassComponent` command), which also inserts the components it
  `#[require]`s — e.g. `PlayerSpawn` brings its `GamePos`.
- Types named this way must be **unconditionally reflected and registered**
  (see the `jms-type` skill). An unregistered class warns "not a registered
  component" and the object stays a plain point — the symptom in release
  builds of a type left dev-only.
- The player (`plugins/entity.rs`) spawns on the map's first `PlayerSpawn`
  entity; the marker stays on the map so the spawn point can be found again
  (respawns).

**Expanding the flow**: define the component with `reflect_component!`,
register it in `register_reflected`'s unconditional section, then set the
object's class in Tiled to the component's type path. Only point objects are
supported; any other shape fails the map's load.

## Export (`plugins/dev/tiled_types_export.rs`, dev-only)

`cargo run -- --export-tiled-properties [path]` (see `src/cli.rs`) writes the
registered types as Tiled custom property types (custom classes/enum types)
in Tiled's JSON format, importable through Tiled's Custom Types Editor. The
export reflects types only — no plugins run, no display needed. Output
defaults to `tiled_properties.json` in the working directory; the flag's
value overrides (relative or absolute, parents created).

Selection is two filter stages, nothing hardcoded per type:

- `TYPE_FILTERS` — type-path regexes picking the export **candidates**
  (registered components, resources, bundles).
- `USE_AS_FILTERS` — one regex list per Tiled "use as" context (`property`,
  `map`, `layer`, `object`, `tile`, `tileset`, `wangcolor`, `wangset`,
  `project`). A candidate is exported with **every matching context**, and
  matching none means it is not exported at all. All filters are empty by
  default, so nothing exports until configured — e.g.
  `(UseAs::Property, &[r"^jms::"])` exports every game type as a property.

A candidate's export carries its non-primitive field types along
(structs, enums, lists, arrays, maps, sets, tuples, dependencies first);
a type whose field type has no Tiled counterpart is skipped, and the types
depending on it are skipped with it.

Format details that matter (verified against Tiled's `propertytype.cpp`):

- Every class is emitted with a non-empty `useAs`. Types referenced as
  members of another exported type always include `"property"`, because
  Tiled resolves member references only among types usable as properties;
  with none, Tiled silently degrades the member. This applies to enum
  variant classes (`Type:::VariantClass`) and map item classes
  (`Type:::MapItem`) too.
- Tiled enums (`type: "enum"`) never serialize `useAs` at all.
- An enum exports as three entries: a `:::Variant` enum holding the Rust
  variant names, one class per fieldful variant, and a root class with a
  `:variant` member (defaulting to the `#[default]` variant) plus one class
  member per variant. Members carry defaults from `ReflectDefault`.
- Selection is computed as a union pass before generation, so a type that is
  both a top-level pick and another type's member gets the union of contexts.

**Expanding the export**: extend the regex lists — the exported set follows
the registry, which follows `register_reflected` (see the `jms-type` skill;
dev-only types only export from dev builds).

## Pitfalls

- Class strings are matched exactly against type paths: a typo in Tiled
  warns and stays a plain point.
- A type renamed in Rust invalidates its class strings in every map —
  exported JSONs keep the old names until re-exported and re-imported.
- Point positions are exact-lattice: an object 1 px off a multiple of 8/5 px
  fails the whole map's load, naming the object.
- A layer or tile class that is neither the plugin's own nor empty fails the
  load (object classes are the exception: anything unregistered there just
  warns).
- Every tileset tile is read before the layers (`Tiled Editor.md` §Tile
  Layer), so the class, member-class and render-category rules hold for a
  tileset tile no layer uses yet.
- A free tileset tile blocking edges on both its north and its south side fits
  no render category and fails the map (`TileType::category`).
- A blocked edge at the lower layer never blocks a cross-layer step: the
  governing edge is the one at the highest of the two layers. Author fences
  and cliff lips that should stop a step up or down on the **higher** layer.
- Export ids are generated per run; re-exporting and re-importing into Tiled
  replaces types by name, not id.
- Do not import/export `Handle<Image>`-like types by value in maps: they map
  to `file` properties with no meaningful default.

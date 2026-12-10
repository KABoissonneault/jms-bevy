---
name: jms-tiled
description: Reference for the Tiled integration — map import conventions (hexagonal staggered layout, layer offsets as z layers, point snapping, object classes spawning components) and the dev export of custom property types (regex filters, use-as contexts, the Tiled JSON format). Use when expanding or debugging Tiled import or export, adding new object classes, or authoring maps for the game.
---

# JMS Tiled integration

Maps are authored in Tiled, imported into the game as entities, and the game's
reflected types are exported back for Tiled's Custom Types Editor. Class
strings are **full Rust type paths** (e.g.
`jms::components::entity::PlayerSpawn`) — that exactness is what the whole
flow keys on, in both directions.

Authoritative sources: `src/third_party/tiled.rs` (map loading),
`src/plugins/tiling.rs` (import: tiles, points, object classes),
`src/plugins/entity.rs` (player spawn),
`src/plugins/dev/tiled_types_export.rs`
(type export), `src/cli.rs` (`--export-tiled-properties`), and the
`jms-type` skill (which types reflect and register in which builds). Design
authority: `doc/vault/jms/Tech Design/Tiling.md`.

## Map layout (loader constraints)

Maps must be "Hexagonal (Staggered)", stagger axis x, odd stagger index, and
finite; anything else fails to load (`third_party/tiled.rs`). External
tilesets resolve through the asset server and each tileset needs a single
image.

## Import conventions (`plugins/tiling.rs`)

Tiled has no elevation and its y points down; the game bridges both:

- A Tiled tile `(x, y)` is a map-file index; `tile_grid_pos` converts it to a
  `GridPos` before anything else. Rows are flipped (Tiled's first row is the
  top of the map on screen), and the map is offset so its middle tile is
  GamePos (0, 0, 0). When the middle falls between two tiles (even
  width/height), the **left column / bottom row** is the origin. The column
  origin stays on an even column — an odd shift flips the stagger against
  Tiled and shears the map — so odd widths center one column left.
- Tiled has no elevation: a layer's `offsety` stands in for the z layer, in
  whole steps of `HEX_Z_HEIGHT_OFFSET_PX` (11 px; `-11` px = z `+1`, since
  negative is up on screen). Layers with other offsets are skipped with a
  warning, as are layers with an `offsetx`.
- Tile layers spawn one `Tile` entity each; their tilesets are sliced into
  atlas layouts, and each tile keeps its `TileIndex`.
- Point objects on object layers become entities with the object's `Name` and
  a `GamePos`: `point_game_pos` snaps the raw pixel to a tile center within
  1 px (`POINT_SNAP_PX`) using the same center lattice as tiles, and the
  layer's `offsety` supplies the z. Off-lattice points are skipped with a
  warning.
- Image and group layers, and objects of other shapes, are ignored.
- Everything spawned from the map carries `MapSpawned`, so a hot reload
  replaces map entities without touching what the game spawned itself (the
  player).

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
supported today; other shapes are ignored with a warning.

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
- Point snapping is exact-lattice: an object 2 px off a hex center silently
  (well, with a warning) does not spawn.
- Export ids are generated per run; re-exporting and re-importing into Tiled
  replaces types by name, not id.
- Do not import/export `Handle<Image>`-like types by value in maps: they map
  to `file` properties with no meaningful default.

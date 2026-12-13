See the [[Tiling]] page for how tiles are used in the game.

The Tiled editor gives us map data that can be easily converted to our design. This section will describe how to handle TMX and TSX data for this game.

Unspecified fields must be ignored, unless necessary for reading the file (ex: compression level). Specified fields may have requirements that should fail map load.

Tiled structures support a "class" field and "properties" fields. How this is handled is unique to each case for each type of structure, and will evolve over time. See the Class and Properties sections below.

Much of the data below is only needed at load time and does not need to be stored on the tiles or any other metadata. Only the data queried in gameplay or that can change dynamically needs to be put on components or resources.
# TMX

Used when loading a map. The reference comes from: https://doc.mapeditor.org/en/stable/reference/tmx-map-format/
## Map
- version: must be "1.10" or less
- orientation: must be "hexagonal"
- width and height: used to determine the center tile of the map. Grid/Game origin will be relative to a tile near map center, using the nearest non-staggered column and the nearest row to center
- tilewidth / tileheight: distance "W" and "H" in pixels, corresponds to 4x. Must be a multiple of 4. Affects the mapping of GamePos to Transform, should probably be stored on a resource.
- hexsidelength: Must be half of tilewidth
- staggeraxis: Must be "x" (flat-top)
- staggerindex: Determines whether even or odd columns are staggered. Changes the origin calculation (see width and height)
- backgroundcolor: The game should render this color on the background camera when loading this map
- infinite: Whether data is stored in chunks or not. Not supported for now.
The map will contain one or multiple tilesets, either external or embedded. The map will then contain layers, or groups of layers.
## Tileset

The tileset description found in the map will have the firstgid field and either a source to an external tileset, or the rest of the fields specified here.

A tileset is either a single atlas which is separated into tiles based on this tileset's tilewidth and tileheights, or a collection of images. In the first case, the tileset has a single image element, otherwise each tile element will have its own image. For now, collection tilesets will be unsupported - the tileset must have a single image element.

- firstgid: Determines the start of the range of tile indices covered by this tileset. The first tileset has a tile gid of 1 (0 means no tiles)
- source: Path to external tileset (TSX)
- tilewidth / tileheight: Size of a tile image. Does not have to match the map's tilewidth / tileheight
- spacing: Unrendered gaps between tiles for atlas tilesets. 
- margin: Unrendered margins around the atlas image.
- tilecount: number of tiles in the tileset
- columns: number of columns in the tileset
- objectalignment: only used for tile objects on object layers. Not needed for now
- tilerendersize: Must be "tile"
- tileoffset (x, y): (Optional) Pixel offset to be applied to all tiles in this tileset, where +x is right and +y is down

### Tile

The tileset will have multiple tiles, with individual ids relative to this tileset.

- id: Local tile id within the tileset
- type: Class of the tile. Must be `jms::plugins::tiling::TileType` or unspecified, in which case it has all the default properties of TileType
## Image
While Tiled supports embedded images, assume external images (with a source).

- source: Path to tileset image file
- trans: Not necessary, only implement if trivial in Bevy

## Tiled Layers

Tiled has its own notion of "layers", which don't correspond exactly to the game's z-layers. A Tiled layer's z coordinate is determined by its offsety: each +11 is -1 in the game's z-layers. When multiple Tiled layers are on the same z-layer (ie: have the same offsety), their properties combine to give a single full game tile. The order in which Tiled layers are found determines the render depth - for a given tile on a given z-layer, if we have multiple sprites on different layers, then the sprite that came from a previous Tiled layer must render on top. This depth offset must be smaller than the depth offset between rows: a sprite on row 1 from Layer B must draw below a sprite on row 0 from Layer A, despite Layer A coming first. Layers only determine order on the same tile.
### Group
Groups contain multiple layers or other groups. Their properties are combined with the properties of the contained groups/layers.
- offsetx: must be 0
- offsety: must be a multiple of 11 (including negative). Added to child layer's offsety
- opacity: transparency multiplier between 0 and 1. Multiplied to child layer's opacity
- visible: if 0, all the graphics of the child layers are hidden (ex: no Sprite component)
### Layer

A Layer containing Tiles. All Tileset elements are guaranteed to be parsed before reaching Layer elements.

- opacity: transparency multiplier between 0 and 1
- visible: if 0, all the graphics of the child layers are hidden (ex: no Sprite component)
- offsetx: must be 0
- offsety: must be a multiple of 11 (including negative). The full value determines the z-layer
#### Data

- encoding: "csv" or "base64"
- compression: Not supported. Must be missing or empty.

The data is an array of 32-bit integers representing tile gids and flip flags. The 4 MSBs are flip flags, the other 28 LSBs are gids. 
Bit 32 is horizontal flip, bit 31 is vertical flip, bit 30 is a 60 degrees clockwise rotation, bit 29 is a 120 degrees clockwise rotation. For now, the hex rotation bits are not supported (must all be set to 0).
### Object Group

Object Group is really an Object Layer. For now, assume all Objects have no rendering.

- class: used for Objects. See the Class section
- name: used for Entity name.
- x / y: position relative to bottom-left of the map in pixels. Needs to be offset around grid center and converted to game position based on z-layer (11 pixel offset) 
- width / height: unsupported. Must be 0
- opacity: unsupported. Ignore.
- gid: unsupported. Ignore.
- visible: unsupported. Ignore.
- template: unsupported. Ignore.
Child elements ellipse, capsule, polygon, polyline, and text are not supported, and must be reported as an error if present. Only point is supported.
## Class

### Object

If an Object has a class corresponding to a Component, the Object denotes an Entity spawned with the specified component. For example, an Object of type jms::components::PlayerSpawn would spawn an entity with that Component, and all the other components that are required by it.

### Tile

Handled by the Tiling plugin. Its TileType class contains properties shared by all tiles using the associated tile id.

Given that the same game tile may have Tiled tiles from multiple Tiled layers, these properties will have to combine in some way.

- state: the default TileState of the tile. The strictest TileState wins: Blocked > Free
- north_west / north / north_east / south_west / south / south_east: the default EdgeState of the associated edge. The strictest EdgeState wins: Blocked > Free

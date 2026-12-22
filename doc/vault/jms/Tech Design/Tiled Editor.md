See the [[Tiling]] page for how tiles are used in the game.

The Tiled editor gives us map data that can be easily converted to our design. This section will describe how to handle TMX and TSX data for this game.

As a global rule for this document, unspecified fields in structures and unspecified structures must be ignored, unless necessary for reading the file. Specified fields may have requirements that must fail map load.

Tiled structures support a "type" (aka Class) field. How this is handled is unique to each case for each type of structure, and will evolve over time. See the Class section below.

Much of the data below is only needed at load time and does not need to be stored on the tiles or any other metadata. Only the data queried in gameplay or that can change dynamically needs to be put on components or resources.

The origin of Tiled coordinates are from the top-left (+X right, +Y down), but the game is +Y up. So "Tiled row 1" is below "Tiled row 0" on the y axis, while "Game row 1" is above "Game row 0".
# TMX

Used when loading a map. The reference comes from: https://doc.mapeditor.org/en/stable/reference/tmx-map-format/
## Map

- version: must be "1.11"
- orientation: must be "hexagonal"
- width and height: used to determine the origin tile of the map. 
- tilewidth: must be 32
- tileheight: must be 20. 
- hexsidelength: must be 16
- staggeraxis: Must be "x" (flat-top)
- staggerindex: Must be "odd".
- backgroundcolor: The game should render this color on the background camera when loading this map
- infinite: Whether data is stored in chunks or not. Not supported for now.

Grid/Game origin will be relative to a tile near map center. The origin column must be non-staggered. When multiple options are valid, pick the column on the left, and the row on the bottom.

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
- tileoffset (x, y): (Optional) Pixel offset to be applied to all tiles in this tileset, where +x is right and +y is down.

### Tile

The tileset will have multiple tiles, with individual ids relative to this tileset.

- id: Local tile id within the tileset
- type: Class of the tile. Must be `jms::plugins::tiling::TileType` or unspecified, in which case it has all the default properties of TileType
## Image

While Tiled supports embedded images, assume external images (with a source).

- source: Path to tileset image file
- trans: Not necessary, only implement if trivial in Bevy

## Tiled Layers

Tiled has its own notion of "layers", which don't correspond exactly to the game's z-layers. A Tiled layer's game z coordinate is determined by its LayerType data (see below). All Tiled layers with the same "z" coordinate (see LayerType) will end up under the same Tile Layer entity. 

For offsety properties, remember that +Y is down in Tiled's data, but +Y is up in our Bevy Transform, and these offsets need to be inverted.

Properties for all Layers:
- type: must be `jms::plugins::tiling::LayerType` or unspecified, in which case it has all the default properties of LayerType
- opacity: Ignored, used for Editor only.
- visible: Ignored, used for Editor only.
### Group Layer

Groups contain multiple layers or other groups. Their properties are combined with the properties of the contained groups/layers.

- offsetx: must be 0.
- offsety: vertical pixel offset for the entire layer and its children. Must be -11 times the local z value of this layer.
### Tile Layer

A Layer containing Tiles. All Tileset elements are guaranteed to be parsed before reaching Layer elements.

When multiple Tiled tile layers on the same z-layer provide the same tile location, their properties combine to give a single full game Tile entity. The Tile entity in game will have multiple child Tile Sprite entities for each layer providing the same tile. See the TileType for how properties combine, and how to order sprites.

- offsetx: must be 0.
- offsety: vertical pixel offset for the entire layer. Must be -11 times the local z value of this layer.
#### Data

- encoding: "csv" or "base64"
- compression: if encoding is "base64", "gzip" or "zlib" are supported, and the data must be decompressed using the appropriate tool

The data is an array of 32-bit integers representing tile gids and flip flags. The 4 MSBs are flip flags, the other 28 LSBs are gids. 
Bit 32 is horizontal flip, bit 31 is vertical flip, bit 30 is a 60 degrees clockwise rotation, bit 29 is a 120 degrees clockwise rotation. For now, the hex rotation bits are not supported (must all be set to 0).
### Object Group

Object Group is really an Object Layer. For now, assume all Objects have no rendering.

- offsetx: must be 0.
- offsety: vertical pixel offset for the entire layer. Must be -11 times the local z value of this layer.
#### Object

- class: used for Objects. See the Class section
- name: used for Entity name.
- x: position relative to left edge of the layer in pixels. Value must be a multiple of 8.
- y: position relative to the top edge of the layer in pixels. Value must be a multiple of 5.
- width / height: unsupported. Must be 0
- gid: unsupported. Ignore.
- visible: ignore, editor only.
- template: unsupported. Ignore.
- rotation: unsupported. Ignore.

The x and y position will be used to give the spawned entity a GamePos (no Transform needed). The calculated origin tile of the map will need to be taken into account. The global offsety of the owning Object Group should have no effect on this calculation, as the offsety is defined to only represent the Game z's vertical displacement, it does not change the xy of GamePos.

Child elements ellipse, capsule, polygon, polyline, and text are not supported, and must be reported as an error if present. Only point is supported.
## Class

### Object

If an Object has a class corresponding to a Component, the Object denotes an Entity spawned with the specified component. For example, an Object of type jms::components::PlayerSpawn would spawn an entity with that Component, and all the other components that are required by it.

### LayerType

Handled by the Tiling plugin. Its LayerType class contains properties that apply to the entire layer and its potential child layers.

Layers can be nested under Group Layers, and these properties will have to combine in some way. 

- z: game z-layer. Inherited additively from parent Tiled layers. Defaults to 0.

### TileType

Handled by the Tiling plugin. Its TileType class contains properties shared by all tiles using the associated tile id.

Given that the same game tile may have Tiled tiles from multiple Tiled layers, these properties will have to combine in some way. For edges, EdgeState will be combined with the neighbor.

- state: the default TileState of the tile. When combined, the strictest TileState wins: Solid > Obstructed > Free. If unspecified, defaults to Solid.
- north_west / north / north_east / south_west / south / south_east: the default EdgeState of the associated edge. When combined, the strictest EdgeState wins: Blocked > Free. When unspecified, defaults to Free. For Solid tiles, treat as Blocked regardless of what's specified or not.
#### Category

To simplify some operations and diagnose questionable data, we should be able to put all the tiles in a tileset in one of the following categories. Tiles with properties that fit none of the categories must be diagnosed as an error, and fail map load.

Obstacle
- Condition: the tile has a tile state other than Free

North wall
- Condition: the tile is Free and has free edges on all three south edges, but one or multiple north edges are blocked
- Effect: the sprite of the tile must be drawn behind overlapping entities on the same tile (ie: negative z offset)

South wall
- Condition: the tile is Free and has free edges on all three north edges, but one or multiple south edges are blocked
- Effect: the sprite of the tile must be drawn above overlapping entities on the same tile (ie: positive z offset)

Decoration
- Condition: the tile is Free and all six edges are free
- Effect: the sprite of the tile must be drawn above the north wall, but below overlapping entities (ie: small negative z offset)

In short, rendering order: North wall < Decoration < Overlapping Entity < South Wall. Obstacles will not overlap with anything else on the same tile position, and do not need to be offset.

For now, assume overlapping entities' sprites have a z offset of 0. Therefore, any z offset will work as long as north wall < decoration < 0, and south wall > 0.
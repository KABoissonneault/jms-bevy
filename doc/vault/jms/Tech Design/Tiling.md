[[JMS]] is a tile-based game: [[entities]] are sometimes aligned relative to tiles in a grid, at specific coordinates. In this case, the tiles are hexagons.

For this document, sqrt3 means the square root of 3.
## Properties

- Flat top: edges are at north-west, north, north-east, south-west, south, south-east. Vertices are west, north-north-west, north-north-east, east, south-south-east, and south-south-west
- Hexes centers are separated by an arbitrary center-to-center distance D. This makes each hexagon D tall and 2D/sqrt3 wide
- The world is 3d, and we have one hex grid each xy plane
- Game coordinates are in (x,y,z), where z represents the game layer, and (x,y) represents the horizontal and vertical position on that grid. (x,y) are in quarter-hex width and quarter-hex height.
	- When talking about a single xy plane, "horizontal" and "vertical" correspond to the x and y axis of the grid
	- When talking about the game space generally, the axes are the lateral axis (x), longitudinal axis (y), and the vertical axis (z). Horizontal means along the lateral/longitudinal plane.
- Hexes may additionally be referred by "grid coordinates". For an arbitrary origin tile, we can either have "offset coordinates" (±columns, ±rows), or "doubled coordinates" (±columns, ±2 rows) where odd columns remove 1 "double row", making it simpler to navigate a grid as a 2d space

## Formulas

- D: distance to neighbor (arbitrary unit of distance, but roughly as wide as a person)
- H: height of the whole hexagon (flat-to-flat) = D
- W: width of the whole hexagon (point-to-point) = `2D/sqrt3`
- dx: smallest x delta = W/4 = `D/(2sqrt3)`
- dy: smallest y delta = H/4 = D/4 = `(sqrt3dx)/2`
- Neighbor hexes at:
	- (0, H), (3W/4,H/2), (3W/4,-H/2), (0, -H), (-3W/4,-H/2), (-3W/4, H/2)
	- (0, D), (3D/2sqrt3, D/2), (3D/2sqrt3,-D/2), (0, -D), (-3D/2sqrt3,-D/2), (-3D/2sqrt3, D/2)
	- (0, 4dy), (3dx, 2dy), (3dx, -2dy), (0, -4dy), (-3dx, -2dy), (-3dx, 2dy)
- S: distance from hex center to vertex = `W/2` = `D/sqrt3`
- Vertices relative to center: 
	- (-W/4, H/2), (W/4, H/2), (W/2, 0), (W/4, -H/2), (-W/4, -H/2), (-W/2, 0)
	- (-S/2, sqrt3S/2), (S/2, sqrt3S/2), (S, 0), (S/2, -sqrt3S/2), (-S/2, -sqrt3S/2), (-S, 0)
	- (-D/2sqrt3, D/2), (D/2sqrt3, D/2), (D/sqrt3, 0), (D/2sqrt3, -D/2), (-D/sqrt3, -D/2), (-D/sqrt3, 0)
	- (-dx, 2dy), (dx, 2dy), (2dx, 0), (dx, -2dy), (-dx, -2dy), (-2dx, 0)
## Details

The game position of [[Entities]] are either aligned to the center of a hexagon, or to the vertices connecting the hexagons. This means the coordinates of all entities can be represented in quarters of hex widths, and halves of hex heights. For consistency, the (x,y) coordinates of an entity will represent its position in quarter widths and quarter heights from the world origin. All vertices and all hexagon centers will be aligned with an even y.

The distance between vertical layers is S, or `D/sqrt3`.

## Entities

### Tile Layer

Entity grouping all the tiles on a given z-layer

Components: 
- Transform: Layer-wide transform offset

Children: Tile, Map Object
### Tile

Parent: Tile Layer
Children: Child Sprite (0 to N)

Components:
- Tile: Tag marking a Tile entity
- GridPos: Assigned position at load time. Identifies the grid coordinates and the z-layer.
- Transform: Updated relative to GridPos at load time

### Tile Sprite

Parent: Tile

Components:
- Sprite: Graphic matching the tile index it was loaded from
- Transform: Relative z offset for sprite ordering

### Map Object

Miscellaneous entities created by the loaded map. They are placed under the appropriate Tile Layer. These are not identified in any particular way, other than their lack of a Tile component.

Parent: Tile Layer

Components:
- GamePos: Assigned position. Identifies the game coordinates and the z-layer

## Components

### GamePos

Fields: x, y, z

Game position, in "quarter-hex" coordinates relative to origin. 

### GridPos

Fields: column, doublerow, layer

Tile position in the grid, relative to origin. Stores "doubled coordinates", where going down a row increases doublerow by two, and staggered columns decrease doublerow by one.
### Tile

Required components: GridPos

Tag component found on every tile. 

### TileState

Values: Solid, Obstructed, Free (default) 

If missing, assume Free. Used for movement and other collision operations.
## Rendering

Much of the rendering of tiles is driven by [[Tiled Editor]] data. For pixel distances and other tile properties, see that page.

Viewed from the top, a 32 pixel wide hex would normally be about 27.7 pixels tall (sqrt3W/2). The vertical gameplay elements would not be visible.

With a 45 degree projection, the height becomes 19.6 pixels (27.7cos(45 deg)). The vertical elements that are one z-layer tall would be 11.3 pixels tall (16sin(45)).

To simplify, those hexagons would 32x20 pixels, with an 11 pixel offset between layers. Neighboring tiles would be found at (-24, +10), (0, +20), (24, +10), (24, -10), (0, -20), and (-24, -10) pixels. 

This means that with this tile size, every dx coordinate would be a delta of 8 pixels, and every dy coordinate a delta of 5 pixels. 

A hexagon graphic may be 32x32 to include a foundation, which would overlap with a potential hex below it. For this reason, the top rows must be rendered before the bottom ones. Some other logical layering may occur within a given z-layer, if multiple elements are found on the same hex.

Elements on different z-layers will always be strictly above or below other layers.

## Collision

When a grid position is filled with a solid tile, its position is considered "blocked". A non-solid "free" tile may also be surrounded by solid edges, making them also "blocked" in their own way.

A blocked tile prevents other entities such as characters from occupying the same space. Blocked edges prevent traversal between two free tiles.

In short, a tile may have one of the following states:
- Solid: tile is blocked (cannot be occupied or overlapped). Can be stood on
- Obstructed: tile is blocked (cannot be occupied or overlapped). Cannot be stood on 
- Free: tile can be occupied or overlapped

Edges can be one of the following states:
- Blocked: cannot be traversed
- Free: can be traversed

A solid tile counts as having all its six edges blocked.

### Character

A character will generally occupy the space of one or multiple tiles. By default to occupy a space, the character needs:
- tile must be free
- tile on the z-layer above must be free
- tile below must be solid
Most systems should try to check whether the destination can be occupied before placing a character there.

A tile occupied by a character counts as blocked for others.

To move from one tile to another, a few conditions must be met:
- the z distance between the tiles cannot be greater than 1
- the edge between both tiles must be free. If the tiles are not on the same z, the edge on the highest layer must be free.
- the character must be able to occupy the destination

Characters always live in a projection where there are 32 horizontal pixels between columns, 20 vertical pixels between rows, and 11 vertical pixels between z layers. This corresponds to 8 pixels per dx and 5 pixels per dy in GamePos.
## References
https://www.redblobgames.com/grids/hexagons/
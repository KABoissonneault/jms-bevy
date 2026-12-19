This document describes the composition of the full scene, which will be rendered into the viewport based on the camera.

## Render Layers

### Background

All background elements render behind all the other layers. This has a Clear Color which serves as the default color when nothing else is rendered over a pixel. This may also have other details based on scene design.

### Game

The default render layer. Most of the elements will be rendered there.

The game field consists of grids of [[Tiling|hex tiles]] stacked along a z axis. Each xy position in the grid contains a tile entities and/or some occupying character entities. From the camera's perspective is a diametric projection (usually called 'isometric' in video games). The game's +x axis goes to the right of the screen, and both the +y and the +z axis go up on the screen, at different rates. Entities may overlap on the screen, and we need some rules to reliably tell which ones should be drawn on top of the other. This is determined by a depth value assign to each entity, which gives an ordering to 



### Overlay

The overlay render layer for non-game elements that draw over everything else. These present information to the player without interacting with the game directly.

## Implementation notes

bevy_ui already renders UI on top of everything else, it probably will not need its own RenderLayers or camera.
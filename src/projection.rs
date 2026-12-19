#![allow(unused)]

use crate::prelude::*;
use bevy::prelude::*;

/// Pixel length of one HexCoord dx
pub const DX_PX: u32 = 8;
/// Pixel length of one HexCoord dy
pub const DY_PX: u32 = 5;

/// Horizontal pixel length of one hex tile.
pub const HEX_WIDTH_PX: u32 = 4 * DX_PX;
/// Vertical pixel length of one hex tile.
pub const HEX_HEIGHT_PX: u32 = 4 * DY_PX;
/// Vertical pixel offset for one z-layer
pub const HEX_Z_HEIGHT_OFFSET_PX: u32 = 11;

/// Pixel position of this coordinate in Bevy world space, with x
/// increasing to the right, y increasing upward (matching the
/// convention of `Transform`), and each z layer rising
/// [`HEX_Z_OFFSET_PX`] pixels.
pub fn pixel_delta(coord: GamePos) -> Vec2 {
    Vec2::new(
        DX_PX as f32 * coord.x as f32,
        DY_PX as f32 * coord.y as f32 + HEX_Z_HEIGHT_OFFSET_PX as f32 * coord.z as f32,
    )
}

/// How much GamePos z affects render depth
pub(crate) const GAME_Y_DEPTH: f32 = -std::f32::consts::SQRT_2;
/// How much GamePos y affects render depth
pub(crate) const GAME_Z_DEPTH: f32 = 4.0 * std::f32::consts::SQRT_2;

pub fn get_coord_depth(coord: GamePos) -> f32 {
    GAME_Z_DEPTH * coord.z as f32 + GAME_Y_DEPTH * coord.y as f32
}

#[test]
fn pixel_pos_scales_by_pixel_units() {
    assert_eq!(pixel_delta(GamePos::new(0, 0, 0)), Vec2::ZERO);
    assert_eq!(
        pixel_delta(GamePos::new(1, 0, 0)),
        Vec2::new(DX_PX as f32, 0.0)
    );
    assert_eq!(
        pixel_delta(GamePos::new(4, 0, 0)),
        Vec2::new(HEX_WIDTH_PX as f32, 0.0)
    );
    assert_eq!(
        pixel_delta(GamePos::new(0, 4, 0)),
        Vec2::new(0.0, HEX_HEIGHT_PX as f32)
    );
    assert_eq!(
        pixel_delta(GamePos::new(0, 0, 1)),
        Vec2::new(0.0, HEX_Z_HEIGHT_OFFSET_PX as f32)
    );
}

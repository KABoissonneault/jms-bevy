#![allow(unused)]

use crate::prelude::*;
use bevy::prelude::*;

/// Tile on the hex grid
#[derive(Component, Default)]
#[require(GridPos, TileState)]
#[cfg_attr(feature = "inspector", derive(Reflect), reflect(Component, Default))]
pub struct Tile;

/// Occupation state of a whole tile (`Tiling.md` §Collision)
#[derive(Component, Debug, Clone, Copy, Default, PartialEq, Eq)]
#[cfg_attr(feature = "inspector", derive(Reflect), reflect(Component, Default))]
pub enum TileState {
    /// The tile is blocked (cannot be occupied or overlapped). Can be stood on.
    Solid,
    /// The tile is blocked (cannot be occupied or overlapped). Cannot be stood on.
    Obstructed,
    /// The tile is not blocked (can be occupied or overlapped). Nothing to stand on.
    #[default]
    Free,
}

// The state of an individual edge
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
#[cfg_attr(feature = "inspector", derive(Reflect), reflect(Default))]
pub enum EdgeState {
    /// The edge cannot be traversed.
    Blocked,
    /// The tile can be occupied or overlapped.
    #[default]
    Free,
}

/// The traversal flags of a tile's three northern edges.
/// Each tile owns only its northern edges: the three southern
/// ones are the northern copies of its southern neighbors, so every shared
/// edge is stored exactly once and dual-write drift is impossible.

#[derive(Component, Debug, Clone, Copy, Default, PartialEq, Eq)]
#[cfg_attr(feature = "inspector", derive(Reflect), reflect(Component, Default))]
pub struct TileEdges {
    /// The shared edge with the NorthWest neighbor.
    pub north_west: EdgeState,
    /// The shared edge with the North neighbor.
    pub north: EdgeState,
    /// The shared edge with the NorthEast neighbor.
    pub north_east: EdgeState,
}

impl TileEdges {
    /// Every owned edge free — also the default.
    pub const FREE: Self = Self {
        north_west: EdgeState::Free,
        north: EdgeState::Free,
        north_east: EdgeState::Free,
    };

    /// Every owned edge blocked, ex: surrounding a solid obstacle.
    pub const BLOCKED: Self = Self {
        north_west: EdgeState::Blocked,
        north: EdgeState::Blocked,
        north_east: EdgeState::Blocked,
    };

    /// The flag this component holds for `direction` — one of its three
    /// northern edges. `None` for the southern directions, whose flags
    /// belong to the southern neighbors' copies.
    pub const fn owned(self, direction: Direction) -> Option<EdgeState> {
        match direction {
            Direction::NorthWest => Some(self.north_west),
            Direction::North => Some(self.north),
            Direction::NorthEast => Some(self.north_east),
            Direction::SouthWest | Direction::South | Direction::SouthEast => None,
        }
    }

    /// Which tile owns the shared edge of the tile at `pos` toward
    /// `direction`, paired with that edge's direction as seen from the
    /// owner: the tile itself for its northern edges, and otherwise its
    /// southern neighbor holding the opposite northern copy. `None` only
    /// for non-canonical positions, which have no neighbors — canonical
    /// ones always do, on the unbounded lattice.
    pub const fn owner(pos: GridPos, direction: Direction) -> (GridPos, Direction) {
        match direction {
            Direction::NorthWest | Direction::North | Direction::NorthEast => (pos, direction),
            Direction::SouthWest | Direction::South | Direction::SouthEast => {
                (pos.neighbor(direction), direction.opposite())
            }
        }
    }
}

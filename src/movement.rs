//! Movement rules over the hex map, and the `MoveEntity` command every
//! step goes through.
//!
//! Characters occupy the free space above the floor they stand on
//! (`Tiling.md` §Character), so [`can_be_occupied`] demands a solid floor
//! one layer below and open air — no tile, or a [`TileState::Free`] one —
//! at the position itself and in the headroom layer above. [`step_landing`]
//! layers the walking geometry on top: a step lands in the space above the
//! destination xy's floor, which may sit one z layer below or above the
//! current one. [`MoveEntity`] validates through [`can_walk`] and, only on
//! success, writes the new [`GamePos`] — the source of truth. `Tiling.md`
//! §Collision's blocked edges are not checked yet: [`TileEdges`] are
//! imported but no movement code reads them.

use crate::prelude::*;
use bevy::prelude::*;

/// Returns whether the space at `pos` can be occupied or overlapped: the
/// tile there, if any, must be [`TileState::Free`] — where no tile exists,
/// the air is free (`Tiling.md` §Collision: blocked tiles cannot be
/// occupied).
pub fn can_enter(storage: &HexStorage, pos: GridPos, tile_states: &Query<&TileState>) -> bool {
    storage.tile_at(pos).is_none_or(|tile| {
        tile_states
            .get(tile)
            .is_ok_and(|&state| state == TileState::Free)
    })
}

/// Returns whether a character can occupy `pos` (`Tiling.md` §Character):
/// the tile below must be a solid floor to stand on, and the space at
/// `pos` and the headroom layer above it must both be free.
pub fn can_be_occupied(
    storage: &HexStorage,
    pos: GridPos,
    tile_states: &Query<&TileState>,
) -> bool {
    let floor_is_solid = storage
        .tile_at(pos.at_layer(pos.layer - 1))
        .is_some_and(|tile| {
            tile_states
                .get(tile)
                .is_ok_and(|&state| state == TileState::Solid)
        });
    floor_is_solid
        && can_enter(storage, pos, tile_states)
        && can_enter(storage, pos.at_layer(pos.layer + 1), tile_states)
}

/// The position an occupant stepping from `from` toward `direction` lands
/// on: the space above the destination xy's floor, one z layer at most
/// below or above the floor the occupant stands on (`Tiling.md`
/// §Character: the z distance between the tiles cannot be greater than 1).
/// `None` when no landing in that window can be occupied — a hole, a
/// wall, or a blocked headroom at the destination xy.
pub fn step_landing(
    storage: &HexStorage,
    from: GridPos,
    direction: Direction,
    tile_states: &Query<&TileState>,
) -> Option<GridPos> {
    let dest_xy = from.neighbor(direction);
    let floor = from.layer - 1;
    [floor, floor - 1, floor + 1]
        .into_iter()
        .map(|floor_layer| dest_xy.at_layer(floor_layer + 1))
        .find(|&landing| can_be_occupied(storage, landing, tile_states))
}

/// Whether a step from `from` toward `direction` is allowed, and where it
/// lands — the one place `Tiling.md` §Collision's move rule lives: the
/// destination must be occupiable, and the shared edge between the tiles
/// free. The edge rule has no reader yet: [`TileEdges`] are imported but
/// unchecked.
pub fn can_traverse(
    storage: &HexStorage,
    from: GridPos,
    direction: Direction,
    tile_states: &Query<&TileState>,
) -> Option<GridPos> {
    step_landing(storage, from, direction, tile_states)
}

/// Whether `for_entity` can walk a step from `from` toward `direction`,
/// and where it would land.
pub fn can_walk(
    storage: &HexStorage,
    from: GridPos,
    direction: Direction,
    tile_states: &Query<&TileState>,
) -> Option<GridPos> {
    can_traverse(storage, from, direction, tile_states)
}

/// Moves an entity one hex toward `direction`, landing in the space above
/// the destination xy's floor. All movement goes through this command: it
/// validates the step against [`can_walk`] — the movement rules' choke
/// point — and rejects it without any effect when the step is impossible.
#[derive(Debug)]
pub struct MoveEntity {
    pub entity: Entity,
    pub direction: Direction,
}

impl Command for MoveEntity {
    type Out = ();

    fn apply(self, world: &mut World) {
        let Some(&from) = world.get::<GamePos>(self.entity) else {
            info!("MoveEntity rejected: {} has no position", self.entity);
            return;
        };

        let Some(tile_pos) = from.to_grid() else {
            info!("MoveEntity rejected: {} was not on tile", self.entity);
            return;
        };

        // A read-only validation pass, then the single write of the source
        // of truth.
        let mut tile_state = world.query::<&TileState>();
        let storage = world.resource::<HexStorage>();
        let Some(landing) = can_walk(storage, tile_pos, self.direction, &tile_state.query(world))
        else {
            info!(
                "{} cannot step {:?} from {from:?}; move rejected",
                self.entity, self.direction
            );
            return;
        };
        let new_pos = GamePos::from(landing);
        world.entity_mut(self.entity).insert(new_pos);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A world with the storage observers and a floor plan of
    /// `(col, row, layer, state)` tiles.
    fn world_with_tiles(tiles: &[(i32, i32, i32, TileState)]) -> World {
        let mut world = World::new();
        world.insert_resource(HexStorage::default());
        world.add_observer(on_insert_tile);
        for &(col, row, layer, state) in tiles {
            world.spawn((GridPos::from_offset(col, row, layer), Tile, state));
        }
        world
    }

    /// Where a step from `from` toward `direction` lands in `world`.
    fn landing(world: &mut World, from: GridPos, direction: Direction) -> Option<GridPos> {
        let mut tile_states = world.query::<&TileState>();
        can_walk(
            world.resource::<HexStorage>(),
            from,
            direction,
            &tile_states.query(world),
        )
    }

    #[test]
    fn steps_land_in_the_space_above_the_destination_floor() {
        let mut world = world_with_tiles(&[(0, 0, 0, TileState::Solid), (1, 1, 0, TileState::Solid)]);
        // The occupant stands in the air above its floor.
        let from = GridPos::from_offset(0, 0, 1);
        assert_eq!(
            landing(&mut world, from, Direction::NorthEast),
            Some(GridPos::from_offset(1, 1, 1))
        );
    }

    #[test]
    fn steps_reach_one_layer_down_and_up() {
        // A hole to the north-east: its floor lies one layer below the
        // occupant's. A ledge to the north-west: one layer above.
        let mut world = world_with_tiles(&[
            (0, 0, 0, TileState::Solid),
            (1, 1, -1, TileState::Solid),
            (-1, 1, 1, TileState::Solid),
        ]);
        let from = GridPos::from_offset(0, 0, 1);
        assert_eq!(
            landing(&mut world, from, Direction::NorthEast),
            Some(GridPos::from_offset(1, 1, 0))
        );
        assert_eq!(
            landing(&mut world, from, Direction::NorthWest),
            Some(GridPos::from_offset(-1, 1, 2))
        );
    }

    #[test]
    fn blocked_destinations_reject_the_step() {
        let mut world = world_with_tiles(&[
            (0, 0, 0, TileState::Solid),
            // A wall standing on the destination floor.
            (1, 1, 0, TileState::Solid),
            (1, 1, 1, TileState::Obstructed),
            // A floor too low to stand on, under open air.
            (0, 1, 0, TileState::Free),
            // Open air with a blocked headroom layer.
            (1, -1, 0, TileState::Solid),
            (1, -1, 2, TileState::Obstructed),
            // And a bare hole to the south: no floor at all.
        ]);
        let from = GridPos::from_offset(0, 0, 1);
        assert_eq!(landing(&mut world, from, Direction::NorthEast), None);
        assert_eq!(landing(&mut world, from, Direction::North), None);
        assert_eq!(landing(&mut world, from, Direction::SouthEast), None);
        assert_eq!(landing(&mut world, from, Direction::South), None);
    }

    #[test]
    fn the_move_command_walks_and_rejects_in_place() {
        let mut world =
            world_with_tiles(&[(0, 0, 0, TileState::Solid), (1, 1, 0, TileState::Solid)]);
        let player = world
            .spawn(GamePos::from(GridPos::from_offset(0, 0, 1)))
            .id();

        MoveEntity {
            entity: player,
            direction: Direction::NorthEast,
        }
        .apply(&mut world);
        assert_eq!(
            world.get::<GamePos>(player),
            Some(&GamePos::from(GridPos::from_offset(1, 1, 1)))
        );

        // A step off the map has no effect.
        MoveEntity {
            entity: player,
            direction: Direction::North,
        }
        .apply(&mut world);
        assert_eq!(
            world.get::<GamePos>(player),
            Some(&GamePos::from(GridPos::from_offset(1, 1, 1)))
        );
    }
}

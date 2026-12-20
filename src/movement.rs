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
//! success, writes the new [`GamePos`] — the source of truth. [`can_traverse`]
//! also reads `Tiling.md` §Collision's blocked edges: the one the step crosses,
//! as the tile owning it stores it ([`TileEdges::owner`]).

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
/// destination must be occupiable, and the edge the step crosses free. A step
/// across z layers crosses two edges, one per layer, between the same two
/// hexagons; only the one on the higher of the two layers counts (`Tiling.md`
/// §Character). An edge is read from its owner tile's [`TileEdges`] — no tile
/// there, or none stored, and the edge is free (`Tile Edges.md`).
pub fn can_traverse(
    storage: &HexStorage,
    from: GridPos,
    direction: Direction,
    tile_states: &Query<&TileState>,
    tile_edges: &Query<&TileEdges>,
) -> Option<GridPos> {
    let landing = step_landing(storage, from, direction, tile_states)?;
    let check_z = from.layer.max(landing.layer);
    let (owner_pos, owner_dir) = TileEdges::owner(from.at_layer(check_z), direction);
    let edge_free = storage
        .tile_at(owner_pos)
        .and_then(|tile| tile_edges.get(tile).ok())
        .and_then(|edges| edges.owned(owner_dir))
        .is_none_or(|edge| edge == EdgeState::Free);
    edge_free.then_some(landing)
}

/// Whether `for_entity` can walk a step from `from` toward `direction`,
/// and where it would land.
pub fn can_walk(
    storage: &HexStorage,
    from: GridPos,
    direction: Direction,
    tile_states: &Query<&TileState>,
    tile_edges: &Query<&TileEdges>,
) -> Option<GridPos> {
    can_traverse(storage, from, direction, tile_states, tile_edges)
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
        let mut tile_edges = world.query::<&TileEdges>();
        let storage = world.resource::<HexStorage>();
        let Some(landing) = can_walk(
            storage,
            tile_pos,
            self.direction,
            &tile_state.query(world),
            &tile_edges.query(world),
        ) else {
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

    /// [`world_with_tiles`], with `TileEdges` on the `(col, row, layer, edges)`
    /// tiles of `edges`, which must be in `tiles`.
    fn world_with_edges(
        tiles: &[(i32, i32, i32, TileState)],
        edges: &[(i32, i32, i32, TileEdges)],
    ) -> World {
        let mut world = world_with_tiles(tiles);
        for &(col, row, layer, tile_edges) in edges {
            let pos = GridPos::from_offset(col, row, layer);
            let tile = world
                .resource::<HexStorage>()
                .tile_at(pos)
                .expect("edges on a tile that was not spawned");
            world.entity_mut(tile).insert(tile_edges);
        }
        world
    }

    /// Where a step from `from` toward `direction` lands in `world`.
    fn landing(world: &mut World, from: GridPos, direction: Direction) -> Option<GridPos> {
        let mut tile_states = world.query::<&TileState>();
        let mut tile_edges = world.query::<&TileEdges>();
        can_walk(
            world.resource::<HexStorage>(),
            from,
            direction,
            &tile_states.query(world),
            &tile_edges.query(world),
        )
    }

    #[test]
    fn steps_land_in_the_space_above_the_destination_floor() {
        let mut world =
            world_with_tiles(&[(0, 0, 0, TileState::Solid), (1, 1, 0, TileState::Solid)]);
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

    #[test]
    fn blocked_edges_reject_the_step() {
        // A fence tile north of the occupant, with its south edge blocked and
        // the gap south of it empty: the empty tile minted on the gap holds
        // that edge, as its own north one.
        let gap = GridPos::from_offset(0, 1, 1);
        let fence = GridPos::from_offset(0, 2, 1);
        let mut world = world_with_edges(
            &[
                (0, 1, 0, TileState::Solid),
                (0, 1, 1, TileState::Free),
                (0, 2, 0, TileState::Solid),
                (0, 2, 1, TileState::Free),
                (-1, 2, 0, TileState::Solid),
            ],
            &[(
                0,
                1,
                1,
                TileEdges {
                    north: EdgeState::Blocked,
                    ..TileEdges::FREE
                },
            )],
        );
        // Into the fence from the gap, and back out of it: the same edge,
        // read both ways.
        assert_eq!(landing(&mut world, gap, Direction::North), None);
        assert_eq!(landing(&mut world, fence, Direction::South), None);
        // Only that edge: the north-west one of the same tile stays open.
        assert_eq!(
            landing(&mut world, gap, Direction::NorthWest),
            Some(GridPos::from_offset(-1, 2, 1))
        );
    }

    #[test]
    fn stepping_down_reads_the_edge_at_the_occupants_layer() {
        // A step down to the north crosses two edges between the two
        // hexagons: one on the occupant's layer, one below, on its floor.
        let floors = [(0, 0, 0, TileState::Solid), (0, 1, -1, TileState::Solid)];
        let from = GridPos::from_offset(0, 0, 1);
        let down = Some(GridPos::from_offset(0, 1, 0));

        // As imported, a solid floor blocks all its edges. The lower edge is
        // blocked, and does not count: the higher one, in the air above the
        // floor, is free.
        let mut world = world_with_edges(&floors, &[(0, 0, 0, TileEdges::BLOCKED)]);
        assert_eq!(landing(&mut world, from, Direction::North), down);

        // The same edge blocked on the occupant's layer rejects the step.
        let mut world = world_with_edges(
            &[
                (0, 0, 0, TileState::Solid),
                (0, 0, 1, TileState::Free),
                (0, 1, -1, TileState::Solid),
            ],
            &[
                (0, 0, 0, TileEdges::BLOCKED),
                (
                    0,
                    0,
                    1,
                    TileEdges {
                        north: EdgeState::Blocked,
                        ..TileEdges::FREE
                    },
                ),
            ],
        );
        assert_eq!(landing(&mut world, from, Direction::North), None);
    }

    #[test]
    fn stepping_up_reads_the_edge_at_the_landings_layer() {
        // A step up to the north, onto a ledge: the higher of the two layers
        // is the landing's.
        let from = GridPos::from_offset(0, 0, 1);
        let up = Some(GridPos::from_offset(0, 1, 2));
        let north_blocked = TileEdges {
            north: EdgeState::Blocked,
            ..TileEdges::FREE
        };

        // Blocked on the lower layer, the occupant's own: left unread.
        let mut world = world_with_edges(
            &[
                (0, 0, 0, TileState::Solid),
                (0, 0, 1, TileState::Free),
                (0, 1, 1, TileState::Solid),
            ],
            &[(0, 0, 1, north_blocked)],
        );
        assert_eq!(landing(&mut world, from, Direction::North), up);

        // Blocked on the higher layer, where the empty tile carrying it sits
        // in the occupant's headroom: rejected.
        let mut world = world_with_edges(
            &[
                (0, 0, 0, TileState::Solid),
                (0, 0, 2, TileState::Free),
                (0, 1, 1, TileState::Solid),
            ],
            &[(0, 0, 2, north_blocked)],
        );
        assert_eq!(landing(&mut world, from, Direction::North), None);
    }

    #[test]
    fn edges_nobody_stores_are_free() {
        let from = GridPos::from_offset(0, 0, 1);
        let north = Some(GridPos::from_offset(0, 1, 1));

        // No tile at the owner position: the air is open.
        let mut world =
            world_with_tiles(&[(0, 0, 0, TileState::Solid), (0, 1, 0, TileState::Solid)]);
        assert_eq!(landing(&mut world, from, Direction::North), north);

        // A tile there that stores no edges: just as open.
        let mut world = world_with_tiles(&[
            (0, 0, 0, TileState::Solid),
            (0, 1, 0, TileState::Solid),
            (0, 0, 1, TileState::Free),
        ]);
        assert_eq!(landing(&mut world, from, Direction::North), north);
    }
}

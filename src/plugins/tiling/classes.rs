//! The two Tiled classes the plugin reads itself, and how the properties of
//! tiles sharing a hexagon combine.
//!
//! A Tiled class is the type path of a JMS type, matched exactly
//! (`Tiled Editor.md` §Class): [`LAYER_TYPE_PATH`] on layers and
//! [`TILE_TYPE_PATH`] on tileset tiles. Everything here is pure — reading Tiled
//! properties into these types, and merging them — so the walk in `parse.rs`
//! only decides where they apply.

use std::fmt::Debug;

use bevy::prelude::*;
use tiled::{Properties, PropertyValue};

use crate::prelude::*;

use super::{LAYER_TYPE_PATH, TILE_TYPE_PATH};

/// Tiled's name for the exported [`TileState`] enum, as found on a tile's
/// `state` property.
const TILE_STATE_TYPE_PATH: &str = "jms::components::tile::TileState";
/// Tiled's name for the exported [`EdgeState`] enum, as found on a tile's edge
/// properties.
const EDGE_STATE_TYPE_PATH: &str = "jms::components::tile::EdgeState";

/// The member holding the chosen variant of a class-typed enum property.
const VARIANT_MEMBER: &str = ":variant";

/// Type data used in Tiled layer data
///
/// Its reflected type path is pinned to the plugin's root, so that it stays
/// [`LAYER_TYPE_PATH`] whatever module the type lives in: Tiled data names
/// the class by it.
#[derive(Default, Debug, Clone, Copy, PartialEq)]
#[cfg_attr(
    feature = "tiled_export",
    derive(Reflect),
    reflect(Default),
    type_path = "jms::plugins::tiling"
)]
pub(crate) struct LayerType {
    pub z: i32,
}

impl LayerType {
    /// The layer type of the Tiled layer `name`: the default one for a layer
    /// with no class, and the layer's properties for one of class
    /// [`LAYER_TYPE_PATH`]. Any other class is an error: the game has no way to
    /// interpret it, and defaulting would hide the author's intent.
    pub(crate) fn parse(
        user_type: &str,
        properties: &Properties,
        name: &str,
    ) -> tiled::Result<Self> {
        let subject = format!("Tiled layer {name:?}");
        let classed = has_class(user_type, LAYER_TYPE_PATH, &subject)?;
        // A layer without the class has nothing to read its properties.
        warn_unknown_properties(properties, |property| classed && property == "z", &subject);
        if !classed {
            return Ok(Self::default());
        }
        let z = match properties.get("z") {
            Some(value) => layer_z_property(value, &subject)?,
            // "Defaults to 0" (`Tiled Editor.md` §LayerType).
            None => 0,
        };
        Ok(Self { z })
    }
}

/// The z in a layer's `z` property of `subject`, which Tiled stores as a float
/// or as an int. It must be a whole number: a layer between two z layers is
/// not a layer of the grid.
fn layer_z_property(value: &PropertyValue, subject: &str) -> tiled::Result<i32> {
    let value = match value {
        PropertyValue::FloatValue(value) => *value,
        PropertyValue::IntValue(value) => *value as f32,
        _ => {
            return Err(malformed(format!(
                "{subject}: its z property must be a number"
            )));
        }
    };
    whole_number(value).ok_or_else(|| {
        malformed(format!(
            "{subject}: its z property must be whole, not {value}"
        ))
    })
}

/// The whole number in `value`, which Tiled may store as a float. `None` for
/// anything that is not exactly an [`i32`].
fn whole_number(value: f32) -> Option<i32> {
    let whole = value.trunc();
    (whole == value && whole.abs() < 2_f32.powi(31)).then_some(whole as i32)
}

/// Type data used in Tiled tileset data
///
/// Its reflected type path is pinned to the plugin's root, so that it stays
/// [`TILE_TYPE_PATH`] whatever module the type lives in: Tiled data names
/// the class by it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(
    feature = "tiled_export",
    derive(Reflect),
    reflect(Default),
    type_path = "jms::plugins::tiling"
)]
pub(crate) struct TileType {
    pub state: TileState,
    pub north_west: EdgeState,
    pub north: EdgeState,
    pub north_east: EdgeState,
    pub south_west: EdgeState,
    pub south: EdgeState,
    pub south_east: EdgeState,
}

impl Default for TileType {
    fn default() -> TileType {
        TileType {
            state: TileState::Solid,
            north_west: EdgeState::default(),
            north: EdgeState::default(),
            north_east: EdgeState::default(),
            south_west: EdgeState::default(),
            south: EdgeState::default(),
            south_east: EdgeState::default(),
        }
    }
}

/// The properties of a tile of class [`TILE_TYPE_PATH`] that are read, one
/// per field of [`TileType`].
const TILE_TYPE_PROPERTIES: [&str; 7] = [
    "state",
    "north_west",
    "north",
    "north_east",
    "south_west",
    "south",
    "south_east",
];

impl TileType {
    /// The tile type of the Tiled tileset tile `id`: the default one for a
    /// tile with no class, and the tile's properties for one of class
    /// [`TILE_TYPE_PATH`]. Any other class is an error: the game has no way to
    /// interpret it, and defaulting would hide the author's intent.
    ///
    /// A property the tile leaves out keeps its field's default — and so does
    /// a tile of the class with no properties at all, Tiled only writing what
    /// an author set.
    pub(crate) fn parse(user_type: &str, properties: &Properties, id: u32) -> tiled::Result<Self> {
        let subject = format!("tileset tile {id}");
        let classed = has_class(user_type, TILE_TYPE_PATH, &subject)?;
        // A tile without the class has nothing to read its properties.
        warn_unknown_properties(
            properties,
            |property| classed && TILE_TYPE_PROPERTIES.contains(&property),
            &subject,
        );
        if !classed {
            return Ok(Self::default());
        }
        let edge = |value: &PropertyValue, field: &str| {
            class_enum(
                value,
                EDGE_STATE_TYPE_PATH,
                edge_state_variant,
                EdgeState::default(),
                field,
                &subject,
            )
        };
        let mut tile_type = Self::default();
        for (field, value) in properties {
            match field.as_str() {
                "state" => {
                    tile_type.state = class_enum(
                        value,
                        TILE_STATE_TYPE_PATH,
                        tile_state_variant,
                        TileState::default(),
                        "state",
                        &subject,
                    )?;
                }
                "north_west" => tile_type.north_west = edge(value, "north_west")?,
                "north" => tile_type.north = edge(value, "north")?,
                "north_east" => tile_type.north_east = edge(value, "north_east")?,
                "south_west" => tile_type.south_west = edge(value, "south_west")?,
                "south" => tile_type.south = edge(value, "south")?,
                "south_east" => tile_type.south_east = edge(value, "south_east")?,
                // Reported by `warn_unknown_properties` above.
                _ => {}
            }
        }
        Ok(tile_type)
    }

    /// This tile type stacked with `other`: the Tiled tiles drawn on one
    /// hexagon make one game tile, whose state is the strictest of both
    /// (`Solid` over `Obstructed` over `Free`) and whose edges are blocked
    /// wherever either blocks them (`Tiled Editor.md` §TileType).
    pub(crate) fn merged_with(self, other: Self) -> Self {
        Self {
            state: strictest(self.state, other.state),
            north_west: blocked_wins(self.north_west, other.north_west),
            north: blocked_wins(self.north, other.north),
            north_east: blocked_wins(self.north_east, other.north_east),
            south_west: blocked_wins(self.south_west, other.south_west),
            south: blocked_wins(self.south, other.south),
            south_east: blocked_wins(self.south_east, other.south_east),
        }
    }

    /// This tile type as the edges it shares see it: a solid tile counts as
    /// having all six of its edges blocked (`Tiling.md` §Collision).
    pub(crate) fn with_solid_edges(self) -> Self {
        match self.state {
            TileState::Solid => Self {
                state: self.state,
                north_west: EdgeState::Blocked,
                north: EdgeState::Blocked,
                north_east: EdgeState::Blocked,
                south_west: EdgeState::Blocked,
                south: EdgeState::Blocked,
                south_east: EdgeState::Blocked,
            },
            _ => self,
        }
    }

    /// The render category of this tile type (`Tiled Editor.md` §Category),
    /// or `None` when it fits none: a free tile blocking edges on both its
    /// north and south sides is questionable data the map is rejected for.
    pub(crate) fn category(self) -> Option<TileCategory> {
        if self.state != TileState::Free {
            return Some(TileCategory::Obstacle);
        }
        let north_blocked = [self.north_west, self.north, self.north_east]
            .into_iter()
            .any(|edge| edge == EdgeState::Blocked);
        let south_blocked = [self.south_west, self.south, self.south_east]
            .into_iter()
            .any(|edge| edge == EdgeState::Blocked);
        match (north_blocked, south_blocked) {
            // A wall running both ways is no wall the game knows.
            (true, true) => None,
            (true, false) => Some(TileCategory::NorthWall),
            (false, true) => Some(TileCategory::SouthWall),
            (false, false) => Some(TileCategory::Decoration),
        }
    }

    /// The default state of this tile's `direction` edge.
    pub(crate) fn edge(self, direction: Direction) -> EdgeState {
        match direction {
            Direction::NorthWest => self.north_west,
            Direction::North => self.north,
            Direction::NorthEast => self.north_east,
            Direction::SouthWest => self.south_west,
            Direction::South => self.south,
            Direction::SouthEast => self.south_east,
        }
    }
}

/// Where a tileset tile's sprite draws among those stacked on its hexagon,
/// derived from its [`TileType`] (`Tiled Editor.md` §Category). The variants
/// are ordered as the categories render, bottom first: a north wall behind a
/// decoration behind whatever sits at no offset behind a south wall. An
/// obstacle is not stood on and overlaps nothing, so its exact place among
/// the rest does not matter.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum TileCategory {
    /// Free, every south edge free, some north edge blocked: draws behind
    /// everything overlapping it.
    NorthWall,
    /// Free, every edge free: draws above a north wall and below anything
    /// else on its hexagon.
    Decoration,
    /// Not free: overlaps nothing on its hexagon, so it takes no offset.
    Obstacle,
    /// Free, every north edge free, some south edge blocked: draws above
    /// everything overlapping it.
    SouthWall,
}

/// The strictest of two tile states: blocked over free, and solid over
/// obstructed, since a tile that can be stood on is the stronger floor.
pub(crate) fn strictest(a: TileState, b: TileState) -> TileState {
    match (a, b) {
        (TileState::Solid, _) | (_, TileState::Solid) => TileState::Solid,
        (TileState::Obstructed, _) | (_, TileState::Obstructed) => TileState::Obstructed,
        (TileState::Free, TileState::Free) => TileState::Free,
    }
}

/// The state of an edge two tiles describe: blocked as soon as either says so.
pub(crate) fn blocked_wins(a: EdgeState, b: EdgeState) -> EdgeState {
    if a == EdgeState::Blocked || b == EdgeState::Blocked {
        EdgeState::Blocked
    } else {
        EdgeState::Free
    }
}

/// Whether the Tiled structure `subject` has the class `class`: `false` when
/// it has no class at all, in which case the defaults apply. A structure with
/// any other class is an error rather than a default: the author meant
/// something the game would otherwise silently ignore.
fn has_class(user_type: &str, class: &str, subject: &str) -> tiled::Result<bool> {
    match user_type {
        "" => Ok(false),
        found if found == class => Ok(true),
        other => Err(malformed(format!(
            "{subject}: class {other:?} is not supported; it must have no class or {class:?}"
        ))),
    }
}

/// Warns about every property of `subject` that `is_read` does not read. The
/// game skips what it does not know, but a misspelled or misplaced property — a
/// `z` on a layer without the class that reads it, say — would then change
/// nothing, and an author should hear about it.
fn warn_unknown_properties(properties: &Properties, is_read: impl Fn(&str) -> bool, subject: &str) {
    for name in properties.keys().filter(|name| !is_read(name)) {
        warn!("Ignoring unknown Tiled property {name:?} on {subject}");
    }
}

/// The value of the class-typed enum property `field` of `subject`. Tiled
/// stores a JMS enum (exported to its custom types) as the enum's class —
/// which must be `class` — holding the chosen variant in its `:variant`
/// member.
///
/// Tiled leaves out the members an author kept at their default, so a value
/// with no `:variant` is the enum's own `default`, not the default of whatever
/// field holds it. A variant the enum no longer has — a stale export saying
/// `Blocked` where [`TileState`] now says `Obstructed` — falls back on that
/// default as well.
fn class_enum<T: Debug>(
    value: &PropertyValue,
    class: &str,
    variant: fn(&str) -> Option<T>,
    default: T,
    field: &str,
    subject: &str,
) -> tiled::Result<T> {
    let PropertyValue::ClassValue {
        property_type,
        properties,
    } = value
    else {
        return Err(malformed(format!(
            "{subject}: property {field:?} must be a {class:?} value"
        )));
    };
    if property_type != class {
        return Err(malformed(format!(
            "{subject}: property {field:?} has class {property_type:?}, expected {class:?}"
        )));
    }
    let Some(variant_value) = properties.get(VARIANT_MEMBER) else {
        return Ok(default);
    };
    let PropertyValue::StringValue(variant_value) = variant_value else {
        return Err(malformed(format!(
            "{subject}: the {VARIANT_MEMBER:?} of property {field:?} must be a variant name"
        )));
    };
    match variant(variant_value) {
        Some(variant) => Ok(variant),
        None => {
            warn!(
                "Ignoring unknown {class:?} variant {variant_value:?} for property {field:?} on {subject}: using {default:?}"
            );
            Ok(default)
        }
    }
}

/// The tile state Tiled names `name`: the Rust variant names.
fn tile_state_variant(name: &str) -> Option<TileState> {
    match name {
        "Solid" => Some(TileState::Solid),
        "Obstructed" => Some(TileState::Obstructed),
        "Free" => Some(TileState::Free),
        _ => None,
    }
}

/// The edge state Tiled names `name`: the Rust variant names.
fn edge_state_variant(name: &str) -> Option<EdgeState> {
    match name {
        "Blocked" => Some(EdgeState::Blocked),
        "Free" => Some(EdgeState::Free),
        _ => None,
    }
}

/// The error a map fails to load with when it breaks a rule of
/// `Tiled Editor.md`: the variant `tiled` reports malformed data with.
pub(crate) fn malformed(message: impl Into<String>) -> tiled::Error {
    tiled::Error::MalformedAttributes(message.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A tile that is free on all accounts.
    const FREE: TileType = TileType {
        state: TileState::Free,
        north_west: EdgeState::Free,
        north: EdgeState::Free,
        north_east: EdgeState::Free,
        south_west: EdgeState::Free,
        south: EdgeState::Free,
        south_east: EdgeState::Free,
    };

    #[test]
    fn the_strictest_state_wins() {
        let obstructed = TileType {
            state: TileState::Obstructed,
            ..FREE
        };
        assert_eq!(FREE.merged_with(FREE).state, TileState::Free);
        assert_eq!(FREE.merged_with(obstructed).state, TileState::Obstructed);
        // Whichever layer comes first.
        assert_eq!(obstructed.merged_with(FREE).state, TileState::Obstructed);
        assert_eq!(
            obstructed.merged_with(TileType::default()).state,
            TileState::Solid
        );
    }

    #[test]
    fn a_blocked_edge_stays_blocked() {
        let north = TileType {
            north: EdgeState::Blocked,
            ..FREE
        };
        let south_east = TileType {
            south_east: EdgeState::Blocked,
            ..FREE
        };
        assert_eq!(
            north.merged_with(FREE),
            north,
            "an edge blocked on one side stays blocked"
        );
        assert_eq!(
            north.merged_with(south_east),
            TileType {
                north: EdgeState::Blocked,
                south_east: EdgeState::Blocked,
                ..FREE
            },
            "edges combine one by one"
        );
    }

    #[test]
    fn solid_tiles_block_all_their_edges() {
        assert_eq!(
            TileType::default().with_solid_edges(),
            TileType {
                north_west: EdgeState::Blocked,
                north: EdgeState::Blocked,
                north_east: EdgeState::Blocked,
                south_west: EdgeState::Blocked,
                south: EdgeState::Blocked,
                south_east: EdgeState::Blocked,
                ..TileType::default()
            }
        );
        // Obstructed tiles are not stood on: they keep the edges they declare.
        let obstructed = TileType {
            state: TileState::Obstructed,
            ..FREE
        };
        assert_eq!(obstructed.with_solid_edges(), obstructed);
    }

    #[test]
    fn tiles_are_categorized_by_what_they_block() {
        // Not free, whatever its edges say: an obstacle.
        for state in [TileState::Solid, TileState::Obstructed] {
            let obstacle = TileType {
                state,
                north: EdgeState::Blocked,
                ..FREE
            };
            assert_eq!(obstacle.category(), Some(TileCategory::Obstacle));
        }

        // Free, all south edges free, some north edge blocked.
        let north_wall = TileType {
            north: EdgeState::Blocked,
            ..FREE
        };
        assert_eq!(north_wall.category(), Some(TileCategory::NorthWall));

        // Free, all north edges free, some south edge blocked.
        let south_wall = TileType {
            south_east: EdgeState::Blocked,
            ..FREE
        };
        assert_eq!(south_wall.category(), Some(TileCategory::SouthWall));

        // Free, every edge free.
        assert_eq!(FREE.category(), Some(TileCategory::Decoration));

        // Free while blocking edges on both sides fits no category.
        let both = north_wall.merged_with(south_wall);
        assert_eq!(both.category(), None);

        // The categories order as they render.
        assert!(TileCategory::NorthWall < TileCategory::Decoration);
        assert!(TileCategory::Decoration < TileCategory::Obstacle);
        assert!(TileCategory::Obstacle < TileCategory::SouthWall);
    }

    #[test]
    fn whole_numbers_round_trip() {
        assert_eq!(whole_number(2.0), Some(2));
        assert_eq!(whole_number(-3.0), Some(-3));
        assert_eq!(whole_number(1.5), None);
        assert_eq!(whole_number(f32::NAN), None);
        assert_eq!(whole_number(f32::INFINITY), None);
        // Just past what an i32 can hold: the cast would saturate instead.
        assert_eq!(whole_number(2_f32.powi(31)), None);
    }
}

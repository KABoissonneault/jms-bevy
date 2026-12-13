use crate::prelude::*;
use bevy::prelude::*;

// Components for entity type identification

// Entity whose position will change dynamically during gameplay
#[derive(Component, Default)]
#[require(GamePos)]
#[cfg_attr(feature = "inspector", derive(Reflect), reflect(Component, Default))]
pub struct DynamicPosEntity;

// Entities of type Character
#[derive(Component, Default)]
#[require(DynamicPosEntity)]
#[cfg_attr(feature = "inspector", derive(Reflect), reflect(Component, Default))]
pub struct Character;

// The entity being controlled by the player
#[derive(Component, Default)]
#[require(Character)]
#[cfg_attr(feature = "inspector", derive(Reflect), reflect(Component, Default))]
pub struct Player;

#[derive(Component, Default)]
#[require(GamePos)]
// Used in Tiled data
#[derive(Reflect)]
#[reflect(Component, Default)]
pub struct PlayerSpawn;

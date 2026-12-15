//! Platform-independent Classic simulation. Coordinates are original game pixels.
#[cfg(test)]
#[macro_use]
mod test_fixtures;

pub mod activation;
pub mod animation;
pub mod atlas_metadata;
pub mod audio_policy;
mod camera_shake;
pub mod catalog;
mod collision_queries;
pub mod dispatcher;
pub mod economy;
pub mod editor;
pub mod ending;
pub mod enemies;
mod game;
pub mod generation;
pub mod items;
pub mod level;
pub mod model;
mod movement;
pub mod music;
pub mod player;
pub mod progression;
pub mod traps;
pub use model::*;

pub mod simulation_view;
pub use simulation_view::{SimulationView, SimulationViewError, SimulationViewExtent};

pub mod replay;
mod room_data;

pub mod world_events;

pub mod characters;
pub mod cheats;
pub(crate) mod creation;
pub mod hub;
pub mod opening;
pub mod statistics;

#[cfg(test)]
mod sound_contract_tests;

#[cfg(test)]
mod music_toggle_tests;

pub(crate) mod finite_pc64;
pub(crate) mod source_x87_angle;
pub(crate) mod source_x87_trig;

#[cfg(test)]
pub(crate) mod native_ledger;
#[cfg(test)]
pub(crate) mod nearest_ledger;
#[cfg(test)]
pub(crate) mod nearest_numeric;

#[cfg(test)]
pub(crate) mod source_generation_clear_globals;
#[cfg(test)]
pub(crate) mod source_generation_globals_create;
#[cfg(test)]
pub(crate) mod source_generation_reset_highscores;

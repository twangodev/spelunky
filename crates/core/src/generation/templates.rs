//! Runtime projection of the audited template archive, shared with build.rs.
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Default, Serialize, Deserialize)]
pub(super) struct Archive {
    pub scripts: BTreeMap<String, Script>,
}

#[derive(Default, Serialize, Deserialize)]
pub(super) struct Script {
    pub rooms: BTreeMap<String, Vec<RoomTemplate>>,
    pub obstacles: BTreeMap<char, Obstacle>,
}

#[derive(Serialize, Deserialize)]
pub(super) struct RoomTemplate {
    pub case: u32,
    pub value: String,
    pub rightmost_shop: bool,
}

#[derive(Serialize, Deserialize)]
pub(super) struct Obstacle {
    pub roll: ObstacleRoll,
    pub width: usize,
    pub height: usize,
    pub rows: BTreeMap<u32, Vec<String>>,
}

#[derive(Serialize, Deserialize)]
pub(super) enum ObstacleRoll {
    SpecialGround,
    Switch(u32),
}

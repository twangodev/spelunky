//! Room records built from the checked room exports. The build script owns its strings.

#[derive(serde::Deserialize)]
pub(crate) struct Room<Instances = &'static [AuthoredInstance], Tiles = &'static [RoomTile]> {
    pub(crate) width: usize,
    pub(crate) height: usize,
    pub(crate) instances: Instances,
    #[serde(default)]
    pub(crate) tiles: Tiles,
}

#[derive(Debug, serde::Deserialize)]
pub(crate) struct AuthoredInstance<T = &'static str> {
    pub(crate) object: T,
    pub(crate) x: f64,
    pub(crate) y: f64,
}

#[derive(Debug, serde::Deserialize)]
pub(crate) struct RoomTile<T = &'static str> {
    pub(crate) background: T,
    pub(crate) background_x: f64,
    pub(crate) background_y: f64,
    pub(crate) depth: f64,
    pub(crate) height: f64,
    pub(crate) width: f64,
    pub(crate) x: f64,
    pub(crate) y: f64,
}

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AtlasMetadata {
    pub version: u32,
    pub width: u32,
    pub height: u32,
    pub(crate) sprites: BTreeMap<String, AtlasResource>,
    pub(super) backgrounds: BTreeMap<String, AtlasResource>,
}

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AtlasResource {
    #[serde(default)]
    pub(crate) id: i32,
    pub(crate) bounds: Option<[i32; 4]>,
    pub origin: [i32; 2],
    pub frames: Vec<AtlasFrameMetadata>,
    pub(super) mask: Option<AtlasMask>,
}

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AtlasFrameMetadata {
    pub x: u32,
    pub y: u32,
    pub w: u32,
    pub h: u32,
    pub(crate) bounds: Option<[i32; 4]>,
    pub(crate) mask_offset: Option<usize>,
    pub(crate) mask_stride: Option<usize>,
    pub(crate) mask_width: Option<usize>,
    pub(crate) mask_height: Option<usize>,
}

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct AtlasMask {
    pub(crate) separate: bool,
    pub(crate) shape: String,
}

//! Bundled sprite and background metadata shared by collision and rendering.
use serde::Deserialize;
use std::{collections::BTreeMap, sync::OnceLock};

pub(crate) const COLLISION_MASKS: &[u8] = include_bytes!("../../../assets/collision.bin");

#[derive(Deserialize)]
pub struct AtlasMetadata {
    pub version: u32,
    pub width: u32,
    pub height: u32,
    pub(crate) sprites: BTreeMap<String, AtlasResource>,
    backgrounds: BTreeMap<String, AtlasResource>,
}

impl AtlasMetadata {
    pub fn bundled() -> Result<&'static Self, &'static serde_json::Error> {
        static METADATA: OnceLock<Result<AtlasMetadata, serde_json::Error>> = OnceLock::new();
        METADATA
            .get_or_init(|| serde_json::from_str(include_str!("../../../assets/atlas.json")))
            .as_ref()
    }

    pub fn resources(&self) -> impl Iterator<Item = (&str, &AtlasResource)> {
        self.sprites
            .iter()
            .chain(&self.backgrounds)
            .map(|(name, resource)| (name.as_str(), resource))
    }
}

#[derive(Deserialize)]
pub struct AtlasResource {
    pub origin: [i32; 2],
    pub frames: Vec<AtlasFrameMetadata>,
    mask: Option<AtlasMask>,
}

impl AtlasResource {
    pub(crate) fn sprite_mask(&self) -> &AtlasMask {
        self.mask
            .as_ref()
            .expect("bundled sprite must describe its collision mask")
    }

    pub(crate) fn frame(&self, subimage: f64) -> Option<&AtlasFrameMetadata> {
        let index = crate::animation::sprite_frame_index(subimage, self.frames.len())?;
        self.frames.get(index)
    }
}

#[derive(Deserialize)]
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

#[derive(Deserialize)]
pub(crate) struct AtlasMask {
    pub(crate) separate: bool,
    pub(crate) shape: String,
}

//! Bundled sprite and background metadata shared by collision and rendering.
mod records;
use records::AtlasMask;
pub use records::{AtlasFrameMetadata, AtlasMetadata, AtlasResource};
use std::sync::LazyLock;

pub(crate) const COLLISION_MASKS: &[u8] = include_bytes!("../../../assets/collision.bin");

impl AtlasMetadata {
    pub fn bundled() -> Result<&'static Self, &'static serde_json::Error> {
        static METADATA: LazyLock<Result<AtlasMetadata, serde_json::Error>> = LazyLock::new(|| {
            postcard::from_bytes(include_bytes!(concat!(env!("OUT_DIR"), "/atlas.bin")))
                .map_err(serde::de::Error::custom)
        });
        METADATA.as_ref()
    }

    pub fn resources(&self) -> impl Iterator<Item = (&str, &AtlasResource)> {
        self.sprites
            .iter()
            .chain(&self.backgrounds)
            .map(|(name, resource)| (name.as_str(), resource))
    }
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

#[test]
fn bundled_metadata_matches_the_atlas_export() {
    let source: AtlasMetadata =
        serde_json::from_str(include_str!("../../../assets/atlas.json")).unwrap();
    assert_eq!(AtlasMetadata::bundled().unwrap(), &source);
}

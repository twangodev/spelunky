//! Original sprite coordinates and origins, exported without resampling.
use std::{collections::BTreeMap, io::Cursor};

use spelunky_core::{animation::sprite_frame_index, atlas_metadata::AtlasMetadata};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AtlasFrame {
    pub uv: [f32; 4],
    pub size: [f32; 2],
    pub origin: [f32; 2],
}

pub struct Atlas {
    pub width: u32,
    pub height: u32,
    resources: BTreeMap<&'static str, Vec<AtlasFrame>>,
}

impl Atlas {
    pub fn load() -> Result<Self, String> {
        let manifest = AtlasMetadata::bundled().map_err(|error| error.to_string())?;
        if manifest.version != 1 || manifest.width == 0 || manifest.height == 0 {
            return Err("Unsupported or empty sprite atlas".into());
        }
        let mut resources = BTreeMap::new();
        for (name, resource) in manifest.resources() {
            if resource.frames.is_empty() {
                return Err(format!("Sprite {name} has no frames"));
            }
            let mut frames = Vec::with_capacity(resource.frames.len());
            for frame in &resource.frames {
                if !fits(
                    [frame.x, frame.y, frame.w, frame.h],
                    [manifest.width, manifest.height],
                ) {
                    return Err(format!("Sprite {name} extends outside its atlas"));
                }
                frames.push(AtlasFrame {
                    uv: [
                        frame.x as f32 / manifest.width as f32,
                        frame.y as f32 / manifest.height as f32,
                        frame.w as f32 / manifest.width as f32,
                        frame.h as f32 / manifest.height as f32,
                    ],
                    size: [frame.w as f32, frame.h as f32],
                    origin: resource.origin.map(|coordinate| coordinate as f32),
                });
            }
            resources.insert(name, frames);
        }
        Ok(Self {
            width: manifest.width,
            height: manifest.height,
            resources,
        })
    }

    pub fn decode_pixels(&self) -> Result<Vec<[u8; 4]>, String> {
        let png = include_bytes!("../../../assets/atlas.png");
        let mut reader = png::Decoder::new(Cursor::new(png))
            .read_info()
            .map_err(|error| error.to_string())?;
        if reader.info().size() != (self.width, self.height) {
            return Err("Sprite atlas image and manifest dimensions differ".into());
        }
        if reader.output_color_type() != (png::ColorType::Rgba, png::BitDepth::Eight) {
            return Err("Sprite atlas must use 8-bit RGBA".into());
        }
        let bytes = reader
            .output_buffer_size()
            .ok_or("Sprite atlas is too large")?;
        let mut pixels = vec![[0; 4]; bytes / 4];
        reader
            .next_frame(bytemuck::cast_slice_mut(&mut pixels))
            .map_err(|error| error.to_string())?;
        Ok(pixels)
    }

    pub fn frames(&self, name: &str) -> Option<&[AtlasFrame]> {
        self.resources.get(name).map(Vec::as_slice)
    }

    /// GameMaker floors fractional image indices and wraps them by frame count.
    pub fn sprite(&self, name: &str, frame: f64) -> Option<AtlasFrame> {
        subimage(self.frames(name)?, frame).copied()
    }

    /// A source tile_add rectangle within a background image.
    pub fn region(&self, name: &str, source: [u32; 4]) -> Option<AtlasFrame> {
        self.crop(self.sprite(name, 0.0)?, source)
    }

    pub(super) fn crop(&self, mut frame: AtlasFrame, source: [u32; 4]) -> Option<AtlasFrame> {
        let [x, y, width, height] = source;
        if !fits(source, frame.size.map(|n| n as u32)) {
            return None;
        }
        frame.uv[0] += x as f32 / self.width as f32;
        frame.uv[1] += y as f32 / self.height as f32;
        frame.uv[2] = width as f32 / self.width as f32;
        frame.uv[3] = height as f32 / self.height as f32;
        frame.size = [width as f32, height as f32];
        frame.origin = [0.0; 2];
        Some(frame)
    }
}

fn fits([x, y, w, h]: [u32; 4], [width, height]: [u32; 2]) -> bool {
    w > 0 && h > 0 && w <= width.saturating_sub(x) && h <= height.saturating_sub(y)
}

pub(super) fn subimage(frames: &[AtlasFrame], frame: f64) -> Option<&AtlasFrame> {
    let index = sprite_frame_index(frame, frames.len()).unwrap_or(0);
    frames.get(index)
}

/// Match the source frame UV in a rendered quad, including horizontal mirroring.
#[cfg(test)]
pub(crate) fn quad_matches_sprite_frame(
    atlas: &Atlas,
    uv: [f32; 4],
    sprite: &str,
    animation: f64,
    mirrored: bool,
) -> bool {
    let Some(frame) = atlas.sprite(sprite, animation) else {
        return false;
    };
    let mut expected = frame.uv;
    if mirrored {
        expected[0] += expected[2];
        expected[2] = -expected[2];
    }
    uv == expected
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn original_atlas_loads_and_retains_origins() {
        let atlas = Atlas::load().unwrap();
        let pixels = atlas.decode_pixels().unwrap();
        assert_eq!(pixels.len(), atlas.width as usize * atlas.height as usize);
        assert_eq!(atlas.sprite("sStandLeft", 0.0).unwrap().origin, [8.0, 8.0]);
        assert_eq!(atlas.sprite("bgCave", 0.0).unwrap().size, [64.0, 64.0]);
        assert_eq!(pixels[0], [255; 4]);
        assert!(atlas.sprite("missing", 0.0).is_none());
    }

    #[test]
    fn animation_wraps_and_handles_invalid_frame_numbers() {
        let atlas = Atlas::load().unwrap();
        let count = atlas.resources["sRunLeft"].len() as f64;
        assert_eq!(
            atlas.sprite("sRunLeft", 0.0),
            atlas.sprite("sRunLeft", count)
        );
        assert_eq!(
            atlas.sprite("sRunLeft", 0.0),
            atlas.sprite("sRunLeft", f64::NAN)
        );
        assert_eq!(
            atlas.sprite("sRunLeft", -1.0),
            atlas.sprite("sRunLeft", count - 1.0)
        );
    }

    #[test]
    fn fractional_display_index_uses_floored_source_subimage() {
        let atlas = Atlas::load().unwrap();
        let count = atlas.resources["sRunLeft"].len() as f64;
        for (index, expected) in [(2.25, 2.0), (count + 0.5, 0.0), (-0.25, -1.0)] {
            assert_eq!(
                atlas.sprite("sRunLeft", index).unwrap(),
                atlas.sprite("sRunLeft", expected).unwrap()
            );
        }
    }
}

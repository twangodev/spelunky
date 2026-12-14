//! Atlas-backed sprite, bitmap text, and solid quads.
use crate::{
    atlas::{Atlas, AtlasFrame},
    renderer::DrawQuad,
    viewport::Viewport,
};

pub(super) const WHITE: [f32; 4] = [1.0; 4];
pub(super) const YELLOW: [f32; 4] = [1.0, 1.0, 0.0, 1.0];

/// Horizontally center fixed-size bitmap glyphs in the original 320-pixel panel.
pub(super) fn centered_text_x(glyph_count: usize) -> f32 {
    ((320.0 - glyph_count as f32 * 8.0) / 2.0).ceil()
}

pub(crate) fn translate_quads(quads: &mut [DrawQuad], [x, y]: [f32; 2]) {
    for quad in quads {
        quad.rect[0] += x;
        quad.rect[1] += y;
    }
}

pub fn rect(quads: &mut Vec<DrawQuad>, rect: [f32; 4], color: [f32; 4]) {
    quads.push(DrawQuad {
        rect,
        uv: [0.0; 4],
        color,
        ..DrawQuad::default()
    });
}

/// Draw the shared bitmap UI in the caller's coordinate system.
pub(crate) struct Panel<'a> {
    pub(crate) quads: &'a mut Vec<DrawQuad>,
    atlas: &'a Atlas,
}

impl<'a> Panel<'a> {
    pub(crate) fn new(quads: &'a mut Vec<DrawQuad>, atlas: &'a Atlas) -> Self {
        Self { quads, atlas }
    }

    pub(crate) fn rect(&mut self, bounds: [f32; 4], color: [f32; 4]) {
        rect(self.quads, bounds, color);
    }

    pub(crate) fn scaled(&mut self, value: &str, [x, y]: [f32; 2], scale: f32, color: [f32; 4]) {
        text(self.quads, self.atlas, value, x, y, scale, color);
    }

    pub(crate) fn label(&mut self, value: &str, pos: [f32; 2], color: [f32; 4]) {
        self.scaled(value, pos, 1.0, color);
    }

    pub(super) fn heading(&mut self, value: &str, [x, y]: [f32; 2], color: [f32; 4]) {
        font(self.quads, self.atlas, value, x, y, 1.0, color, "sFont");
    }

    pub(super) fn centered(&mut self, value: &str, y: f32, color: [f32; 4]) {
        self.label(value, [centered_text_x(value.chars().count()), y], color);
    }
}

/// The source bitmap font starts at ASCII space and ends at uppercase Z.
pub fn text(
    quads: &mut Vec<DrawQuad>,
    atlas: &Atlas,
    value: &str,
    x: f32,
    y: f32,
    scale: f32,
    color: [f32; 4],
) {
    font(quads, atlas, value, x, y, scale, color, "sFontSmall");
}

pub(super) fn font(
    quads: &mut Vec<DrawQuad>,
    atlas: &Atlas,
    value: &str,
    x: f32,
    y: f32,
    scale: f32,
    color: [f32; 4],
    sprite: &str,
) {
    if !scale.is_finite() || scale <= 0.0 {
        return;
    }
    let Some(frames @ [base, ..]) = atlas.frames(sprite) else {
        return;
    };
    let mut cursor = [x, y];
    for letter in value.chars() {
        if letter == '\n' {
            cursor[0] = x;
            cursor[1] += base.size[1] * scale;
            continue;
        }
        let letter = letter.to_ascii_uppercase();
        let index = if (' '..='Z').contains(&letter) {
            letter as u32 - 32
        } else {
            '?' as u32 - 32
        };
        let frame = &frames[index as usize % frames.len()];
        quads.push(DrawQuad {
            rect: [
                cursor[0],
                cursor[1],
                frame.size[0] * scale,
                frame.size[1] * scale,
            ],
            uv: frame.uv,
            color,
            ..DrawQuad::default()
        });
        cursor[0] += base.size[0] * scale;
    }
}

pub(super) fn sprite(
    quads: &mut Vec<DrawQuad>,
    atlas: &Atlas,
    name: &str,
    frame: f64,
    x: f32,
    y: f32,
    mirrored: bool,
    color: [f32; 4],
) {
    sprite_in_view(
        quads,
        atlas,
        name,
        frame,
        x,
        y,
        mirrored,
        color,
        Viewport::canonical(),
    );
}

pub(super) fn sprite_in_view(
    quads: &mut Vec<DrawQuad>,
    atlas: &Atlas,
    name: &str,
    frame: f64,
    x: f32,
    y: f32,
    mirrored: bool,
    color: [f32; 4],
    view: Viewport,
) {
    let Some(frame) = atlas.sprite(name, frame) else {
        return;
    };
    sprite_frame_in_view(quads, &frame, [x, y], mirrored, color, view);
}

pub(super) fn sprite_frame_in_view(
    quads: &mut Vec<DrawQuad>,
    frame: &AtlasFrame,
    [x, y]: [f32; 2],
    mirrored: bool,
    color: [f32; 4],
    view: Viewport,
) {
    let [width, height] = frame.size;
    let mut uv = frame.uv;
    let left = if mirrored {
        uv[0] += uv[2];
        uv[2] = -uv[2];
        x + frame.origin[0] - width
    } else {
        x - frame.origin[0]
    };
    // Entity rotation is applied after this helper. Cull only when even the
    // furthest rotated corner cannot reach the viewport; an unrotated AABB
    // incorrectly drops projectiles that turn into view at a screen edge.
    let radius = frame.origin[0]
        .abs()
        .max((width - frame.origin[0]).abs())
        .hypot(frame.origin[1].abs().max((height - frame.origin[1]).abs()));
    if x + radius < 0.0 || x - radius > view.width || y + radius < 0.0 || y - radius > view.height {
        return;
    }
    quads.push(DrawQuad {
        rect: [left, y - frame.origin[1], width, height],
        uv,
        color,
        ..DrawQuad::default()
    });
}

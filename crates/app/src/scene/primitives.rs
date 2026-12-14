//! Atlas-backed sprite, bitmap text, and solid quads.
use crate::{
    atlas::{Atlas, AtlasFrame},
    renderer::DrawQuad,
    viewport::Viewport,
};

pub(super) const WHITE: [f32; 4] = [1.0; 4];
pub(super) const YELLOW: [f32; 4] = [1.0, 1.0, 0.0, 1.0];

pub(super) struct ElapsedSeconds(pub(super) u64);

impl std::fmt::Display for ElapsedSeconds {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}:{:02}", self.0 / 60, self.0 % 60)
    }
}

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

impl AtlasFrame {
    pub(crate) fn quad(&self, rect: [f32; 4], color: [f32; 4]) -> DrawQuad {
        DrawQuad {
            rect,
            uv: self.uv,
            color,
            ..DrawQuad::default()
        }
    }
}

/// Draw the shared bitmap UI in the caller's coordinate system.
pub(crate) struct Panel<'a> {
    pub(crate) quads: &'a mut Vec<DrawQuad>,
    pub(crate) atlas: &'a Atlas,
}

impl<'a> Panel<'a> {
    pub(crate) fn new(quads: &'a mut Vec<DrawQuad>, atlas: &'a Atlas) -> Self {
        Self { quads, atlas }
    }

    pub(super) fn translated(&mut self, offset: [f32; 2], draw: impl FnOnce(&mut Self)) {
        let start = self.quads.len();
        draw(self);
        translate_quads(&mut self.quads[start..], offset);
    }

    pub(crate) fn rect(&mut self, bounds: [f32; 4], color: [f32; 4]) {
        rect(self.quads, bounds, color);
    }

    pub(crate) fn scaled(&mut self, value: &str, position: [f32; 2], scale: f32, color: [f32; 4]) {
        self.font(value, position, scale, color, "sFontSmall");
    }

    pub(crate) fn label(&mut self, value: &str, pos: [f32; 2], color: [f32; 4]) {
        self.scaled(value, pos, 1.0, color);
    }

    pub(super) fn heading(&mut self, value: &str, position: [f32; 2], color: [f32; 4]) {
        self.font(value, position, 1.0, color, "sFont");
    }

    pub(crate) fn icon(&mut self, name: &str, frame: f64, position: [f32; 2]) {
        Sprites::canonical(self.atlas).draw(self.quads, name, frame, position);
    }

    pub(super) fn centered(&mut self, value: &str, y: f32, color: [f32; 4]) {
        self.label(value, [centered_text_x(value.chars().count()), y], color);
    }

    /// The source bitmap font starts at ASCII space and ends at uppercase Z.
    fn font(&mut self, value: &str, [x, y]: [f32; 2], scale: f32, color: [f32; 4], sprite: &str) {
        if !scale.is_finite() || scale <= 0.0 {
            return;
        }
        let Some(frames @ [base, ..]) = self.atlas.frames(sprite) else {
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
            let [width, height] = frame.size.map(|dimension| dimension * scale);
            self.quads
                .push(frame.quad([cursor[0], cursor[1], width, height], color));
            cursor[0] += base.size[0] * scale;
        }
    }
}

pub(super) struct Sprites<'a> {
    pub(super) atlas: &'a Atlas,
    pub(super) view: Viewport,
}

impl<'a> Sprites<'a> {
    pub(super) fn canonical(atlas: &'a Atlas) -> Self {
        Self {
            atlas,
            view: Viewport::canonical(),
        }
    }

    pub(super) fn draw(
        &self,
        quads: &mut Vec<DrawQuad>,
        name: &str,
        frame: f64,
        position: [f32; 2],
    ) {
        if let Some(frame) = self.atlas.sprite(name, frame) {
            self.draw_frame(quads, &frame, position, false, WHITE);
        }
    }

    pub(super) fn draw_frame(
        &self,
        quads: &mut Vec<DrawQuad>,
        frame: &AtlasFrame,
        [x, y]: [f32; 2],
        mirrored: bool,
        color: [f32; 4],
    ) {
        let view = self.view;
        // Entity rotation is applied after this helper. Cull only when even the
        // furthest rotated corner cannot reach the viewport; an unrotated AABB
        // incorrectly drops projectiles that turn into view at a screen edge.
        let radius = frame.cull_radius;
        if x + radius < 0.0
            || x - radius > view.width
            || y + radius < 0.0
            || y - radius > view.height
        {
            return;
        }
        let [width, height] = frame.size;
        let [ox, oy] = frame.origin;
        let mut quad = frame.quad([x - ox, y - oy, width, height], color);
        if mirrored {
            quad.rect[0] = x + ox - width;
            quad.uv[0] += quad.uv[2];
            quad.uv[2] = -quad.uv[2];
        }
        quads.push(quad);
    }
}

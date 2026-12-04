//! Camera tracking for live simulation and the frozen Draw snapshot.

use crate::{Game, VIEW_HEIGHT, VIEW_WIDTH, Vec2, ViewTarget, dispatcher};

impl Game {
    pub(super) fn update_frame_cameras(&mut self) {
        self.update_camera();
        // Draw freezes actors before Animation callbacks. Update that frame's
        // camera separately when Animation End repositions the live player.
        if let Some(draw) = self.draw_view.as_mut() {
            if draw.player.pos != self.player.pos {
                draw.update_camera();
            } else {
                draw.previous_camera = self.previous_camera;
                draw.camera = self.camera;
            }
        }
    }

    pub fn update_camera(&mut self) {
        if self
            .opening
            .as_ref()
            .is_some_and(|opening| !opening.player_present)
        {
            return;
        }
        if self.flags.contains("hub_title") {
            let target = if self.player.pos.x <= 320.0 {
                0.0
            } else {
                320.0
            };
            self.camera.x += (target - self.camera.x).clamp(-8.0, 8.0);
            self.camera.y = 0.0;
            return;
        }
        if self.flags.contains("hub_scores") {
            self.camera = Vec2::new(
                self.data.get("xview").copied().unwrap_or(0.0),
                self.data.get("scores_yview").copied().unwrap_or(0.0),
            );
            return;
        }
        if self.flags.contains("hub") {
            self.camera = Vec2::default();
            return;
        }
        // Native pre-Draw follow selects the first unmarked current active
        // descendant. This lookup must not register or create any instances.
        let target = match &self.view_target {
            // The physical Game adapter has one implicit Player (except the
            // guarded opening above). This also retains its pre-frame entrance
            // projection; normal level frames activate that Player explicitly.
            ViewTarget::Player => Some(self.player.pos),
            ViewTarget::Object(object) => dispatcher::descendant_instances(self, object)
                .into_iter()
                .find(|instance| match instance {
                    dispatcher::Instance::Player => true,
                    dispatcher::Instance::Entity(id) => self
                        .world
                        .entities
                        .iter()
                        .chain(self.dispatcher.hidden_entities().iter())
                        .any(|entity| entity.id == *id && entity.alive),
                    dispatcher::Instance::Terrain(index) => self
                        .world
                        .tiles
                        .get(*index)
                        .is_some_and(|tile| !tile.object.is_empty()),
                })
                .map(|instance| instance.position(self)),
            ViewTarget::None => None,
        };
        let Some(target) = target else {
            // No active receiver means no coordinate writes, including clamps.
            return;
        };
        let boss_room = self.is_authored_boss_room();
        let hborder = self.data.get("camera_hborder").copied().unwrap_or(128.0);
        let vborder = self
            .data
            .get("camera_vborder")
            .copied()
            .unwrap_or(if boss_room { 64.0 } else { 96.0 });
        self.camera = Vec2::new(
            source_follow_axis(
                self.camera.x,
                target.x,
                hborder,
                VIEW_WIDTH,
                self.world.width as f64 * 16.0,
            ),
            source_follow_axis(
                self.camera.y,
                target.y,
                vborder,
                VIEW_HEIGHT,
                self.world.height as f64 * 16.0,
            ),
        );
    }
}

// Native 4BECA4: convert target origin with FISTP (nearest-even), apply
// border branches, then sequential room limits. Source room follow speeds
// are -1 (unlimited); this helper does not implement arbitrary speed settings.
// Inputs are the native finite valid signed64 conversion domain; keep the
// low32 word after rounding, as 403498 does (not a saturating f64-to-i32 cast).
fn source_follow_axis(old: f64, actor: f64, border: f64, extent: f64, room: f64) -> f64 {
    let (old, actor, border, extent, room) = (
        old.round_ties_even() as i64 as i32,
        actor.round_ties_even() as i64 as i32,
        border.round_ties_even() as i64 as i32,
        extent.round_ties_even() as i64 as i32,
        room.round_ties_even() as i64 as i32,
    );
    let mut desired = old;
    if border.wrapping_mul(2) >= extent {
        desired = actor.wrapping_sub(extent / 2);
    } else if actor.wrapping_sub(border) < old {
        desired = actor.wrapping_sub(border);
    } else if actor.wrapping_add(border) > old.wrapping_add(extent) {
        desired = actor.wrapping_add(border).wrapping_sub(extent);
    }
    if desired < 0 {
        desired = 0;
    }
    if room < desired.wrapping_add(extent) {
        desired = room.wrapping_sub(extent);
    }
    f64::from(desired)
}

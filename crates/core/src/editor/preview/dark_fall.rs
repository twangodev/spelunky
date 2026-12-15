//! Live editor DarkFall collisions and the two effects they create.
//!
//! These callbacks are not disabled by `global.cleanSolids`. In particular,
//! protected oversized previews can hide an existing solid from paint's first
//! point query, allowing a newly painted DarkFall to overlap that solid.

use super::{PreviewInstance, PreviewRoom, border_masks};
use crate::{Entity, Vec2, catalog};
use std::collections::BTreeMap;

/// Normal Step runs before resource812 Editor/Step. Collision-born effects
/// therefore first run this body on the following source tick.
pub(super) fn step_effect(room: &PreviewRoom, instance: &mut PreviewInstance) {
    let Some(body) = instance.body.as_mut() else {
        return;
    };
    if instance.object == "oSmokePuff" {
        instance.pos.y -= body.vel.y;
    } else if instance.object == "oRubbleDark" {
        // Its own Step ignores xVel; OutsideRoom is a later Other event.
        instance.pos.y += body.vel.y;
        body.vel.y += 0.6;
        if room.family_bbox_contains(instance.pos, "oBrick")
            || room.family_bbox_contains(instance.pos, "oBlock")
        {
            instance.alive = false;
        }
    }
}

/// Other0 follows Editor Step and precedes Collision. The original action203
/// tests the cached inclusive bbox; touching the room edge still survives.
pub(super) fn outside_room(room: &mut PreviewRoom) {
    let ids: Vec<_> = room
        .ordered_instances()
        .filter(|instance| instance.object == "oRubbleDark")
        .filter(|instance| {
            let b = instance.mask().point_bounds();
            b.x + b.w - 1.0 < 0.0 || b.x > 672.0 || b.y + b.h - 1.0 < 0.0 || b.y > 544.0
        })
        .map(|instance| instance.id)
        .collect();
    for id in ids {
        room.destroy(id);
    }
}

/// Automatic Collision visits resource pairs in ascending order, then each
/// current resource array forward. Only pairs with a DarkFall have callbacks.
pub(super) fn collisions(room: &mut PreviewRoom) {
    if !room
        .instances
        .values()
        .any(|i| i.alive && i.object == "oDarkFall")
    {
        return;
    }
    let border = catalog::class_resource_id("oHardBlock").unwrap();
    let dark_fall = catalog::class_resource_id("oDarkFall").unwrap();
    let mut resources: BTreeMap<i32, Vec<u64>> = BTreeMap::new();
    resources.entry(border).or_default();
    for solid in room.family("oSolid") {
        let resource = catalog::class_resource_id(solid.object).unwrap();
        resources.entry(resource).or_default().push(solid.id);
    }
    let Some(falls) = resources.get(&dark_fall) else {
        return;
    };
    for (&resource, solids) in &resources {
        if resource == border {
            // The room border leads the HardBlock (388) list, before DarkFall (516).
            for mask in border_masks() {
                for &id in falls {
                    if let Some(fall) = room.instance(id)
                        && fall.object == "oDarkFall"
                        && mask.intersects_mask(&fall.mask())
                    {
                        break_receiver(room, id, fall.pos);
                    }
                }
            }
        }
        let (outer, inner) = if resource < dark_fall {
            (solids, falls)
        } else {
            (falls, solids)
        };
        for (i, &a) in outer.iter().enumerate() {
            let start = if resource == dark_fall { i + 1 } else { 0 };
            for &b in &inner[start..] {
                if a != b {
                    collide_previews(room, a, b);
                }
            }
        }
    }
}

fn collide_previews(room: &mut PreviewRoom, a: u64, b: u64) {
    if let (Some(a), Some(b)) = (room.instance(a), room.instance(b))
        && a.mask().intersects_mask(&b.mask())
    {
        // Capture both receivers before a Destroy callback can change the room.
        for (id, object, pos) in [a, b].map(|i| (i.id, i.object, i.pos)) {
            if object == "oDarkFall" {
                break_receiver(room, id, pos);
            }
        }
    }
}

fn break_receiver(room: &mut PreviewRoom, id: u64, origin: Vec2) {
    if room.instance(id).is_none() {
        return;
    }
    room.sounds.push("sndBreak");
    let mut smoke = Entity::new(0, "oSmokePuff", origin.offset(8.0, 8.0));
    smoke.vel.y = 0.1;
    smoke.set_image_speed(0.4);
    smoke.set_value("yAcc", 0.1);
    room.append_body(smoke);
    for _ in 0..3 {
        let pos = Vec2::new(
            origin.x + 2.0 + room.rng.range(13) as f64,
            origin.y + 2.0 + room.rng.range(13) as f64,
        );
        let mut rubble = Entity::new(0, "oRubbleDark", pos);
        rubble.vel.x = room.rng.scatter_axis(0.0, 3);
        rubble.vel.y = -(room.rng.range(4) as f64);
        rubble.set_value("yAcc", 0.6);
        room.append_body(rubble);
    }
    // DarkFall inherits Solid/Destroy, including spike removal/checkWater.
    room.destroy(id);
}

/// Endframe follows Draw and includes effects born in this frame's collision
/// pass. Smoke's Animation End destroys it; RubbleDark's one frame just wraps.
pub(super) fn advance_animation(room: &mut PreviewRoom) {
    let drawn = room.drawn_instances.clone();
    for effect in drawn
        .iter()
        .filter(|i| matches!(i.object, "oSmokePuff" | "oRubbleDark"))
    {
        let id = effect.id;
        let Some(instance) = room.edit_instance(id) else {
            continue;
        };
        let Some(body) = instance.body.as_mut() else {
            continue;
        };
        let speed = if instance.object == "oSmokePuff" {
            0.4
        } else {
            1.0
        };
        let ended = crate::animation::advance(
            &mut body.animation,
            speed,
            catalog::sprite_frame_count(instance.sprite),
        );
        if ended && instance.object == "oSmokePuff" {
            room.destroy(id);
        }
    }
}

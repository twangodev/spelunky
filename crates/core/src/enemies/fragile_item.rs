//! Jar/Skull replace oItem Step: their hit guards and final break latch differ.
use super::*;

fn selected_target(game: &mut Game, item: &Entity, family: &str) -> Option<u64> {
    crate::dispatcher::register_instances(game);
    let targets: Vec<_> = crate::dispatcher::active_descendant_entities(game, family)
        .filter(|target| target.id != item.id)
        .collect();
    let first = Vec2::new(item.pos.x - 3.0, item.pos.y - 3.0);
    let second = Vec2::new(item.pos.x + 3.0, item.pos.y + 3.0);
    if !targets.iter().any(|target| {
        target
            .collision_mask()
            .intersects_rectangle_bbox(first, second)
    }) {
        return None;
    }
    crate::collision_queries::nearest_by_origin(item.pos, targets).map(|target| target.id)
}

/// Return the own Step's destruction latch; the caller runs final Destroy only
/// after both queries. A lava-destroyed receiver still finishes its event.
pub(crate) fn step_impacts(game: &mut Game, item_id: u64) -> bool {
    let Some(item) = game.world.stored_entity(item_id).cloned() else {
        return false;
    };
    if !matches!(item.object.as_str(), "oJar" | "oSkull")
        || item.vel.x.abs() <= 2.0 && item.vel.y.abs() <= 2.0
    {
        return false;
    }
    let mut destroy = false;
    if let Some(target_id) = selected_target(game, &item, "oEnemy") {
        with_actor(game, target_id, |game, target| {
            if target.value("invincible") != 0.0 {
                return;
            }
            target.vel.x = item.vel.x;
            let kind = crate::items::explosives::source_type(target);
            if matches!(
                kind.as_str(),
                "Caveman" | "ManTrap" | "Yeti" | "Hawkman" | "Shopkeeper"
            ) {
                if target.state != 98 {
                    if kind != "ManTrap" {
                        // Direct instance_create ignores scrCreateBlood's
                        // bloodless/16 guards; Blood Create still runs normally.
                        game.spawn("oBlood", target.pos);
                    }
                    target.state = 98;
                    target.timer = target.value("stun_time") as u32;
                    target.vel.y = -6.0;
                    game.sound("sndHit", target.pos);
                }
            } else {
                game.spawn("oBlood", Vec2::new(target.pos.x + 8.0, target.pos.y + 8.0));
                target.health -= 1;
                target.data.insert("origX".into(), target.pos.x);
                target.data.insert("origY".into(), target.pos.y);
                target.data.insert("shakeCounter".into(), 10.0);
                game.sound("sndHit", target.pos);
            }
            target.vel.x = item.vel.x * 0.3;
        });
        // This assignment is OUTSIDE the enemy's invincibility guard.
        destroy = true;
    }
    // The source independently queries Damsel AFTER the Enemy branch. It does
    // not gate damage/release/stun on invincibility, corpse state or cooldown.
    if let Some(target_id) = selected_target(game, &item, "oDamsel") {
        with_actor(game, target_id, |game, target| {
            if target.value("invincible") == 0.0 {
                game.spawn("oBlood", item.pos);
            }
            target.held = false;
            game.player.held = None;
            // The replacement Step deliberately retains pickupItemType here.
            target.health -= 1;
            target.vel.y = -6.0;
            target.state = 2;
            target.timer = 120;
            target.vel.x = item.vel.x * 0.3;
        });
        destroy = true;
    }
    destroy
}

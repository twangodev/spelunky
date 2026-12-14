//! Jar/Skull replace oItem Step: their hit guards and final break latch differ.
use super::*;

fn selected_target(game: &mut Game, item: &Entity, family: &str) -> Option<u64> {
    crate::dispatcher::register_instances(game);
    let members = crate::dispatcher::active_descendant_entities(game, family)
        .filter(|target| target.id != item.id);
    let targets =
        crate::collision_queries::family_after_contact(members, item.pos.square_corners(3.0))?;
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
            if apply_enemy_hit(game, target, ImpactSource::Fragile) {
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
            stun_damsel(target);
            target.vel.x = item.vel.x * 0.3;
        });
        destroy = true;
    }
    destroy
}

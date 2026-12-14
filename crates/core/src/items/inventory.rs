use super::{explosives, weapons};
use crate::model::{Entity, Game, Player};

/// Literal scrHoldItem whitelist, shared by inventory and room-entry carry.
const HOLD_TYPES: [(&str, &str); 16] = [
    ("Rock", "oRock"),
    ("Jar", "oJar"),
    ("Skull", "oSkull"),
    ("Fish Bone", "oFishBone"),
    ("Arrow", "oArrow"),
    ("Machete", "oMachete"),
    ("Mattock", "oMattock"),
    ("Mattock Head", "oMattockHead"),
    ("Pistol", "oPistol"),
    ("Web Cannon", "oWebCannon"),
    ("Teleporter", "oTeleporter"),
    ("Shotgun", "oShotgun"),
    ("Bow", "oBow"),
    ("Flare", "oFlare"),
    ("Sceptre", "oSceptre"),
    ("Key", "oKey"),
];

pub(crate) fn hold_object(item_type: &str) -> Option<&'static str> {
    HOLD_TYPES
        .iter()
        .find_map(|&(name, object)| (name == item_type).then_some(object))
}

pub(crate) fn object_type(object: &str) -> Option<&'static str> {
    HOLD_TYPES
        .iter()
        .find_map(|&(name, kind)| (kind == object).then_some(name))
}

/// Original Create type declarations for the two pickup parent families.
/// Resolve inheritance so corpses and aliases retain their original type;
/// unsupported scrHoldItem types are still remembered, then rejected there.
pub(crate) fn source_type(entity: &Entity) -> &str {
    entity
        .text
        .get("type")
        .map(String::as_str)
        .unwrap_or_else(|| source_type_for_object(&entity.object))
}

/// Resolve the value assigned by an object's own Create, ignoring the
/// inherited `oDrawnSprite` placeholder already stored on a fresh instance.
pub(crate) fn source_type_for_object(name: &str) -> &'static str {
    crate::catalog::create_defaults(name)
        .item_type
        .unwrap_or("None")
}

pub(super) fn reset_balance_timer(game: &mut Game) {
    let maximum = game.player.value_or("whoaTimerMax", 30.0);
    game.player.set_value("whoaTimer", maximum);
}

fn spawn_held<'a>(game: &'a mut Game, object: &str) -> (&'a mut Player, &'a mut Entity) {
    let id = game.spawn(object, game.player.pos);
    game.player.held = Some(id);
    reset_balance_timer(game);
    let entity = game.world.entity_mut(id).expect("fresh source held item");
    entity.held = true;
    (&mut game.player, entity)
}

/// scrHoldItem runs Create synchronously and discards all former instance state.
pub(crate) fn hold_item_type(game: &mut Game, item_type: &str) {
    game.player.clear_held_item();
    let Some(object) = hold_object(item_type) else {
        return;
    };
    let (player, entity) = spawn_held(game, object);
    entity.set_value("cost", 0.0);
    entity.set_value("new", 0.0);
    if object == "oBow" {
        entity.set_value("bow_picked_up", 1.0);
    }
    item_type.clone_into(&mut player.pickup_item_type);
}

pub fn restore_stashed_item(game: &mut Game) {
    let item_type = std::mem::take(&mut game.player.pickup_item_type);
    hold_item_type(game, &item_type);
}

pub(super) fn finish_held_release(game: &mut Game, released_type: &str) {
    if released_type == game.player.pickup_item_type {
        game.player.clear_held_item();
    } else {
        restore_stashed_item(game);
    }
}

pub fn carried_object(name: &str) -> Option<&'static str> {
    HOLD_TYPES
        .iter()
        .find_map(|&(item_type, object)| (name == item_type || name == object).then_some(object))
}

pub fn inventory_object(game: &Game) -> Option<&'static str> {
    hold_object(match game.player.pickup_item_type.as_str() {
        "" => legacy_held_type(game)?,
        saved => saved,
    })
}

fn legacy_held_type(game: &Game) -> Option<&'static str> {
    let held = game.held_entity()?;
    if !held.held || held.value("stashed") != 0.0 {
        return None;
    }
    object_type(&held.object)
}

/// Import the previous retained-ID save shape before any actor alarms run.
/// Invalid references clear bookkeeping only; unrelated actors remain intact.
pub(crate) fn migrate_legacy_stash(game: &mut Game) {
    let Some(reference) = game.player.data.remove("stash_id") else {
        if game.player.pickup_item_type.is_empty()
            && let Some(item_type) = legacy_held_type(game)
        {
            game.player.pickup_item_type = item_type.to_owned();
        }
        return;
    };
    if !reference.is_finite() || reference <= 0.0 {
        return;
    }
    let mut legacy = game.world.entities.iter().filter(|item| {
        reference == item.id as f64 && item.alive && item.held && item.value("stashed") > 0.0
    });
    let Some((id, item_type)) = legacy.find_map(|item| {
        let kind = object_type(&item.object)?;
        (kind == source_type(item)).then_some((item.id, kind))
    }) else {
        return;
    };
    if game.player.pickup_item_type.is_empty() {
        game.player.pickup_item_type = item_type.to_owned();
    }
    let entity = game.world.stored_entity_mut(id).unwrap();
    entity.set_value("breakPieces", 0.0);
    entity.held = false;
    entity.alive = false;
    entity.alarms = crate::dispatcher::unset_alarms();
    entity.data.remove("stashed");
    game.player.detach_held_instance(id);
}

fn reserve_bomb(game: &mut Game) {
    let (player, bomb) = spawn_held(game, "oBomb");
    explosives::init_entity(bomb);
    bomb.set_value("sticky", f64::from(player.has("Paste")));
    player.bombs -= 1.0;
}

fn reserve_rope(game: &mut Game) {
    let (player, rope) = spawn_held(game, "oRopeThrow");
    explosives::init_entity(rope);
    player.ropes -= 1.0;
}

/// Cycle a free light item through reserved bomb, reserved rope, and the item.
pub fn cycle_inventory(game: &mut Game) {
    if !game.is_level() || !explosives::can_use_supply(game) || !game.player.controller_active() {
        return;
    }
    if let Some(entity) = game.player.held.and_then(|id| game.world.entity_mut(id)) {
        if entity.sprite == "sBombArmed" {
            return;
        }
        if matches!(entity.sprite.as_str(), "sBomb" | "sRopeEnd") {
            entity.alive = false;
            game.player.held = None;
            if entity.sprite == "sBomb" {
                game.player.bombs += 1.;
                if game.player.ropes > 0. {
                    return reserve_rope(game);
                }
            } else {
                game.player.ropes += 1.;
            }
            return restore_stashed_item(game);
        }
        if entity.value("heavy") != 0.0
            || entity.value("cost") != 0.0
            || (game.player.bombs <= 0.0 && game.player.ropes <= 0.0)
        {
            return;
        }
        source_type(entity).clone_into(&mut game.player.pickup_item_type);
        let id = entity.id;
        // Player Step1040: fire while the original Bow is still held, before
        // destruction and before this frame's later bow charging branch.
        if entity.object == "oBow" {
            weapons::fire_bow_on_drop(game);
        }
        game.world
            .entity_mut(id)
            .unwrap()
            .set_value("breakPieces", 0.0);
        super::break_item(game, id);
    }
    if game.player.bombs > 0.0 {
        reserve_bomb(game);
    } else if game.player.ropes > 0.0 {
        reserve_rope(game);
    }
}

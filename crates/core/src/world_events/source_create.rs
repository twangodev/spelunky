//! Fixed and synchronous Create projections for source world objects.
use crate::items::collectibles::{collectible_bounds, treasure_definition};
use crate::{Entity, Game, Rng, Vec2, catalog};

use super::{
    direct_terrain_create, fluid, handles, initialize_detritus, light, particles, psychic, temple,
    vegetation,
};

pub(crate) fn reset_drawn_sprite(entity: &mut Entity) {
    entity.set_value("blinkToggle", 0.0);
    entity.text.insert("type".into(), String::new());
}

pub(crate) fn initialize_solid(entity: &mut Entity, kind: &str) {
    for field in ["blinkToggle", "invincible", "shopWall", "cleanDeath"] {
        entity.set_value(field, 0.0);
    }
    entity.text.insert("type".into(), kind.into());
    entity.text.insert("treasure".into(), String::new());
}

/// Fixed Create defaults run synchronously before producer overrides.
pub(crate) fn init_entity(e: &mut Entity) {
    if !e.begin_create("world_create_initialized") {
        return;
    }
    let speed = match e.object.as_str() {
        // Parentless oCavemanWorship owns only this Create assignment.
        "oCavemanWorship" => Some(0.25),
        "oPoof" | "oSmokePuff" | "oBurn" | "oFlareSpark" | "oFlameTrail" | "oSmallCollect"
        | "oLavaDrip" | "oLava" | "oPsychicCreate2" => Some(0.4),
        "oBloodSpark" | "oLamp" | "oLampRed" | "oTikiTorch" | "oHintHand" => Some(0.5),
        "oBloodTrail" | "oLaserExplode" | "oLaserTrail" | "oItemsGet" => Some(0.8),
        "oBubble" | "oLeaf" | "oPsychicCreateP" => Some(0.2),
        "oSplash" => Some(0.6),
        "oBlood" | "oBone" | "oFlame" => Some(0.3),
        _ => None,
    };
    if let Some(speed) = speed {
        e.set_image_speed(speed);
    }
    if catalog::is_a(&e.object, "oDetritus") {
        e.set_value("bounce", 1.0);
    }
    match e.object.as_str() {
        "oBackdrop" => e.set_value("depth", 1_000_000_000.0),
        "oForeground" => e.set_value("depth", 1.0),
        "oCape" => e.set_value("open", 0.0),
        "oWeb" => {
            e.set_value("life", 12.0);
            e.set_value("dying", 0.0);
        }
        "oHardBlock" | "oLavaSolid" => e.set_value("invincible", 1.0),
        "oGrave" => initialize_solid(e, "None"),
        "oRubbleDark" => reset_drawn_sprite(e),
        "oLamp" | "oLampRed" | "oTikiTorch" => light::initialize_emitter(e),
        "oSmallCollect" | "oBigCollect" | "oHeart" => e.alarms[0] = 30,
        "oItemsGet" => {
            e.alarms[0] = 40;
            e.vel.y = 0.1;
        }
        "oYellHelp" => e.alarms[0] = 40,
        "oBlood" => particles::initialize_blood(e),
        "oFlame" => particles::set_flame_alarms(e),
        "oSmokePuff" => e.vel.y = 0.1,
        "oBurn" | "oFlareSpark" => e.vel.y = -0.1,
        "oLeaf" => {
            e.vel.y = 0.4;
            e.set_value("gravity", 0.01);
        }
        "oParaUsed" => {
            e.vel.y = 0.0;
            e.set_value("gravity", 0.2);
        }
        _ => {}
    }
    if catalog::is_a(&e.object, "oRubblePiece") {
        e.set_default("gravity", 0.6);
        e.set_value("world_effect_initialized", 1.0);
    }
}

pub(crate) fn create_local(rng: &mut Rng, entity: &mut Entity) {
    if entity.object == "oGrave" && entity.begin_create("grave_create_initialized") {
        // oGrave Create: rand(1,5), then its literal sGrave2..sGrave6 switch.
        // Cemetery's possible sGraveAsh assignment follows this callback.
        entity.set_sprite(&format!("sGrave{}", rng.range(5) + 2));
    }
}

/// Source Create for callers with the game RNG available.
pub(crate) fn create_instance(game: &mut Game, id: u64) {
    if direct_terrain_create::create(game, id) {
        return;
    }
    let Some(index) = game.world.stored_entity_index(id) else {
        return;
    };
    let e = &mut game.world.entities[index];
    create_local(&mut game.rng, e);
    match e.object.as_str() {
        "oTemple" => return temple::create(game, id),
        "oLeaves" => return vegetation::create_runtime_leaves(game, id),
        "oPsychicCreateP" | "oPsychicCreate2" => {
            super::with_snapshot(game, index, psychic::initialize_psychic_create)
        }
        object if catalog::is_a(object, "oDetritus") => {
            super::with_snapshot(game, index, initialize_detritus)
        }
        "oLava" => fluid::initialize_lava(e, &mut game.rng, game.generation_revision),
        object if handles(object) => particles::initialize_effect(game, index),
        _ => {}
    }
    if game.generation_revision == crate::GenerationRevision::SourceClassicV2 {
        source_create_variables(&mut game.world.entities[index]);
    }
}

/// Runtime `instance_create` runs synchronously in the source revision. Keep
/// the historical adapter's raw birth behavior for saved V1 replays.
pub(crate) fn spawn_runtime_object(game: &mut Game, object: &str, pos: Vec2) -> u64 {
    if game.generation_revision == crate::GenerationRevision::SourceClassicV2 {
        game.spawn(object, pos)
    } else {
        game.world.spawn(object, pos)
    }
}

/// Explicit dynamic variables assigned by Classic Create events. Keep these
/// on the source revision so historical snapshots retain their old projection.
fn source_create_variables(entity: &mut Entity) {
    initialize_source_drawn_sprite_create(entity);
    let defaults = catalog::create_defaults(&entity.object);
    // Both parent Creates replace the DrawnSprite placeholder. Their explicit
    // child type, if any, is already resolved by the bundled catalog.
    if catalog::is_any_a(&entity.object, &["oEnemy", "oItem"]) {
        entity.text.insert(
            "type".into(),
            crate::items::explosives::source_type_for_object(&entity.object).to_owned(),
        );
        entity.set_default("active", 1.0);
    }
    if defaults.solid {
        entity.text.insert("type".into(), "None".into());
    }
    crate::creation::initialize_source_exit_create(entity);
    crate::creation::initialize_source_jungle_market(entity);
    match entity.object.as_str() {
        "oBall" | "oBall2" => return initialize_source_ball_create(entity),
        "oBigTreasure" => return initialize_source_big_treasure_create(entity),
        _ if defaults.active => initialize_source_motion_fields(entity),
        _ => {}
    }
    match entity.object.as_str() {
        "oBat" | "oGhost" | "oScarab" | "oPiranha" | "oJaws" | "oUFO" | "oDeadFish" => {
            entity.set_value("xAcc", 0.2);
            entity.set_value("yAcc", 0.2);
        }
        "oShopkeeper" | "oShopkeeper2" => {
            if let Some((width, height)) = catalog::sprite_dimensions(&entity.sprite) {
                entity.set_movement_bounds([2.0, 0.0, f64::from(width) - 2.0, f64::from(height)]);
            }
        }
        "oOlmec" => initialize_source_olmec_create(entity),
        "oShotgun" | "oKey" => {
            if entity.object == "oKey" {
                entity.set_value("active", 1.0);
                entity.set_value("cost", 0.0);
            }
            entity.set_movement_bounds([-4.0, -4.0, 4.0, 4.0]);
        }
        "oChest" | "oCrate" | "oLockedChest" | "oFlareCrate" => {
            initialize_source_crate_create(entity)
        }
        "oBones" | "oFakeBones" => {
            entity.set_value("yVel", entity.vel.y);
            entity.set_value("yAcc", 0.2);
        }
        "oDarkFall" => {
            entity.set_movement_bounds([0.0, 0.0, 16.0, 8.0]);
            entity.set_value("invincible", 0.0);
            entity.set_value("grav", 1.0);
            entity.set_value("timeFall", 20.0);
            entity.set_value("timeFallMax", 20.0);
        }
        "oSkull" => {
            entity.set_value("active", 1.0);
            entity.set_movement_bounds([-4.0, -4.0, 4.0, 4.0]);
            entity.set_value("breakPieces", 1.0);
            for field in ["x_acc", "y_acc", "colTop", "colLeft", "colRight", "colBot"] {
                entity.set_value(field, 0.0);
            }
        }
        _ if catalog::is_a(&entity.object, "oTreasure") => initialize_source_treasure(entity),
        _ => initialize_placement(entity),
    }
}

fn initialize_placement(entity: &mut Entity) {
    let label = match entity.object.as_str() {
        "oWater" | "oWaterSwim" => {
            entity.set_value("checked", 0.0);
            "Water"
        }
        "oSacAltarLeft" | "oSacAltarRight" => {
            entity.set_value("defile", 1.0);
            "Altar"
        }
        "oLava" => "Lava",
        "oDrip" => "Drip",
        "oLeaf" => "Leaf",
        "oAlienEject" => "Alien Eject",
        "oRope" | "oRopeTop" => "Rope",
        "oAlienBossTile" => "Alien Boss",
        "oGiantSpiderTile" => "Giant Spider",
        "oMegaMouthTile" => "Mega Mouth",
        "oTombLordTile" => "Tomb Lord",
        "oYetiKingTile" => "Yeti King",
        "oWhip" | "oWhipPre" => "Whip",
        "oSlash" | "oMachetePre" => "Machete",
        "oMattockHit" | "oMattockPre" => "Mattock",
        "oTemp" | "oArrowTrapLeft" | "oArrowTrapRight" | "oArrowTrapLeftLit"
        | "oArrowTrapRightLit" | "oArrowRepeaterL" | "oArrowRepeaterR" => "Arrow Trap",
        "oChain" | "oChain2" => "Chain",
        "oTree" | "oTreeTile" => "Tree",
        "oLeavesTile" => "Tree Leaves",
        "oTreeBranchTile" => "Tree Branch",
        "oMsgSign" => "Message Sign",
        _ if catalog::is_a(&entity.object, "oRubblePiece") => "None",
        _ => return,
    };
    entity.text.insert("type".into(), label.into());
}

fn initialize_source_treasure(entity: &mut Entity) {
    let Some(treasure) = treasure_definition(&entity.object) else {
        entity.text.entry("type".into()).or_insert("None".into());
        return;
    };
    entity.text.insert("type".into(), treasure.label.into());
    for field in [
        "gravity",
        "bounceFactor",
        "frictionFactor",
        "damage",
        "breakPieces",
    ] {
        entity.data.remove(field);
    }
    entity.set_default("myGrav", 0.6);
    entity.set_value("STATIC", 0.0);
    entity.set_value("ACTIVE", 1.0);
    let bounds @ [_, _, _, bottom] = collectible_bounds(&entity.object).expect("treasure bounds");
    entity.set_movement_bounds(bounds);
    entity.set_value("yOff", bottom);
}

fn initialize_source_olmec_create(entity: &mut Entity) {
    entity.set_movement_bounds([2.0, 0.0, 62.0, 64.0]);
    entity.set_image_speed(0.4);
    entity.state = -1;
    for (key, value) in [
        ("shopWall", 0.0),
        ("xVel", 0.0),
        ("yVel", 0.0),
        ("yDelta", -0.4),
        ("myGrav", 0.2),
        ("invincible", 1.0),
        ("viscidTop", 1.0),
        ("carryPlayer", 0.0),
        ("LEFT", 0.0),
        ("RIGHT", 1.0),
        ("START2", -2.0),
        ("START1", -1.0),
        ("IDLE", 0.0),
        ("BOUNCE", 1.0),
        ("RECOVER", 2.0),
        ("WALK", 3.0),
        ("DROWNING", 4.0),
        ("PREPARE", 5.0),
        ("SLAM", 6.0),
        ("CREATE", 7.0),
        ("DEAD", 99.0),
        ("status", -1.0),
        ("counter", 0.0),
        ("bounceCounter", 0.0),
        ("slammed", 0.0),
        ("view_hborder[0]", 0.0),
        ("view_vborder[0]", 0.0),
        ("view_yview[0]", 400.0),
    ] {
        entity.set_value(key, value);
    }
    entity.text.insert("view_object[0]".into(), "oOlmec".into());
}

pub(super) fn initialize_source_motion_fields(entity: &mut Entity) {
    entity.set_value("xVel", entity.vel.x);
    entity.set_value("yVel", entity.vel.y);
    entity.set_default("xAcc", 0.0);
    entity.set_default("yAcc", 0.0);
}

pub(super) fn source_uses_make_active(object: &str) -> bool {
    catalog::create_defaults(object).active
}

/// `oBigTreasure.Create` initializes a source item before the ending adapter
/// starts driving its motion. Keep these explicit fields synchronized with
/// the cinematic entity state used by the Rust step adapter.
pub(crate) fn initialize_source_big_treasure_create(entity: &mut Entity) {
    entity.text.insert("type".into(), "Big Treasure".into());
    entity.vel = Vec2::new(0.0, 0.0);
    initialize_source_motion_fields(entity);
    entity.set_movement_bounds([0.0, 0.0, 32.0, 32.0]);
    entity.set_value("myGrav", 0.6);
    entity.set_value("trigger", 1.0);
}

pub(crate) fn initialize_source_ball_create(entity: &mut Entity) {
    entity.text.insert("type".into(), "Ball".into());
    entity.set_default("blinkToggle", 0.0);
    initialize_source_motion_fields(entity);
    entity.set_movement_bounds([-5.0, -5.0, 5.0, 5.0]);
    entity.set_value("heavy", 1.0);
    entity.set_value("myGrav", 1.0);
}

pub(crate) fn initialize_source_ending_silhouette_create(entity: &mut Entity) {
    entity.vel = Vec2::new(-6.0, -8.0);
    entity.set_value("xVel", -6.0);
    entity.set_value("yVel", -8.0);
    entity.set_value("myGrav", 0.6);
}

/// Population cannot dispatch through Game::spawn; run the same explicit
/// source Create projection immediately after its fixed World::spawn defaults.
pub(crate) fn initialize_source_generated_create(entity: &mut Entity) {
    if !entity.begin_create("source_generated_create_initialized") {
        return;
    }
    source_create_variables(entity);
}

fn initialize_source_crate_create(entity: &mut Entity) {
    entity.set_value("active", 1.0);
    if matches!(entity.object.as_str(), "oChest" | "oCrate") {
        entity.set_value("yVel", 0.0);
    }
    entity.set_value("xAcc", 0.0);
    entity.set_value("yAcc", 0.2);
    entity.set_movement_bounds(collectible_bounds(&entity.object).expect("crate bounds"));
    entity.set_value("x_acc", 0.0);
    entity.set_value("y_acc", 0.2);
    entity.set_value("heavy", 1.0);
}

/// Inherited `oDrawnSprite.Create` assignments run for these explicit source
/// children and every `oRubblePiece` child. HistoricalV1 keeps its older
/// projection; SourceClassicV2 calls this before the child's own Create.
pub(crate) fn initialize_source_drawn_sprite_create(entity: &mut Entity) {
    if catalog::create_defaults(&entity.object).drawn_sprite
        || catalog::is_a(&entity.object, "oRubblePiece")
    {
        entity.text.entry("type".into()).or_default();
        entity.set_default("blinkToggle", 0.0);
    }
}

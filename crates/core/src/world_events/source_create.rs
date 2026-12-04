//! Fixed and synchronous Create projections for source world objects.
use crate::{Entity, Game, Vec2, catalog};

use super::{
    direct_terrain_create, fluid, handles, initialize_detritus, initialize_leaves, light,
    particles, psychic, temple,
};

/// Fixed Create defaults run synchronously before producer overrides.
pub(crate) fn init_entity(e: &mut Entity) {
    if e.value("world_create_initialized") != 0.0 {
        return;
    }
    e.data.insert("world_create_initialized".into(), 1.0);
    let speed = match e.object.as_str() {
        // Parentless oCavemanWorship owns only this Create assignment.
        "oCavemanWorship" => Some(0.25),
        "oPoof" | "oSmokePuff" | "oBurn" | "oFlareSpark" | "oFlameTrail" | "oSmallCollect"
        | "oLavaDrip" => Some(0.4),
        "oBloodSpark" | "oLamp" | "oLampRed" | "oTikiTorch" | "oHintHand" => Some(0.5),
        "oBloodTrail" | "oLaserExplode" | "oLaserTrail" | "oItemsGet" => Some(0.8),
        "oBubble" | "oLeaf" | "oPsychicCreateP" => Some(0.2),
        "oSplash" => Some(0.6),
        "oBlood" | "oBone" | "oFlame" => Some(0.3),
        "oLava" | "oPsychicCreate2" => Some(0.4),
        _ => None,
    };
    if let Some(speed) = speed {
        e.set_image_speed(speed);
    }
    if e.object == "oWeb" {
        // oWeb Create: life = 12; dying = false.
        e.data.insert("life".into(), 12.0);
        e.data.insert("dying".into(), 0.0);
    }
    if catalog::is_a(&e.object, "oDetritus") {
        e.data.insert("bounce".into(), 1.0);
    }
    match e.object.as_str() {
        "oBackdrop" => {
            // Classic Create puts authored backdrops behind the full scene.
            e.data.insert("depth".into(), 1_000_000_000.0);
        }
        "oForeground" => {
            // Classic Create places foreground overlays just above ordinary actors.
            e.data.insert("depth".into(), 1.0);
        }
        "oCape" => {
            // oCape Create assigns open=false; its default image_speed stays 1.
            e.data.insert("open".into(), 0.0);
        }
        "oHardBlock" | "oLavaSolid" => {
            // Both concrete source Creates override oSolid's false default.
            e.data.insert("invincible".into(), 1.0);
        }
        "oGrave" => {
            // Grave inherits DrawnSprite then Solid Create before its own roll.
            e.data.insert("blinkToggle".into(), 0.0);
            e.data.insert("invincible".into(), 0.0);
            e.data.insert("shopWall".into(), 0.0);
            e.data.insert("cleanDeath".into(), 0.0);
            e.text.insert("type".into(), "None".into());
            e.text.insert("treasure".into(), String::new());
        }
        "oRubbleDark" => {
            // oRubbleDark inherits oDrawnSprite Create before its own Create.
            e.data.insert("blinkToggle".into(), 0.0);
            e.text.insert("type".into(), String::new());
        }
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
            e.data.insert("gravity".into(), 0.01);
        }
        "oParaUsed" => {
            // oParaUsed Create sets yVel and yAcc for its fallen decoration Step.
            e.vel.y = 0.0;
            e.data.insert("gravity".into(), 0.2);
        }
        _ => {}
    }
    if catalog::is_a(&e.object, "oRubblePiece") {
        e.data.entry("gravity".into()).or_insert(0.6);
        e.data.insert("world_effect_initialized".into(), 1.0);
    }
    if matches!(e.object.as_str(), "oLamp" | "oLampRed" | "oTikiTorch") {
        light::initialize_emitter(e);
    }
}

/// World/RNG-only Create bodies shared by generated and runtime births.
pub(crate) fn create_local(
    context: &mut crate::creation::EntityCreateContext<'_>,
    entity: &mut Entity,
) {
    if entity.object == "oGrave" && entity.value("grave_create_initialized") == 0.0 {
        // oGrave Create: rand(1,5), then its literal sGrave2..sGrave6 switch.
        // Cemetery's possible sGraveAsh assignment follows this callback.
        entity.set_sprite(&format!("sGrave{}", context.rng.range(5) + 2));
        entity.data.insert("grave_create_initialized".into(), 1.0);
    }
}

/// Source Create for callers with the game RNG available.
pub(crate) fn create_instance(game: &mut Game, id: u64) {
    if direct_terrain_create::create(game, id) {
        return;
    }
    let Some(index) = game.world.entities.iter().position(|e| e.id == id) else {
        return;
    };
    let mut e = game.world.entities[index].clone();
    if game.generation_revision == crate::GenerationRevision::SourceClassicV2 {
        initialize_source_drawn_sprite_create(&mut e);
        crate::creation::initialize_source_jungle_market(&mut e);
    }
    create_local(
        &mut crate::creation::EntityCreateContext {
            world: &game.world,
            rng: &mut game.rng,
        },
        &mut e,
    );
    if e.object == "oTemple" {
        temple::create(game, id);
        return;
    }
    if e.object == "oLeaves" {
        let cemetery = game.flags.contains("cemetery") || game.flags.contains("cemetary");
        initialize_leaves(&mut game.world, id, cemetery);
        return;
    }
    if matches!(e.object.as_str(), "oPsychicCreateP" | "oPsychicCreate2") {
        psychic::initialize_psychic_create(game, &mut e);
    } else if catalog::is_a(&e.object, "oDetritus") {
        initialize_detritus(game, &mut e);
    } else if e.object == "oLava" {
        fluid::initialize_lava(game, &mut e);
    } else if handles(&e.object) {
        particles::initialize_effect(game, &mut e);
    }
    if game.generation_revision == crate::GenerationRevision::SourceClassicV2 {
        // Parent initialization may set inherited defaults first (for example
        // oDetritus sets type=""), then the concrete Create callback assigns
        // its own type. Apply the explicit source values after that chain.
        source_create_variables(&mut e);
        initialize_source_item_create(&mut e);
    }
    game.world.entities[index] = e;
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
    if catalog::is_a(&entity.object, "oEnemy") {
        // oEnemy inherits oDrawnSprite, then replaces its default type and
        // enables its own Step controller. Child Create events may refine the
        // type below.
        entity.text.insert("type".into(), "None".into());
        entity.data.entry("active".into()).or_insert(1.0);
        let source_type = crate::items::explosives::source_type_for_object(&entity.object);
        if source_type != "None" {
            entity.text.insert("type".into(), source_type);
        }
    }
    if catalog::is_a(&entity.object, "oItem") {
        // oItem Create replaces oDrawnSprite's empty type. Concrete item
        // Creates then assign their own pickup type, including ordinary items
        // such as Bow that are not initialized by a generation adapter.
        entity.text.insert(
            "type".into(),
            crate::items::explosives::source_type_for_object(&entity.object),
        );
        entity.data.entry("active".into()).or_insert(1.0);
    }
    if source_parent_create_inherited_by(&entity.object, "oSolid") {
        entity.text.insert("type".into(), "None".into());
    } else if catalog::is_a(&entity.object, "oTreasure") {
        // Treasure children already ran their Create projection, which writes
        // the type after oTreasure's inherited `None` assignment.
        entity.text.entry("type".into()).or_insert("None".into());
    }
    crate::creation::initialize_source_exit_create(entity);
    if source_uses_make_active(&entity.object) {
        initialize_source_motion_fields(entity);
    }
    // These child Create events assign acceleration directly; they do not
    // call SOURCE_CREATE_MAKE_ACTIVE, whose inherited motion defaults are 0.
    if matches!(
        entity.object.as_str(),
        "oBat" | "oGhost" | "oScarab" | "oPiranha" | "oJaws" | "oUFO" | "oDeadFish"
    ) {
        entity.data.insert("xAcc".into(), 0.2);
        entity.data.insert("yAcc".into(), 0.2);
    }
    // Own Create labels override the inherited type above.
    let label = match entity.object.as_str() {
        "oBigTreasure" => {
            initialize_source_big_treasure_create(entity);
            return;
        }
        "oOlmec" => {
            initialize_source_olmec_create(entity);
            return;
        }
        "oWater" | "oWaterSwim" => {
            entity.data.insert("checked".into(), 0.0);
            "Water"
        }
        "oShopkeeper" | "oShopkeeper2" => {
            if let Some((width, height)) = catalog::sprite_dimensions(&entity.sprite) {
                set_source_collision_bounds(
                    entity,
                    [2.0, 0.0, f64::from(width) - 2.0, f64::from(height)],
                );
            }
            "Shopkeeper"
        }
        "oSacAltarLeft" | "oSacAltarRight" => {
            entity.data.insert("defile".into(), 1.0);
            "Altar"
        }
        "oLava" => "Lava",
        "oRubble" | "oRubbleSmall" | "oLavaDrip" => "None",
        "oDrip" => "Drip",
        "oLeaf" => "Leaf",
        "oAlienEject" => "Alien Eject",
        "oSkull" => "Skull",
        "oRope" | "oRopeTop" => "Rope",
        "oLockedChest" => "Locked Chest",
        "oFlareCrate" => "Flare Crate",
        "oMagmaMan" => "Magma Man",
        "oAlien" => "Alien",
        "oAlienBoss" | "oAlienBossTile" => "Alien Boss",
        "oFireFrog" => "Fire Frog",
        "oFrog" => "Frog",
        "oGiantSpider" | "oGiantSpiderTile" => "Giant Spider",
        "oJaws" | "oMegaMouthTile" => "Mega Mouth",
        "oManTrap" => "ManTrap",
        "oMonkey" => "Monkey",
        "oPiranha" => "Piranha",
        "oSkeleton" => "Skeleton",
        "oSnake" => "Snake",
        "oSpider" => "Spider",
        "oTombLord" | "oTombLordTile" => "Tomb Lord",
        "oUFO" => "UFO",
        "oVampire" => "Vampire",
        "oYeti" | "oHawkman" => "Yeti",
        "oYetiKing" | "oYetiKingTile" => "Yeti King",
        "oGoldBar" => "Gold Bar",
        "oDiamond" => "Diamond",
        "oChest" => "Chest",
        "oCrate" => "Crate",
        "oKey" => "Key",
        "oShotgun" => "Shotgun",
        "oWhip" | "oWhipPre" => "Whip",
        "oSlash" | "oMachetePre" => "Machete",
        "oMattockHit" | "oMattockPre" => "Mattock",
        "oGoldBars" => "Gold Bars",
        "oEmerald" => "Emerald",
        "oSapphire" => "Sapphire",
        "oRuby" => "Ruby",
        "oGoldNugget" => "Gold Nugget",
        "oGoldChunk" => "Gold Chunk",
        "oEmeraldBig" => "Big Emerald",
        "oSapphireBig" => "Big Sapphire",
        "oRubyBig" => "Big Ruby",
        "oTemp" | "oArrowTrapLeft" | "oArrowTrapRight" | "oArrowTrapLeftLit"
        | "oArrowTrapRightLit" | "oArrowRepeaterL" | "oArrowRepeaterR" => "Arrow Trap",
        "oChain" | "oChain2" => "Chain",
        "oTree" | "oTreeTile" => "Tree",
        "oLeavesTile" => "Tree Leaves",
        "oTreeBranchTile" => "Tree Branch",
        "oMsgSign" => "Message Sign",
        "oCaveman" => "Caveman",
        _ if catalog::is_a(&entity.object, "oWater") => {
            entity.data.insert("checked".into(), 0.0);
            "Water"
        }
        _ if catalog::is_a(&entity.object, "oRubblePiece") => "None",
        _ => return,
    };
    entity.text.insert("type".into(), label.into());
}

/// Complete the RNG-free Create fields for source-generated item instances.
/// Runtime Create uses the same projection after the ordinary item adapter.
fn initialize_source_item_create(entity: &mut Entity) {
    match entity.object.as_str() {
        "oBall" | "oBall2" => initialize_source_ball_create(entity),
        "oGoldBar" | "oGoldNugget" | "oDiamond" | "oEmeraldBig" | "oSapphireBig" | "oRubyBig" => {
            initialize_source_treasure_motion(entity);
            set_source_collision_bounds(entity, [-4.0, -4.0, 4.0, 4.0]);
            entity.data.insert("yOff".into(), 4.0);
        }
        "oGoldBars" => {
            initialize_source_treasure_motion(entity);
            set_source_collision_bounds(entity, [-7.0, -8.0, 7.0, 8.0]);
            entity.data.insert("yOff".into(), 8.0);
        }
        "oGoldChunk" | "oEmerald" | "oSapphire" | "oRuby" => {
            initialize_source_treasure_motion(entity);
            set_source_collision_bounds(entity, [-2.0, -2.0, 2.0, 2.0]);
            entity.data.insert("yOff".into(), 2.0);
        }
        "oShotgun" => {
            initialize_source_motion_fields(entity);
            set_source_collision_bounds(entity, [-4.0, -4.0, 4.0, 4.0]);
        }
        "oKey" => {
            entity.data.insert("active".into(), 1.0);
            initialize_source_motion_fields(entity);
            set_source_collision_bounds(entity, [-4.0, -4.0, 4.0, 4.0]);
            entity.data.insert("cost".into(), 0.0);
        }
        "oChest" | "oCrate" => {
            initialize_source_crate_create(entity, 0.0);
            entity.data.insert("yVel".into(), 0.0);
            entity.data.insert("yAcc".into(), 0.2);
        }
        "oBones" | "oFakeBones" => {
            entity.data.insert("yVel".into(), entity.vel.y);
            entity.data.insert("yAcc".into(), 0.2);
        }
        "oDarkFall" => {
            set_source_collision_bounds(entity, [0.0, 0.0, 16.0, 8.0]);
            for (key, value) in [
                ("invincible", 0.0),
                ("grav", 1.0),
                ("timeFall", 20.0),
                ("timeFallMax", 20.0),
            ] {
                entity.data.insert(key.into(), value);
            }
        }
        "oSkull" => {
            entity.data.insert("active".into(), 1.0);
            for (key, value) in [
                ("collision_left", -4.0),
                ("collision_top", -4.0),
                ("collision_right", 4.0),
                ("collision_bottom", 4.0),
                ("x_acc", 0.0),
                ("y_acc", 0.0),
                ("breakPieces", 1.0),
                ("colTop", 0.0),
                ("colLeft", 0.0),
                ("colRight", 0.0),
                ("colBot", 0.0),
            ] {
                entity.data.insert(key.into(), value);
            }
        }
        "oLockedChest" => initialize_source_crate_create(entity, -2.0),
        "oFlareCrate" => initialize_source_crate_create(entity, 0.0),
        _ => {}
    }
}

fn initialize_source_treasure_motion(entity: &mut Entity) {
    initialize_source_motion_fields(entity);
    entity.data.remove("gravity");
    entity.data.remove("bounceFactor");
    entity.data.remove("frictionFactor");
    entity.data.remove("damage");
    entity.data.remove("breakPieces");
    entity.data.entry("myGrav".into()).or_insert(0.6);
    entity.text.insert(
        "type".into(),
        match entity.object.as_str() {
            "oGoldChunk" => "Gold Chunk",
            "oGoldNugget" => "Gold Nugget",
            "oGoldBar" => "Gold Bar",
            "oGoldBars" => "Gold Bars",
            "oEmerald" => "Emerald",
            "oEmeraldBig" => "Big Emerald",
            "oSapphire" => "Sapphire",
            "oSapphireBig" => "Big Sapphire",
            "oRuby" => "Ruby",
            "oRubyBig" => "Big Ruby",
            "oDiamond" => "Diamond",
            _ => unreachable!("source treasure motion requires a treasure"),
        }
        .into(),
    );
    for (name, value) in [("STATIC", 0.0), ("ACTIVE", 1.0)] {
        entity.data.insert(name.into(), value);
    }
}

fn initialize_source_olmec_create(entity: &mut Entity) {
    set_source_collision_bounds(entity, [2.0, 0.0, 62.0, 64.0]);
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
        entity.data.insert(key.into(), value);
    }
    entity.text.insert("view_object[0]".into(), "oOlmec".into());
}

pub(super) fn initialize_source_motion_fields(entity: &mut Entity) {
    entity.data.insert("xVel".into(), entity.vel.x);
    entity.data.insert("yVel".into(), entity.vel.y);
    entity.data.entry("xAcc".into()).or_insert(0.0);
    entity.data.entry("yAcc".into()).or_insert(0.0);
}

const SOURCE_CREATE_MAKE_ACTIVE: &[&str] = &[
    "oAlien",
    "oAlienBoss",
    "oAlienEject",
    "oAnkh",
    "oArrow",
    "oBall",
    "oBall2",
    "oBasketball",
    "oBlood",
    "oBone",
    "oBigTreasure",
    "oBomb",
    "oBombBag",
    "oBombBox",
    "oBoulder",
    "oBow",
    "oCapePickup",
    "oCaveman",
    "oCeilingTrap",
    "oChest",
    "oCompass",
    "oCrate",
    "oCrown",
    "oCrystalSkull",
    "oDamsel",
    "oDarkFall",
    "oDetritus",
    "oDiamond",
    "oDice",
    "oDoor",
    "oEmerald",
    "oEmeraldBig",
    "oFireFrog",
    "oFireFrogArmed",
    "oFireFrogBomb",
    "oFishBone",
    "oFlame",
    "oFlare",
    "oFlareCrate",
    "oFrog",
    "oGiantSpider",
    "oGiantSpiderHang",
    "oGloves",
    "oGoldBar",
    "oGoldBars",
    "oGoldChunk",
    "oGoldIdol",
    "oGoldNugget",
    "oHawkman",
    "oJar",
    "oJetpack",
    "oJordans",
    "oKapala",
    "oKey",
    "oLampItem",
    "oLampRedItem",
    "oLockedChest",
    "oMachete",
    "oMagma",
    "oMagmaMan",
    "oManTrap",
    "oMattock",
    "oMattockHead",
    "oMitt",
    "oMonkey",
    "oOlmec",
    "oOlmecDebris",
    "oParaPickup",
    "oPaste",
    "oPistol",
    "oRock",
    "oRope",
    "oRopeBag",
    "oRopePile",
    "oRopeThrow",
    "oRopeTop",
    "oRuby",
    "oRubyBig",
    "oSapphire",
    "oSapphireBig",
    "oSceptre",
    "oShopkeeper",
    "oShopkeeper2",
    "oShotgun",
    "oSkeleton",
    "oSkull",
    "oSmashTrap",
    "oSmashTrapLit",
    "oSnake",
    "oSpectacles",
    "oSpider",
    "oSpiderHang",
    "oSpikeShoes",
    "oSpringShoes",
    "oTeleporter",
    "oThwompTrap",
    "oTombLord",
    "oUdjatEye",
    "oVampire",
    "oWebCannon",
    "oYeti",
    "oYetiKing",
    "oZombie",
];

pub(super) fn source_uses_make_active(object: &str) -> bool {
    SOURCE_CREATE_MAKE_ACTIVE.contains(&object)
}

fn set_source_collision_bounds(entity: &mut Entity, bounds: [f64; 4]) {
    for (name, value) in [
        "collision_left",
        "collision_top",
        "collision_right",
        "collision_bottom",
    ]
    .into_iter()
    .zip(bounds)
    {
        entity.data.insert(name.into(), value);
    }
}

/// `oBigTreasure.Create` initializes a source item before the ending adapter
/// starts driving its motion. Keep these explicit fields synchronized with
/// the cinematic entity state used by the Rust step adapter.
pub(crate) fn initialize_source_big_treasure_create(entity: &mut Entity) {
    entity.text.insert("type".into(), "Big Treasure".into());
    entity.vel = Vec2::new(0.0, 0.0);
    initialize_source_motion_fields(entity);
    set_source_collision_bounds(entity, [0.0, 0.0, 32.0, 32.0]);
    entity.data.insert("myGrav".into(), 0.6);
    entity.data.insert("trigger".into(), 1.0);
}

pub(crate) fn initialize_source_ball_create(entity: &mut Entity) {
    entity.text.insert("type".into(), "Ball".into());
    entity.data.entry("blinkToggle".into()).or_insert(0.0);
    initialize_source_motion_fields(entity);
    set_source_collision_bounds(entity, [-5.0, -5.0, 5.0, 5.0]);
    entity.data.insert("heavy".into(), 1.0);
    entity.data.insert("myGrav".into(), 1.0);
}

pub(crate) fn initialize_source_ending_silhouette_create(entity: &mut Entity) {
    entity.vel = Vec2::new(-6.0, -8.0);
    entity.data.insert("xVel".into(), -6.0);
    entity.data.insert("yVel".into(), -8.0);
    entity.data.insert("myGrav".into(), 0.6);
}

/// Population cannot dispatch through Game::spawn; run the same explicit
/// source Create projection immediately after its fixed World::spawn defaults.
pub(crate) fn initialize_source_generated_create(entity: &mut Entity) {
    if entity.value("source_generated_create_initialized") != 0.0 {
        return;
    }
    initialize_source_drawn_sprite_create(entity);
    source_create_variables(entity);
    initialize_source_item_create(entity);
    crate::creation::initialize_source_jungle_market(entity);
    entity
        .data
        .insert("source_generated_create_initialized".into(), 1.0);
}

fn initialize_source_crate_create(entity: &mut Entity, collision_top: f64) {
    entity.data.insert("active".into(), 1.0);
    entity.data.insert("xVel".into(), entity.vel.x);
    entity.data.insert("yVel".into(), entity.vel.y);
    entity.data.insert("xAcc".into(), 0.0);
    entity.data.insert("yAcc".into(), 0.2);
    for (key, value) in [
        ("collision_left", -6.0),
        ("collision_top", collision_top),
        ("collision_right", 6.0),
        ("collision_bottom", 8.0),
        ("x_acc", 0.0),
        ("y_acc", 0.2),
        ("heavy", 1.0),
    ] {
        entity.data.insert(key.into(), value);
    }
}

/// Inherited `oDrawnSprite.Create` assignments run for these explicit source
/// children and every `oRubblePiece` child. HistoricalV1 keeps its older
/// projection; SourceClassicV2 calls this before the child's own Create.
pub(crate) fn initialize_source_drawn_sprite_create(entity: &mut Entity) {
    if source_parent_create_inherited_by(&entity.object, "oDrawnSprite")
        || catalog::is_a(&entity.object, "oRubblePiece")
    {
        entity.text.entry("type".into()).or_default();
        entity.data.entry("blinkToggle".into()).or_insert(0.0);
    }
}

pub(super) const SOURCE_CREATE_SKIPS_DRAWN_SPRITE: &[&str] = &[
    "oChain",
    "oChain2",
    "oEndPlat",
    "oEntrance",
    "oExit",
    "oKaliHead",
    "oLava",
    "oLeaves",
    "oLeavesTile",
    "oMsgSign",
    "oOlmec",
    "oPDummy6",
    "oPalmTreeScroll",
    "oPlayerSil",
    "oShrubScroll",
    "oTreasureSil",
    "oXGold",
    "oXMarket",
];
const SOURCE_CREATE_SKIPS_SOLID: &[&str] = &["oEndPlat", "oOlmec"];

/// Whether the object's Classic Create event chain reaches a parent's Create
/// body. Some descendants replace their own Create without `action_inherited`;
/// others inherit an intermediate Create that does not forward to this parent.
/// These exceptions come from the preserved Classic Create event XML.
fn source_parent_create_inherited_by(object: &str, parent: &str) -> bool {
    if !catalog::is_a(object, parent) {
        return false;
    }
    if parent == "oDrawnSprite" {
        !SOURCE_CREATE_SKIPS_DRAWN_SPRITE.contains(&object)
    } else if parent == "oSolid" {
        !SOURCE_CREATE_SKIPS_SOLID.contains(&object)
    } else {
        true
    }
}

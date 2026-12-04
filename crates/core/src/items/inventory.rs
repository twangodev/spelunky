use super::{explosives, weapons};
use crate::model::{Entity, Game};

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
        .find(|(name, _)| *name == item_type)
        .map(|(_, object)| *object)
}

pub(crate) fn object_type(object: &str) -> Option<&'static str> {
    HOLD_TYPES
        .iter()
        .find(|(_, kind)| *kind == object)
        .map(|(name, _)| *name)
}

/// Original Create type declarations for the two pickup parent families.
/// Resolve inheritance so corpses and aliases retain their original type;
/// unsupported scrHoldItem types are still remembered, then rejected there.
pub(crate) fn source_type(entity: &Entity) -> String {
    if let Some(item_type) = entity.text.get("type") {
        return item_type.clone();
    }
    source_type_for_object(&entity.object)
}

/// Resolve the value assigned by an object's own Create, ignoring the
/// inherited `oDrawnSprite` placeholder already stored on a fresh instance.
pub(crate) fn source_type_for_object(name: &str) -> String {
    let mut object = name;
    while !object.is_empty() {
        let item_type = match object {
            "oAlien" => Some("Alien"),
            "oAlienBoss" => Some("Alien Boss"),
            "oAnkh" => Some("Ankh"),
            "oBall" => Some("Ball"),
            "oBall2" => Some("Ball"),
            "oBasketball" => Some("Basketball"),
            "oBomb" => Some("Bomb"),
            "oBombBag" => Some("Bomb Bag"),
            "oBombBox" => Some("Bomb Box"),
            "oCapePickup" => Some("Cape"),
            "oCaveman" => Some("Caveman"),
            "oChest" => Some("Chest"),
            "oCompass" => Some("Compass"),
            "oCrate" => Some("Crate"),
            "oCrown" => Some("Crown"),
            "oCrystalSkull" => Some("Gold Idol"),
            "oDamsel" => Some("Damsel"),
            "oDice" => Some("Dice"),
            "oEnemy" => Some("None"),
            "oFireFrog" => Some("Fire Frog"),
            "oFireFrogArmed" => Some("Fire Frog"),
            "oFireFrogBomb" => Some("Fire Frog Bomb"),
            "oFlareCrate" => Some("Flare Crate"),
            "oFrog" => Some("Frog"),
            "oGiantSpider" => Some("Giant Spider"),
            "oGloves" => Some("Gloves"),
            "oGoldIdol" => Some("Gold Idol"),
            "oHawkman" => Some("Yeti"),
            "oItem" => Some("None"),
            "oJaws" => Some("Mega Mouth"),
            "oJetpack" => Some("Jetpack"),
            "oJordans" => Some("Jordans"),
            "oKapala" => Some("Kapala"),
            "oLampItem" => Some("Lamp"),
            "oLampRedItem" => Some("Lamp"),
            "oLockedChest" => Some("Locked Chest"),
            "oMagmaMan" => Some("Magma Man"),
            "oManTrap" => Some("ManTrap"),
            "oMitt" => Some("Mitt"),
            "oMonkey" => Some("Monkey"),
            "oParaPickup" => Some("Parachute"),
            "oPaste" => Some("Paste"),
            "oPiranha" => Some("Piranha"),
            "oRopeBag" => Some("Bomb Bag"),
            "oRopePile" => Some("Rope Pile"),
            "oRopeThrow" => Some("Rope"),
            "oShopkeeper" => Some("Shopkeeper"),
            "oSkeleton" => Some("Skeleton"),
            "oSnake" => Some("Snake"),
            "oSpectacles" => Some("Spectacles"),
            "oSpider" => Some("Spider"),
            "oSpikeShoes" => Some("Spike Shoes"),
            "oSpringShoes" => Some("Spring Shoes"),
            "oTombLord" => Some("Tomb Lord"),
            "oUFO" => Some("UFO"),
            "oUdjatEye" => Some("Udjat Eye"),
            "oVampire" => Some("Vampire"),
            "oYeti" => Some("Yeti"),
            "oYetiKing" => Some("Yeti King"),
            _ => object_type(object),
        };
        if let Some(item_type) = item_type {
            return item_type.to_owned();
        }
        object = crate::catalog::object(object)
            .map(|object| object.parent.as_str())
            .unwrap_or("");
    }
    "None".into()
}

pub(super) fn reset_balance_timer(game: &mut Game) {
    let maximum = game
        .player
        .data
        .get("whoaTimerMax")
        .copied()
        .unwrap_or(30.0);
    game.player.data.insert("whoaTimer".into(), maximum);
}

/// scrHoldItem runs Create synchronously and discards all former instance state.
pub(crate) fn hold_item_type(game: &mut Game, item_type: &str) {
    game.player.held = None;
    game.player.pickup_item_type.clear();
    let Some(object) = hold_object(item_type) else {
        return;
    };
    let id = game.spawn(object, game.player.pos);
    let entity = game.world.entity_mut(id).expect("fresh source held item");
    entity.held = true;
    entity.data.insert("cost".into(), 0.0);
    entity.data.insert("new".into(), 0.0);
    if object == "oBow" {
        entity.data.insert("bow_picked_up".into(), 1.0);
    }
    game.player.held = Some(id);
    game.player.pickup_item_type = item_type.to_owned();
    reset_balance_timer(game);
}

pub fn restore_stashed_item(game: &mut Game) {
    let item_type = game.player.pickup_item_type.clone();
    hold_item_type(game, &item_type);
}

pub(super) fn finish_held_release(game: &mut Game, released_type: &str) {
    if released_type == game.player.pickup_item_type {
        game.player.held = None;
        game.player.pickup_item_type.clear();
    } else {
        restore_stashed_item(game);
    }
}

/// Import the previous retained-ID save shape before any actor alarms run.
/// Invalid references clear bookkeeping only; unrelated actors remain intact.
pub(crate) fn migrate_legacy_stash(game: &mut Game) {
    let Some(reference) = game.player.data.remove("stash_id") else {
        // Previous saves without a reservation have only the ordinary held
        // actor. Its validated source type supplies the missing serde field.
        // Reserved Bomb/Rope and unmarked references never become a weapon.
        if game.player.pickup_item_type.is_empty() {
            if let Some(entity) = game.player.held.and_then(|id| game.world.entity(id)) {
                if entity.held && entity.value("stashed") == 0.0 {
                    if let Some(item_type) = object_type(&entity.object) {
                        game.player.pickup_item_type = item_type.to_owned();
                    }
                }
            }
        }
        return;
    };
    let legacy = game
        .world
        .entities
        .iter()
        .find(|entity| {
            reference.is_finite()
                && reference > 0.0
                && reference == entity.id as f64
                && entity.alive
                && entity.held
                && entity.value("stashed") > 0.0
                && object_type(&entity.object).is_some_and(|kind| kind == source_type(entity))
        })
        .map(|entity| (entity.id, source_type(entity)));
    let Some((id, item_type)) = legacy else {
        return;
    };
    if game.player.pickup_item_type.is_empty() {
        game.player.pickup_item_type = item_type;
    }
    let entity = game
        .world
        .entities
        .iter_mut()
        .find(|entity| entity.id == id)
        .unwrap();
    entity.data.insert("breakPieces".into(), 0.0);
    entity.held = false;
    entity.alive = false;
    entity.alarms = crate::dispatcher::unset_alarms();
    entity.data.remove("stashed");
    if game.player.held == Some(id) {
        game.player.held = None;
    }
}

enum ReservedSupply {
    Bomb,
    Rope,
}

fn reserve_supply(game: &mut Game, supply: ReservedSupply) {
    let object = match supply {
        ReservedSupply::Bomb => "oBomb",
        ReservedSupply::Rope => "oRopeThrow",
    };
    let id = game.spawn(object, game.player.pos);
    let paste = game.player.has("Paste");
    let entity = game.world.entity_mut(id).unwrap();
    explosives::init_entity(entity);
    entity.held = true;
    match supply {
        ReservedSupply::Bomb => {
            entity.data.insert("sticky".into(), f64::from(paste));
            game.player.bombs -= 1.0;
        }
        ReservedSupply::Rope => game.player.ropes -= 1.0,
    }
    game.player.held = Some(id);
    reset_balance_timer(game);
}

/// Cycle a free light item through reserved bomb, reserved rope, and the item.
pub fn cycle_inventory(game: &mut Game) {
    if !game.is_level()
        || !explosives::can_use_supply(game)
        || game.player.data.get("active").copied().unwrap_or(1.0) == 0.0
    {
        return;
    }
    let held = game.player.held.and_then(|id| game.world.entity(id));
    if let Some(entity) = held {
        if entity.sprite == "sBombArmed" {
            return;
        }
        if entity.sprite == "sBomb" || entity.sprite == "sRopeEnd" {
            let returning_bomb = entity.sprite == "sBomb";
            game.world.entity_mut(entity.id).unwrap().alive = false;
            game.player.held = None;
            if returning_bomb {
                game.player.bombs += 1.0;
                if game.player.ropes > 0.0 {
                    reserve_supply(game, ReservedSupply::Rope);
                } else {
                    restore_stashed_item(game);
                }
            } else {
                game.player.ropes += 1.0;
                restore_stashed_item(game);
            }
            return;
        }
        if entity.value("heavy") != 0.0
            || entity.value("cost") != 0.0
            || (game.player.bombs <= 0.0 && game.player.ropes <= 0.0)
        {
            return;
        }
        game.player.pickup_item_type = source_type(entity);
        let id = entity.id;
        // Player Step1040: fire while the original Bow is still held, before
        // destruction and before this frame's later bow charging branch.
        if entity.object == "oBow" {
            weapons::fire_bow_on_drop(game);
        }
        game.world
            .entity_mut(id)
            .unwrap()
            .data
            .insert("breakPieces".into(), 0.0);
        super::break_item(game, id);
    }
    if game.player.bombs > 0.0 {
        reserve_supply(game, ReservedSupply::Bomb);
    } else if game.player.ropes > 0.0 {
        reserve_supply(game, ReservedSupply::Rope);
    }
}

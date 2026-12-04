//! RNG-free inherited Create bodies for terrain's Gold Nugget, three Big gems and nineteen
//! Underground-set items. The caller still owns post-Create sale overrides.
use super::collectibles::treasure_definition;
use crate::Entity;
use crate::economy::classic_pickup_price;

pub(super) fn initialize(entity: &mut Entity, has_spectacles: bool) {
    if !matches!(
        entity.object.as_str(),
        "oGoldNugget" | "oLampItem" | "oLampRedItem"
    ) {
        initialize_source_jungle(entity, has_spectacles);
    }
}

pub(super) fn initialize_source_jungle(entity: &mut Entity, has_spectacles: bool) {
    let treasure_can_collect = match entity.object.as_str() {
        "oGoldNugget" => Some(true),
        "oSapphireBig" | "oEmeraldBig" | "oRubyBig" => Some(false),
        _ => None,
    };
    let item = match entity.object.as_str() {
        "oLampItem" | "oLampRedItem" => ("Lamp", "", ""),
        "oJetpack" => ("Jetpack", "", "JETPACK FOR $"),
        "oCapePickup" => ("Cape", "", "A CAPE FOR $"),
        "oShotgun" => ("Shotgun", "", "A SHOTGUN FOR $"),
        "oMattock" => ("Mattock", "", "A MATTOCK FOR $"),
        "oTeleporter" => ("Teleporter", "", "A TELEPORTER FOR $"),
        "oGloves" => ("Gloves", "CLIMBING GLOVES", "CLIMBING GLOVES FOR $"),
        "oSpectacles" => ("Spectacles", "", "SPECTACLES FOR $"),
        "oWebCannon" => ("Web Cannon", "", "A WEB CANNON FOR $"),
        "oPistol" => ("Pistol", "", "A PISTOL FOR $"),
        "oMitt" => ("Mitt", "PITCHER'S MITT", "PITCHER'S MITT FOR $"),
        "oPaste" => ("Paste", "BOMB PASTE", "BOMB PASTE FOR $"),
        "oSpringShoes" => ("Spring Shoes", "SPRINGY SHOES", "SPRINGY SHOES FOR $"),
        "oSpikeShoes" => ("Spike Shoes", "", "SPIKE SHOES FOR $"),
        "oMachete" => ("Machete", "", "A MACHETE FOR $"),
        "oBombBox" => ("Bomb Box", "A BOX OF 12 BOMBS", "A BOX OF 12 BOMBS FOR $"),
        "oBow" => ("Bow", "BOW AND ARROWS", "BOW AND ARROWS FOR $"),
        "oCompass" => ("Compass", "", "A COMPASS FOR $"),
        "oParaPickup" => ("Parachute", "", "A PARACHUTE FOR $"),
        "oRopePile" => ("Rope Pile", "", "EXTRA ROPE FOR $"),
        "oRopeBag" => ("Bomb Bag", "", ""),
        _ => {
            if treasure_can_collect.is_none() {
                return;
            }
            ("", "", "")
        }
    };
    if entity.value("source_pickup_create_initialized") != 0.0 {
        return;
    }
    entity
        .data
        .insert("source_pickup_create_initialized".into(), 1.0);
    // oDrawnSprite -> oTreasure/oItem, then the selected object's own Create.
    entity.data.insert("blinkToggle".into(), 0.0);
    entity.held = false;
    for (name, value) in [
        ("LEFT", 18.0),
        ("RIGHT", 19.0),
        ("myGrav", 0.6),
        ("trigger", 0.0),
    ] {
        entity.data.insert(name.into(), value);
    }
    // Every selected child calls makeActive: this initializes motion fields,
    // rather than activating a GameMaker instance or its engine registration.
    entity.vel = Default::default();
    for name in ["xVel", "yVel", "xAcc", "yAcc"] {
        entity.data.insert(name.into(), 0.0);
    }
    if let Some(can_collect) = treasure_can_collect {
        let treasure = treasure_definition(&entity.object).expect("known buried treasure");
        entity.text.insert("type".into(), treasure.label.into());
        entity.state = 1;
        for (name, value) in [
            ("value", f64::from(treasure.value)),
            ("canCollect", f64::from(can_collect)),
            ("yOff", 4.0),
            ("STATIC", 0.0),
            ("ACTIVE", 1.0),
        ] {
            entity.data.insert(name.into(), value);
        }
        // Gold Nugget has no own Alarm write; Big gems delay collection.
        if !can_collect {
            entity.alarms[0] = 20;
        }
    } else {
        for name in [
            "armed",
            "trigger",
            "safe",
            "value",
            "colBot",
            "bloodless",
            "forSale",
            "stolen",
            "inDiceHouse",
            "cimg",
            "stuck",
            "sticky",
            "enemyID",
            "stickyXDiff",
            "stickyYDiff",
        ] {
            entity.data.insert(name.into(), 0.0);
        }
        for (name, value) in [
            ("active", 1.0),
            ("new", 1.0),
            ("DUCKING", 12.0),
            ("canPickUp", 1.0),
            ("bounceFactor", 0.5),
            ("frictionFactor", 0.3),
            ("breakPieces", 1.0),
            ("depth", if has_spectacles { 51.0 } else { 101.0 }),
            (
                "heavy",
                f64::from(matches!(entity.object.as_str(), "oJetpack" | "oBombBox")),
            ),
        ] {
            entity.data.insert(name.into(), value);
        }
        let (kind, description, purchase) = item;
        let cost = classic_pickup_price(&entity.object);
        entity.text.insert("type".into(), kind.into());
        entity.text.insert("shopDesc".into(), description.into());
        if matches!(entity.object.as_str(), "oLampItem" | "oLampRedItem") {
            entity.data.insert("trigger".into(), 1.0);
            entity.data.insert("heavy".into(), 1.0);
            entity.data.insert("value".into(), 1000.0);
        } else if entity.object != "oRopeBag" {
            entity
                .text
                .insert("buyMessage".into(), format!("{purchase}{cost:.0}."));
        }
        entity.data.insert("cost".into(), cost);
        if entity.object == "oRopeBag" {
            for (name, value) in [
                ("bboxLeft", -4.0),
                ("bboxTop", -6.0),
                ("bboxRight", 4.0),
                ("bboxBottom", 6.0),
            ] {
                entity.data.insert(name.into(), value);
            }
        }
        if entity.object == "oBow" {
            entity.set_image_speed(0.0);
        }
    }
}

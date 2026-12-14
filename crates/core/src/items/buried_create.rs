//! RNG-free inherited Create bodies for terrain's Gold Nugget, three Big gems and nineteen
//! Underground-set items. The caller still owns post-Create sale overrides.
use super::collectibles::treasure_definition;
use crate::Entity;
use crate::enemies::shop_dialogue::pickup_buy_message;

pub(crate) fn initialize_terrain_child(entity: &mut Entity, has_spectacles: bool) {
    if !matches!(
        entity.object.as_str(),
        "oGoldNugget" | "oLampItem" | "oLampRedItem"
    ) {
        initialize_source_jungle_child(entity, has_spectacles);
    }
}

pub(crate) fn initialize_source_jungle_child(entity: &mut Entity, has_spectacles: bool) {
    let treasure_can_collect = match entity.object.as_str() {
        "oGoldNugget" => Some(true),
        "oSapphireBig" | "oEmeraldBig" | "oRubyBig" => Some(false),
        _ => None,
    };
    let has_shop_description = match entity.object.as_str() {
        "oGloves" | "oMitt" | "oPaste" | "oSpringShoes" | "oBombBox" | "oBow" => true,
        "oLampItem" | "oLampRedItem" | "oJetpack" | "oCapePickup" | "oShotgun" | "oMattock"
        | "oTeleporter" | "oSpectacles" | "oWebCannon" | "oPistol" | "oSpikeShoes" | "oMachete"
        | "oCompass" | "oParaPickup" | "oRopePile" | "oRopeBag" => false,
        _ if treasure_can_collect.is_some() => false,
        _ => return,
    };
    if entity.value("source_pickup_create_initialized") != 0.0 {
        return;
    }
    entity.set_value("source_pickup_create_initialized", 1.0);
    // oDrawnSprite -> oTreasure/oItem, then the selected object's own Create.
    entity.set_value("blinkToggle", 0.0);
    entity.held = false;
    for (name, value) in [
        ("LEFT", 18.0),
        ("RIGHT", 19.0),
        ("myGrav", 0.6),
        ("trigger", 0.0),
    ] {
        entity.set_value(name, value);
    }
    // Every selected child calls makeActive: this initializes motion fields,
    // rather than activating a GameMaker instance or its engine registration.
    entity.vel = Default::default();
    for name in ["xVel", "yVel", "xAcc", "yAcc"] {
        entity.set_value(name, 0.0);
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
            entity.set_value(name, value);
        }
        // Gold Nugget has no own Alarm write; Big gems delay collection.
        if !can_collect {
            entity.alarms[0] = 20;
        }
    } else {
        for name in [
            "armed",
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
            entity.set_value(name, 0.0);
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
            entity.set_value(name, value);
        }
        let defaults = crate::catalog::create_defaults(&entity.object);
        let cost = f64::from(defaults.price);
        let kind = defaults.item_type.expect("buried item type");
        let description = if has_shop_description {
            defaults.description.expect("buried item description")
        } else {
            ""
        };
        entity.text.insert("type".into(), kind.into());
        entity.text.insert("shopDesc".into(), description.into());
        if matches!(entity.object.as_str(), "oLampItem" | "oLampRedItem") {
            entity.set_value("trigger", 1.0);
            entity.set_value("heavy", 1.0);
            entity.set_value("value", 1000.0);
        } else if entity.object != "oRopeBag" {
            entity.text.insert(
                "buyMessage".into(),
                pickup_buy_message(&entity.object, cost),
            );
        }
        entity.set_value("cost", cost);
        if entity.object == "oRopeBag" {
            entity.set_item_bounds([-4.0, -6.0, 4.0, 6.0]);
        }
        if entity.object == "oBow" {
            entity.set_image_speed(0.0);
        }
    }
}

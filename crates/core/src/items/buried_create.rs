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

enum Pickup {
    Treasure { can_collect: bool },
    Lamp,
    RopeBag,
    DescribedStock,
    Stock,
}

pub(crate) fn initialize_source_jungle_child(entity: &mut Entity, has_spectacles: bool) {
    use Pickup::*;
    let pickup = match entity.object.as_str() {
        "oGoldNugget" => Treasure { can_collect: true },
        "oSapphireBig" | "oEmeraldBig" | "oRubyBig" => Treasure { can_collect: false },
        "oLampItem" | "oLampRedItem" => Lamp,
        "oRopeBag" => RopeBag,
        "oGloves" | "oMitt" | "oPaste" | "oSpringShoes" | "oBombBox" | "oBow" => DescribedStock,
        "oJetpack" | "oCapePickup" | "oShotgun" | "oMattock" | "oTeleporter" | "oSpectacles"
        | "oWebCannon" | "oPistol" | "oSpikeShoes" | "oMachete" | "oCompass" | "oParaPickup"
        | "oRopePile" => Stock,
        _ => return,
    };
    if !entity.begin_create("source_pickup_create_initialized") {
        return;
    }
    // oDrawnSprite -> oTreasure/oItem, then the selected object's own Create.
    entity.held = false;
    entity.vel = Default::default();
    entity.set_value("LEFT", 18.0);
    entity.set_value("RIGHT", 19.0);
    entity.set_value("myGrav", 0.6);
    for field in ["blinkToggle", "trigger", "xVel", "yVel", "xAcc", "yAcc"] {
        entity.set_value(field, 0.0);
    }
    if let Treasure { can_collect } = pickup {
        let treasure = treasure_definition(&entity.object).expect("known buried treasure");
        entity.text.insert("type".into(), treasure.label.into());
        entity.state = 1;
        entity.set_value("value", f64::from(treasure.value));
        entity.set_value("canCollect", f64::from(can_collect));
        entity.set_value("yOff", 4.0);
        entity.set_value("STATIC", 0.0);
        entity.set_value("ACTIVE", 1.0);
        // Gold Nugget has no own Alarm write; Big gems delay collection.
        if !can_collect {
            entity.alarms[0] = 20;
        }
        return;
    }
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
    for field in ["active", "new", "canPickUp", "breakPieces"] {
        entity.set_value(field, 1.0);
    }
    let heavy = matches!(entity.object.as_str(), "oJetpack" | "oBombBox") || matches!(pickup, Lamp);
    entity.set_value("heavy", f64::from(heavy));
    entity.set_value("DUCKING", 12.0);
    entity.set_value("bounceFactor", 0.5);
    entity.set_value("frictionFactor", 0.3);
    entity.set_value("depth", super::inherited_item_depth(has_spectacles));
    let defaults = crate::catalog::create_defaults(&entity.object);
    let cost = f64::from(defaults.price);
    entity.set_value("cost", cost);
    let kind = defaults.item_type.expect("buried item type");
    let description = if matches!(pickup, DescribedStock) {
        defaults.description.expect("buried item description")
    } else {
        ""
    };
    entity.text.insert("type".into(), kind.into());
    entity.text.insert("shopDesc".into(), description.into());
    match pickup {
        Lamp => {
            entity.set_value("trigger", 1.0);
            entity.set_value("value", 1000.0);
        }
        RopeBag => entity.set_item_bounds([-4.0, -6.0, 4.0, 6.0]),
        _ => {
            entity.text.insert(
                "buyMessage".into(),
                pickup_buy_message(&entity.object, cost),
            );
            if entity.object == "oBow" {
                entity.set_image_speed(0.0);
            }
        }
    }
}

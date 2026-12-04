//! oTempleFake's own Step and the synchronous oTemple Create it invokes.
use crate::generation::BuriedTreasure;
use crate::{Entity, Game, Vec2};

pub(super) fn create(game: &mut Game, id: u64) {
    let Some(entity) = game.world.entity_mut(id) else {
        return;
    };
    if entity.value("runtime_temple_created") != 0.0 {
        return;
    }
    // oDrawnSprite Create, then oSolid Create, then oTemple Create. These run
    // before the child random draws and any nested synchronous item Create.
    entity.data.insert("blinkToggle".into(), 0.0);
    entity.data.insert("invincible".into(), 0.0);
    entity.data.insert("shopWall".into(), 0.0);
    entity.data.insert("cleanDeath".into(), 0.0);
    entity.text.insert("type".into(), "None".into());
    entity.text.insert("treasure".into(), String::new());
    entity.data.insert("runtime_temple_created".into(), 1.0);
    let origin = entity.pos;
    let roll = game.rng.range(100) + 1;
    game.world
        .entity_mut(id)
        .unwrap()
        .data
        .insert("n".into(), f64::from(roll));
    let city = game.flags.contains("cityOfGold") || game.flags.contains("city_of_gold");
    let sprite = if city {
        Some("sGTemple")
    } else if roll < 20 {
        Some("sTempleGold")
    } else if roll < 30 {
        Some("sTempleGoldBig")
    } else {
        None
    };
    if let Some(sprite) = sprite {
        game.world.entity_mut(id).unwrap().set_sprite(sprite);
        return;
    }
    if !game.is_level()
        || origin.x <= 1.0
        || origin.y <= 1.0
        || origin.x >= game.world.width as f64 * 16.0 - 16.0
        || origin.y >= game.world.height as f64 * 16.0 - 16.0
    {
        return;
    }
    let Some(treasure) = BuriedTreasure::roll(&mut game.rng, "oTemple") else {
        return;
    };
    let (object, dx, dy) = treasure.spawn_spec();
    let child = game.spawn(object, Vec2::new(origin.x + 8.0 + dx, origin.y + 8.0 + dy));
    if matches!(treasure, BuriedTreasure::Underground(_))
        && let Some(item) = game.world.entity_mut(child)
    {
        item.data.insert("cost".into(), 0.0);
        item.data.insert("forSale".into(), 0.0);
    }
}

pub(super) fn fake_step(game: &mut Game, fake: &mut Entity) {
    let probe = Vec2::new(fake.pos.x + 8.0, fake.pos.y + 8.0);
    let door = super::point_family(game, probe, "oDoor");
    if !door {
        // instance_create returns only after inherited/nested Create callbacks;
        // the old fake remains alive during those callbacks. It has no parent
        // and no Destroy event, so its retirement does not request checkWater.
        game.spawn("oTemple", fake.pos);
        fake.alive = false;
    }
}

#[cfg(test)]
#[path = "temple_tests.rs"]
mod tests;

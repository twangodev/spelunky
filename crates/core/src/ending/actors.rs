use crate::{
    characters::{Character, selected},
    collision_queries::solid_mask,
    model::{Entity, Game, GenerationRevision, InputFrame, Rect, Vec2},
};

use super::{
    EndingKind, EndingStage, EndingState,
    controller::reveal_summary,
    credits,
    rooms::{enter, set_menu},
    selected_sprite, transition,
};

fn running_sprite(character: Character) -> &'static str {
    match character {
        Character::Explorer => "sRunLeft",
        Character::Damsel => "sDamselRunL",
        Character::TunnelMan => "sTunnelRunL",
    }
}

pub(super) fn init_actor(game: &mut Game, s: &mut EndingState, id: u64) {
    let character = selected(game);
    let damsel = character == Character::Damsel;
    let source = game.generation_revision == GenerationRevision::SourceClassicV2;
    let Some(e) = game.world.entity_mut(id) else {
        return;
    };
    // Authored lava keeps its room Create speed through ending initialization.
    e.set_image_speed(match e.object.as_str() {
        "oSprite" => 0.,
        "oVolcanoFlame" => 0.3,
        "oLava" | "oPoof" | "oBurn" => 0.4,
        "oDamselKiss" | "oCamel" | "oCaravan" | "oWalDamsel" => 0.5,
        _ => 1.,
    });
    match e.object.as_str() {
        "oPDummy" | "oPDummy2" | "oPDummy6" => {
            let sprite = if e.object == "oPDummy6" {
                character.idle_sprite()
            } else {
                running_sprite(character)
            };
            e.sprite = sprite.into();
            e.facing = if e.object == "oPDummy" { 1 } else { -1 };
            e.text.insert("pickup_item".into(), s.pickup_item.clone());
        }
        "oDamselKiss" => {
            e.sprite = if damsel { "sStandLeft" } else { "sDamselLeft" }.into();
            e.facing = -1;
        }
        "oBigTreasure" => {
            if source {
                crate::world_events::initialize_source_big_treasure_create(e);
            }
            e.set_value("gravity", 0.6);
        }
        "oBall2" => {
            crate::items::init_entity(e);
            e.set_item_bounds([-5.0, -5.0, 5.0, 5.0]);
            for (key, value) in [("heavy", 1.), ("gravity", 1.), ("depth", 101.)] {
                e.set_value(key, value);
            }
            if source {
                crate::world_events::initialize_source_ball_create(e);
            }
        }
        "oPlayerSil" | "oTreasureSil" => {
            e.vel = Vec2::new(-6., -8.);
            e.set_value("gravity", 0.6);
            if source {
                crate::world_events::initialize_source_ending_silhouette_create(e);
            }
        }
        "oCamel" => {
            if damsel {
                e.sprite = "sCamelDamsel".into();
            } else if character == Character::TunnelMan {
                e.sprite = "sCamelTunnel".into();
            }
        }
        "oCaravan" if game.data.get("damsels").is_some_and(|&saves| saves > 0.0) => {
            e.sprite = if damsel { "sCaravan3" } else { "sCaravan2" }.into();
        }
        "oVolcanoFlame" => {
            e.vel = Vec2::new(
                game.rng.unit() * 4. - game.rng.unit() * 4.,
                -1. - game.rng.unit() * 2.,
            );
            let gravity = f64::from(1 + game.rng.range(6)) * 0.1;
            e.set_value("gravity", gravity);
        }
        "oBurn" => e.vel.y = -0.1,
        "oHeart" => {
            alarm(s, id, 0, 30);
        }
        "oBGEnd3" => {
            e.pos.x -= 64.;
            e.previous_pos = e.pos;
            e.set_value("x_off", -64.);
        }
        "oIntroBG" => {
            // oIntroBG Create initializes xOff before the Credits1 Step pins
            // the sprite to the view. Credits1 creates it at x=-120, but
            // its first source Step moves it to view_xview + xOff (zero).
            e.set_value("x_off", 0.);
        }
        "oLavaSpray" => {
            e.set_value("y_acc", 0.);
        }
        "oBricks" | "oGame" | "oEnd" | "oEnd2" | "oEnd3" | "oEndCustom" | "oTransition"
        | "oCredits1" | "oCredits2" => {
            e.set_value("hidden", 1.);
        }
        _ => {}
    }
    if let Some(night) = credits::scenery_night_sprite(&e.object) {
        e.set_value("scroll", 0.);
        if s.kind == EndingKind::TitleCredits {
            e.sprite = night.into();
        }
    }
    if e.object.starts_with("oPDummy") {
        e.set_value("image_xscale", if e.facing > 0 { -1. } else { 1. });
    }
}
pub(super) fn spawn(game: &mut Game, s: &mut EndingState, object: &str, pos: Vec2) -> u64 {
    let id = game.world.spawn(object, pos);
    if game.generation_revision == GenerationRevision::SourceClassicV2
        && let Some(actor) = game.world.entity_mut(id)
    {
        match object {
            "oPDummy5" | "oCape" | "oDamselKiss" | "oHeart" | "oPoof" | "oPDummy2" | "oBurn"
            | "oSprite" | "oDesertScroll" | "oDesertScroll2" => {
                crate::world_events::initialize_source_drawn_sprite_create(actor);
            }
            "oChain2" => {
                // The producer replaces linkVal after instance_create, but
                // the source object's own Create starts it at two.
                actor.text.insert("type".into(), "Chain".into());
                actor.set_value("linkVal", 2.);
            }
            _ => {}
        }
    }
    init_actor(game, s, id);
    id
}

pub(super) fn add_carry_ornaments(game: &mut Game, s: &mut EndingState) {
    let Some(pos) = game.world.first_stored("oPDummy").map(|e| e.pos) else {
        return;
    };
    if game.player.has("Cape") {
        spawn(game, s, "oCape", Vec2::default());
    }
    if game.value("kali_punish") >= 2. {
        spawn(game, s, "oBall2", Vec2::new(pos.x, pos.y + 2.));
        for link in 1..=4 {
            let id = spawn(game, s, "oChain2", pos);
            game.world
                .entity_mut(id)
                .unwrap()
                .set_value("linkVal", link as f64);
        }
    }
}
fn alarm(s: &mut EndingState, id: u64, index: usize, value: i32) {
    s.actor_alarms.entry(id).or_insert([-1; 12])[index] = value;
}

pub(super) fn actor_alarm(game: &mut Game, s: &mut EndingState, id: u64, i: usize) {
    let character = selected(game);
    let Some(actor) = game.world.entity_mut(id) else {
        return;
    };
    let pos = actor.pos;
    match actor.object.as_str() {
        "oPDummy" => match i {
            0 => alarm(s, id, 1, 100),
            1 => {
                if let Some(chest) = game.world.first_stored_mut("oBigChest") {
                    chest.sprite = "sBigChestOpen".into();
                    let pos = chest.pos;
                    let treasure = spawn(game, s, "oBigTreasure", pos);
                    let treasure = game.world.entity_mut(treasure).unwrap();
                    treasure.vel = Vec2::new(-3., -4.);
                    if game.generation_revision == GenerationRevision::SourceClassicV2 {
                        treasure.set_value("xVel", -3.0);
                        treasure.set_value("yVel", -4.0);
                    }
                }
                game.sound("sndClick", pos);
                alarm(s, id, 2, 20);
            }
            2 => actor.state = 3,
            3 => {
                if let Some(pos) = game.world.first_stored("oEndPlat").map(|e| e.pos) {
                    spawn(game, s, "oLavaSpray", Vec2::new(pos.x, pos.y + 30.));
                }
                game.set_value("shake", 9999.);
                alarm(s, id, 4, 10);
            }
            4 => {
                if let Some(e) = game.world.first_stored_mut("oLavaSpray") {
                    e.set_value("y_acc", -0.1);
                }
            }
            5 => {
                actor.state = 0;
                actor.sprite = running_sprite(character).into();
            }
            _ => {}
        },
        "oPDummy2" => match i {
            0 => {
                let drop = Vec2::new(160., -32.);
                spawn(game, s, "oBigTreasure", drop);
                game.sound("sndTFall", drop);
            }
            1 => actor.sprite = character.idle_sprite().into(),
            2 => {
                s.stage = EndingStage::Summary;
                reveal_summary(game, s);
            }
            _ => {}
        },
        "oLavaSpray" if i == 0 => enter(game, s, EndingStage::Volcano, "rEnd2"),
        "oHeart" if i == 0 => actor.alive = false,
        _ => {}
    }
}

pub(super) fn object_at(game: &Game, point: Vec2, object: &str) -> bool {
    let tx = (point.x / 16.).floor() as i32;
    let ty = (point.y / 16.).floor() as i32;
    game.world
        .tile(tx, ty)
        .is_some_and(|t| crate::catalog::is_a(&t.object, object))
        || game.world.entities.iter().any(|e| {
            e.alive && crate::catalog::is_a(&e.object, object) && e.sprite_bounds().contains(point)
        })
}
pub(super) fn actor_step(game: &mut Game, s: &mut EndingState, e: &mut Entity, input: &InputFrame) {
    match e.object.as_str() {
        "oPDummy" => dummy_step(game, s, e),
        "oPDummy2" => landing_step(game, s, e),
        "oPDummy5" => {
            e.pos += e.vel;
            if e.pos.y < -32. {
                s.fade_out = true;
            }
        }
        "oBigTreasure" => treasure_step(game, s, e),
        "oBall2" => {
            crate::items::tick_single_item_body(game, e);
            if e.data.contains_key("myGrav") {
                e.set_value("xVel", e.vel.x);
                e.set_value("yVel", e.vel.y);
            }
            crate::traps::tether_ball_to_dummy(game, e);
        }
        "oLavaSpray" => {
            e.pos.y += e.vel.y;
            if e.vel.y > -6. {
                e.vel.y += e.value("y_acc");
            }
            if object_at(game, Vec2::new(e.pos.x, e.pos.y - 1.), "oEndPlat") {
                let source = game.generation_revision == GenerationRevision::SourceClassicV2;
                for carried in &mut game.world.entities {
                    if !matches!(
                        carried.object.as_str(),
                        "oEndPlat" | "oPDummy" | "oBigTreasure"
                    ) {
                        continue;
                    }
                    carried.vel.y = e.vel.y;
                    if source {
                        carried.set_value("yVel", e.vel.y);
                    }
                    if carried.object == "oBigTreasure" {
                        carried.set_value("gravity", 0.);
                        if source {
                            carried.set_value("myGrav", 0.);
                        }
                    }
                }
            }
            if e.pos.y < -16. && e.state == 0 {
                e.vel.y = 0.;
                e.set_value("y_acc", 0.);
                alarm(s, e.id, 0, 40);
                e.state = 1;
            }
            game.sound_if_idle("sndFlame", e.pos);
        }
        "oEndPlat" => e.pos.y += e.vel.y,
        "oPlayerSil" | "oTreasureSil" => {
            let source_motion_fields = e.data.contains_key("myGrav");
            if source_motion_fields {
                e.vel.x = e.value("xVel");
                e.vel.y = e.value("yVel");
            }
            e.pos += e.vel;
            if e.vel.x < 0. {
                e.vel.x += 0.1;
            }
            if e.vel.y < 6. {
                e.vel.y += e.value_or("myGrav", 0.6);
            }
            if source_motion_fields {
                e.set_value("xVel", e.vel.x);
                e.set_value("yVel", e.vel.y);
            }
            if e.object == "oTreasureSil" && e.pos.y > 240. {
                enter(game, s, EndingStage::Landing, "rEnd3");
            }
        }
        "oDamselKiss" => {
            if matches!(e.sprite.as_str(), "sDamselKissL" | "sPKissL") && e.animation == 7. {
                spawn(game, s, "oHeart", e.pos.offset(-8., -8.));
                game.sound("sndKiss", e.pos);
            }
        }
        "oWalDamsel" => {
            if e.animation == 11. {
                spawn(game, s, "oHeart", Vec2::new(e.pos.x, e.pos.y + 16.));
                if !s.fade_out {
                    game.sound("sndKiss", e.pos);
                }
            }
        }
        "oCamel" | "oCaravan" => credits::step_caravan_member(game, s, e),
        "oBGEnd3" => credits::step_end_backdrop(game, s, e),
        "oIntroBG" => credits::step_intro_backdrop(game, e),
        object if credits::scenery_night_sprite(object).is_some() => credits::step_scenery(e),
        "oTunnelMan" if s.stage == EndingStage::Transition => {
            transition::tunnel_step(game, e, input)
        }
        "oHeart" => e.pos.y -= 1.,
        "oPoof" => {
            e.pos += e.vel;
        }
        "oBurn" => {
            e.pos.y += e.vel.y;
            if game.world.active_solid_at(e.pos) {
                e.alive = false;
            }
        }
        "oVolcanoFlame" => {
            e.pos += e.vel;
            if e.vel.y < 6. {
                e.vel.y += e.value("gravity");
            }
            if !e.sprite_bounds().intersects(Rect::new(
                0.,
                0.,
                game.world.width as f64 * 16.,
                game.world.height as f64 * 16.,
            )) {
                e.alive = false;
            }
        }
        "oCape" => {
            if let Some(dummy) = game.world.first_stored("oPDummy") {
                crate::world_events::follow_dummy_cape(e, dummy);
            } else if s.stage == EndingStage::Transition {
                e.alive = false;
            }
        }
        "oChain2" => {
            if let Some(ball) = game.world.first_stored("oBall2") {
                let target = game
                    .world
                    .first_stored("oPDummy")
                    .map(|a| a.pos)
                    .unwrap_or(Vec2::new(280., 184.));
                e.pos = Vec2::new(
                    ball.pos.x + (target.x - ball.pos.x) / 4. * e.value("linkVal"),
                    ball.pos.y + (target.y - ball.pos.y) / 4. * e.value("linkVal"),
                );
            }
        }
        _ => {}
    }
}
pub(super) fn animate(e: &mut Entity) {
    let speed = e.value("animation_speed");
    if speed <= 0. {
        return;
    }
    e.animation += speed;
    let count = crate::catalog::sprite_frame_count(&e.sprite) as f64;
    if count > 0. && e.animation >= count {
        e.animation -= count;
        if e.object == "oPDummy"
            && matches!(e.sprite.as_str(), "sPExit" | "sDamselExit" | "sTunnelExit")
        {
            e.alive = false;
        }
        if e.object == "oDamselKiss" && matches!(e.sprite.as_str(), "sDamselKissL" | "sPKissL") {
            e.set_value("kissed", 1.);
            e.sprite = if e.sprite == "sPKissL" {
                "sStandLeft"
            } else {
                "sDamselLeft"
            }
            .into();
        }
        if matches!(e.object.as_str(), "oPoof" | "oBurn") {
            e.alive = false;
        }
    }
}

pub(super) fn dummy_step(game: &mut Game, s: &mut EndingState, e: &mut Entity) {
    e.pos.y += e.vel.y;
    if e.state == 99 {
        return;
    }
    let ahead = Vec2::new(e.pos.x + 8., e.pos.y);
    for (object, flag) in [("oDamselKiss", "kissed"), ("oTunnelMan", "talk")] {
        let Some(id) = game
            .world
            .stored_named(object)
            .find(|actor| actor.value(flag) == 0. && actor.sprite_bounds().contains(ahead))
            .map(|actor| actor.id)
        else {
            continue;
        };
        let character = selected(game);
        e.state = 99;
        e.vel = Vec2::default();
        e.sprite = character.idle_sprite().into();
        let actor = game.world.entity_mut(id).unwrap();
        if object == "oDamselKiss" {
            actor.sprite = if character == Character::Damsel {
                "sPKissL"
            } else {
                "sDamselKissL"
            }
            .into();
            alarm(s, e.id, 5, 30);
        } else {
            actor.set_value("talk", 1.);
        }
        return;
    }
    match e.state {
        0 if e.pos.x >= 280. => {
            if !matches!(e.sprite.as_str(), "sPExit" | "sDamselExit" | "sTunnelExit") {
                e.sprite = selected_sprite(game, "sPExit", "sDamselExit", "sTunnelExit").into();
                game.sound("sndSteps", e.pos);
            }
        }
        0 => e.pos.x += 2.,
        2 if !matches!(
            e.sprite.as_str(),
            "sStandLeft" | "sDamselLeft" | "sTunnelLeft"
        ) =>
        {
            if e.pos.x >= 456. {
                e.sprite = selected(game).idle_sprite().into();
                alarm(s, e.id, 0, 20);
            } else {
                e.pos.x += 2.;
            }
        }
        3 => {
            alarm(s, e.id, 3, 50);
            e.state = 4;
        }
        4 => {
            if let Some(x) = game.world.first_stored("oEndPlat").map(|a| a.pos.x) {
                let offset = game.rng.range(81) as f64;
                spawn(game, s, "oBurn", Vec2::new(x + offset, 224.));
            }
        }
        _ => {}
    }
}
fn landing_step(game: &mut Game, s: &mut EndingState, e: &mut Entity) {
    e.pos += e.vel;
    match e.state {
        0 => {
            e.sprite = selected_sprite(game, "sDieLFall", "sDamselFallL", "sTunnelFallL").into();
            e.vel.y = 6.;
            if object_at(game, Vec2::new(e.pos.x, e.pos.y + 9.), "oDesert2") {
                e.vel.y = 0.;
                e.state = 1;
                e.sprite = selected_sprite(game, "sStunL", "sDamselStunL", "sTunnelStunL").into();
                game.sound("sndThud", e.pos);
                for dx in [-4., 4.] {
                    let id = spawn(game, s, "oPoof", e.pos.offset(dx, 6.));
                    game.world.entity_mut(id).unwrap().vel.x = dx.signum() * 0.4;
                }
            }
        }
        1 => {
            alarm(s, e.id, 0, 70);
            alarm(s, e.id, 1, 50);
            e.state = 2;
        }
        2 => {
            if game
                .world
                .first_stored("oBigTreasure")
                .is_some_and(|a| a.vel.y == 0.)
            {
                e.vel.y = -4.;
                e.state = 3;
            }
        }
        3 => {
            e.sprite = selected_sprite(game, "sJumpLeft", "sDamselDieLR", "sTunnelDieLR").into();
            if e.vel.y < 4. {
                e.vel.y += 0.6;
            }
            if object_at(game, Vec2::new(e.pos.x, e.pos.y + 6.), "oDesert2") {
                e.vel.y = 0.;
                e.state = 4;
                alarm(s, e.id, 2, 50);
                e.sprite = selected(game).idle_sprite().into();
                e.facing = 1;
                e.set_value("image_xscale", -1.);
                set_menu(game, true);
            }
        }
        _ => {}
    }
    if object_at(game, Vec2::new(e.pos.x, e.pos.y + 6.), "oDesert2") {
        e.pos.y -= 2.;
    }
    if object_at(game, Vec2::new(e.pos.x, e.pos.y + 7.), "oDesert2") {
        e.pos.y -= 1.;
    }
}
pub(super) fn treasure_step(game: &mut Game, s: &mut EndingState, e: &mut Entity) {
    let source_motion_fields = e.data.contains_key("xVel") && e.data.contains_key("yVel");
    if source_motion_fields {
        e.vel.x = e.value("xVel");
        e.vel.y = e.value("yVel");
    }
    let gravity = e
        .data
        .get("myGrav")
        .copied()
        .unwrap_or_else(|| e.value("gravity"));
    e.pos += e.vel;
    if e.vel.y < 6. {
        e.vel.y += gravity;
    }
    let row = |y| Rect::new(e.pos.x, y, 32., 1.);
    let column = |x| Rect::new(x, e.pos.y, 1., 32.);
    let top = solid_mask(&game.world, row(e.pos.y - 1.), e.id);
    let left = solid_mask(&game.world, column(e.pos.x - 1.), e.id);
    let right = solid_mask(&game.world, column(e.pos.x + 32.), e.id);
    let bottom = solid_mask(&game.world, row(e.pos.y + 32.), e.id);
    if top && e.vel.y < 0. {
        e.vel.y = -e.vel.y * 0.8;
    }
    if left || right {
        e.vel.x = -e.vel.x * 0.5;
    }
    if bottom {
        if e.vel.y > 5. {
            for dx in [12., 20.] {
                let id = spawn(game, s, "oPoof", e.pos.offset(dx, 30.));
                game.world.entity_mut(id).unwrap().vel.x = if dx == 12. { -0.4 } else { 0.4 };
            }
            game.sound("sndThump", e.pos);
        }
        e.vel.y = if e.vel.y > 1. { -e.vel.y * 0.5 } else { 0. };
        e.vel.x = crate::movement::floor_friction(e.vel.x, 0.3);
    }
    if solid_mask(&game.world, row(e.pos.y + 31.), e.id) && e.vel.y.abs() < 1. {
        e.pos.y -= 1.;
        e.vel.y = 0.;
    }
    if source_motion_fields {
        e.set_value("xVel", e.vel.x);
        e.set_value("yVel", e.vel.y);
    }
}

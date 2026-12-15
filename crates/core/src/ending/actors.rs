use crate::{
    characters::{Character, selected},
    collision_queries::solid_mask,
    model::{Entity, Game, GenerationRevision, InputFrame, Rect, Vec2},
};

use super::{
    EXIT_SPRITES, EndingKind, EndingStage, EndingState, character_sprite,
    controller::reveal_summary,
    credits,
    rooms::{enter, set_menu},
    transition,
};

const RUN_SPRITES: [&str; 3] = ["sRunLeft", "sDamselRunL", "sTunnelRunL"];
const FALL_SPRITES: [&str; 3] = ["sDieLFall", "sDamselFallL", "sTunnelFallL"];
const STUN_SPRITES: [&str; 3] = ["sStunL", "sDamselStunL", "sTunnelStunL"];
const JUMP_SPRITES: [&str; 3] = ["sJumpLeft", "sDamselDieLR", "sTunnelDieLR"];

pub(super) fn init_actor<'g>(
    game: &'g mut Game,
    s: &mut EndingState,
    id: u64,
) -> Option<&'g mut Entity> {
    let character = selected(game);
    let damsel = character == Character::Damsel;
    let source = game.generation_revision == GenerationRevision::SourceClassicV2;
    let e = game.world.entity_mut(id)?;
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
                character_sprite(character, RUN_SPRITES)
            };
            e.set_sprite(sprite);
            e.facing = if e.object == "oPDummy" { 1 } else { -1 };
            e.text.insert("pickup_item".into(), s.pickup_item.clone());
        }
        "oDamselKiss" => {
            e.set_sprite(if damsel { "sStandLeft" } else { "sDamselLeft" });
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
        "oCamel" if damsel => e.set_sprite("sCamelDamsel"),
        "oCamel" if character == Character::TunnelMan => e.set_sprite("sCamelTunnel"),
        "oCaravan" if game.data.get("damsels").is_some_and(|&saves| saves > 0.0) => {
            e.set_sprite(if damsel { "sCaravan3" } else { "sCaravan2" });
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
        "oHeart" => alarm(s, id, 0, 30),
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
        "oLavaSpray" => e.set_value("y_acc", 0.),
        "oBricks" | "oGame" | "oEnd" | "oEnd2" | "oEnd3" | "oEndCustom" | "oTransition"
        | "oCredits1" | "oCredits2" => {
            e.set_value("hidden", 1.);
        }
        _ => {}
    }
    if let Some(night) = credits::scenery_night_sprite(&e.object) {
        e.set_value("scroll", 0.);
        if s.kind == EndingKind::TitleCredits {
            e.set_sprite(night);
        }
    }
    if e.object.starts_with("oPDummy") {
        e.set_value("image_xscale", if e.facing > 0 { -1. } else { 1. });
    }
    Some(e)
}

pub(super) fn spawn<'g>(
    game: &'g mut Game,
    s: &mut EndingState,
    object: &str,
    pos: Vec2,
) -> &'g mut Entity {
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
    init_actor(game, s, id).expect("new cinematic actor")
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
            spawn(game, s, "oChain2", pos).set_value("linkVal", f64::from(link));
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
                    chest.set_sprite("sBigChestOpen");
                    let pos = chest.pos;
                    let source = game.generation_revision == GenerationRevision::SourceClassicV2;
                    let treasure = spawn(game, s, "oBigTreasure", pos);
                    treasure.vel = Vec2::new(-3., -4.);
                    if source {
                        write_source_velocity(treasure);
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
                actor.set_sprite(character_sprite(character, RUN_SPRITES));
            }
            _ => {}
        },
        "oPDummy2" => match i {
            0 => {
                let drop = Vec2::new(160., -32.);
                spawn(game, s, "oBigTreasure", drop);
                game.sound("sndTFall", drop);
            }
            1 => actor.set_sprite(character.idle_sprite()),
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

fn write_source_velocity(actor: &mut Entity) {
    actor.set_value("xVel", actor.vel.x);
    actor.set_value("yVel", actor.vel.y);
}

fn advance_fall(actor: &mut Entity, gravity: f64) {
    actor.pos += actor.vel;
    if actor.vel.y < 6. {
        actor.vel.y += gravity;
    }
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
                write_source_velocity(e);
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
                e.vel = Vec2::new(e.value("xVel"), e.value("yVel"));
            }
            let gravity = e.value_or("myGrav", 0.6);
            advance_fall(e, gravity);
            if e.vel.x < 0. {
                e.vel.x += 0.1;
            }
            if source_motion_fields {
                write_source_velocity(e);
            }
            if e.object == "oTreasureSil" && e.pos.y > 240. {
                enter(game, s, EndingStage::Landing, "rEnd3");
            }
        }
        "oDamselKiss" if kissing(e) && e.animation == 7. => {
            spawn(game, s, "oHeart", e.pos.offset(-8., -8.));
            game.sound("sndKiss", e.pos);
        }
        "oWalDamsel" if e.animation == 11. => {
            spawn(game, s, "oHeart", Vec2::new(e.pos.x, e.pos.y + 16.));
            if !s.fade_out {
                game.sound("sndKiss", e.pos);
            }
        }
        "oCamel" | "oCaravan" => credits::step_caravan_member(game, s, e),
        "oBGEnd3" => credits::step_end_backdrop(game, s, e),
        "oIntroBG" => credits::step_intro_backdrop(game, e),
        object if credits::is_scenery(object) => credits::step_scenery(e),
        "oTunnelMan" if s.stage == EndingStage::Transition => {
            transition::tunnel_step(game, e, input)
        }
        "oHeart" => e.pos.y -= 1.,
        "oPoof" => e.pos += e.vel,
        "oBurn" => {
            e.pos.y += e.vel.y;
            if game.world.active_solid_at(e.pos) {
                e.alive = false;
            }
        }
        "oVolcanoFlame" => {
            let gravity = e.value("gravity");
            advance_fall(e, gravity);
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

fn kissing(e: &Entity) -> bool {
    matches!(e.sprite.as_str(), "sDamselKissL" | "sPKissL")
}

fn exiting(e: &Entity) -> bool {
    EXIT_SPRITES.contains(&e.sprite.as_str())
}

fn standing(e: &Entity) -> bool {
    matches!(
        e.sprite.as_str(),
        "sStandLeft" | "sDamselLeft" | "sTunnelLeft"
    )
}

pub(super) fn animate(e: &mut Entity) {
    let speed = e.value("animation_speed");
    if speed <= 0. {
        return;
    }
    let frames = crate::catalog::sprite_frame_count(&e.sprite);
    if !crate::animation::advance(&mut e.animation, speed, frames) || frames == 0 {
        return;
    }
    match e.object.as_str() {
        "oPDummy" if exiting(e) => e.alive = false,
        "oPoof" | "oBurn" => e.alive = false,
        "oDamselKiss" if kissing(e) => {
            e.set_value("kissed", 1.);
            e.set_sprite(if e.sprite == "sPKissL" {
                "sStandLeft"
            } else {
                "sDamselLeft"
            });
        }
        _ => {}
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
        e.set_sprite(character.idle_sprite());
        let actor = game.world.entity_mut(id).unwrap();
        if object == "oDamselKiss" {
            actor.set_sprite(if character == Character::Damsel {
                "sPKissL"
            } else {
                "sDamselKissL"
            });
            alarm(s, e.id, 5, 30);
        } else {
            actor.set_value("talk", 1.);
        }
        return;
    }
    match e.state {
        0 if e.pos.x >= 280. => {
            if !exiting(e) {
                e.set_sprite(character_sprite(selected(game), EXIT_SPRITES));
                game.sound("sndSteps", e.pos);
            }
        }
        0 => e.pos.x += 2.,
        2 if !standing(e) => {
            if e.pos.x >= 456. {
                e.set_sprite(selected(game).idle_sprite());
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
    let character = selected(game);
    match e.state {
        0 => {
            e.set_sprite(character_sprite(character, FALL_SPRITES));
            e.vel.y = 6.;
            if object_at(game, Vec2::new(e.pos.x, e.pos.y + 9.), "oDesert2") {
                e.vel.y = 0.;
                e.state = 1;
                e.set_sprite(character_sprite(character, STUN_SPRITES));
                game.sound("sndThud", e.pos);
                for dx in [-4., 4.] {
                    spawn(game, s, "oPoof", e.pos.offset(dx, 6.)).vel.x = dx.signum() * 0.4;
                }
            }
        }
        1 => {
            alarm(s, e.id, 0, 70);
            alarm(s, e.id, 1, 50);
            e.state = 2;
        }
        2 if game
            .world
            .first_stored("oBigTreasure")
            .is_some_and(|a| a.vel.y == 0.) =>
        {
            e.vel.y = -4.;
            e.state = 3;
        }
        3 => {
            e.set_sprite(character_sprite(character, JUMP_SPRITES));
            if e.vel.y < 4. {
                e.vel.y += 0.6;
            }
            if object_at(game, Vec2::new(e.pos.x, e.pos.y + 6.), "oDesert2") {
                e.vel.y = 0.;
                e.state = 4;
                alarm(s, e.id, 2, 50);
                e.set_sprite(character.idle_sprite());
                e.facing = 1;
                e.set_value("image_xscale", -1.);
                set_menu(game, true);
            }
        }
        _ => {}
    }
    for (distance, lift) in [(6., 2.), (7., 1.)] {
        if object_at(game, Vec2::new(e.pos.x, e.pos.y + distance), "oDesert2") {
            e.pos.y -= lift;
        }
    }
}
pub(super) fn treasure_step(game: &mut Game, s: &mut EndingState, e: &mut Entity) {
    let source_motion_fields = e.data.contains_key("xVel") && e.data.contains_key("yVel");
    if source_motion_fields {
        e.vel = Vec2::new(e.value("xVel"), e.value("yVel"));
    }
    let gravity = e.value_or("myGrav", e.value("gravity"));
    advance_fall(e, gravity);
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
            for (dx, drift) in [(12., -0.4), (20., 0.4)] {
                spawn(game, s, "oPoof", e.pos.offset(dx, 30.)).vel.x = drift;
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
        write_source_velocity(e);
    }
}

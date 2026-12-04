use crate::{
    characters::{Character, selected},
    model::{CollisionPrecision, Entity, Game, InputFrame, Rect, Vec2, World},
};

use super::{
    EndingKind, EndingStage, EndingState,
    controller::reveal_summary,
    credits,
    rooms::{enter, set_menu},
    selected_sprite, transition,
};

fn running_sprite(game: &Game) -> &'static str {
    selected_sprite(game, "sRunLeft", "sDamselRunL", "sTunnelRunL")
}

fn standing_sprite(game: &Game) -> &'static str {
    selected_sprite(game, "sStandLeft", "sDamselLeft", "sTunnelLeft")
}

pub(super) fn init_actor(game: &mut Game, s: &mut EndingState, id: u64) {
    let run = running_sprite(game);
    let standing = standing_sprite(game);
    let character = selected(game);
    let damsel = character == Character::Damsel;
    let tunnel = character == Character::TunnelMan;
    let has_damsels = game.data.get("damsels").copied().unwrap_or(0.) > 0.;
    let flame = game
        .world
        .entity(id)
        .is_some_and(|e| e.object == "oVolcanoFlame");
    let flame_velocity = if flame {
        Some((
            Vec2::new(
                game.rng.unit() * 4. - game.rng.unit() * 4.,
                -1. - game.rng.unit() * 2.,
            ),
            (1 + game.rng.range(6)) as f64 * 0.1,
        ))
    } else {
        None
    };
    let Some(e) = game.world.entity_mut(id) else {
        return;
    };
    e.data.insert("animation_speed".into(), 1.);
    match e.object.as_str() {
        // rEnd's authored lava Create sets image_speed to 0.4. `enter` also
        // initializes these static instances through this cinematic adapter,
        // so preserve that room object's animation rate instead of the
        // generic ending-actor default.
        "oLava" => {
            e.data.insert("animation_speed".into(), 0.4);
        }
        "oPDummy" | "oPDummy2" | "oPDummy6" => {
            let sprite = if e.object == "oPDummy6" {
                standing
            } else {
                run
            };
            e.sprite = sprite.into();
            e.facing = if e.object == "oPDummy" { 1 } else { -1 };
            e.text.insert("pickup_item".into(), s.pickup_item.clone());
        }
        "oDamselKiss" => {
            e.sprite = if damsel { "sStandLeft" } else { "sDamselLeft" }.into();
            e.facing = -1;
            e.data.insert("animation_speed".into(), 0.5);
        }
        "oBigTreasure" => {
            if game.generation_revision == crate::model::GenerationRevision::SourceClassicV2 {
                crate::world_events::initialize_source_big_treasure_create(e);
            }
            e.data.insert("gravity".into(), 0.6);
        }
        "oBall2" => {
            crate::items::init_entity(e);
            for (key, value) in [
                ("bboxLeft", -5.),
                ("bboxTop", -5.),
                ("bboxRight", 5.),
                ("bboxBottom", 5.),
                ("heavy", 1.),
                ("gravity", 1.),
                ("depth", 101.),
            ] {
                e.data.insert(key.into(), value);
            }
            if game.generation_revision == crate::model::GenerationRevision::SourceClassicV2 {
                crate::world_events::initialize_source_ball_create(e);
            }
        }
        "oPlayerSil" | "oTreasureSil" => {
            e.vel = Vec2::new(-6., -8.);
            e.data.insert("gravity".into(), 0.6);
            if game.generation_revision == crate::model::GenerationRevision::SourceClassicV2 {
                crate::world_events::initialize_source_ending_silhouette_create(e);
            }
        }
        "oCamel" => {
            if damsel {
                e.sprite = "sCamelDamsel".into();
            } else if tunnel {
                e.sprite = "sCamelTunnel".into();
            }
            e.data.insert("animation_speed".into(), 0.5);
        }
        "oCaravan" => {
            if has_damsels {
                e.sprite = if damsel { "sCaravan3" } else { "sCaravan2" }.into();
            }
            e.data.insert("animation_speed".into(), 0.5);
        }
        "oWalDamsel" => {
            e.data.insert("animation_speed".into(), 0.5);
        }
        "oVolcanoFlame" => {
            e.data.insert("animation_speed".into(), 0.3);
            let (velocity, gravity) = flame_velocity.unwrap();
            e.vel = velocity;
            e.data.insert("gravity".into(), gravity);
        }
        "oPoof" | "oBurn" => {
            e.data.insert("animation_speed".into(), 0.4);
            if e.object == "oBurn" {
                e.vel.y = -0.1;
            }
        }
        "oHeart" => {
            alarm(s, id, 0, 30);
        }
        "oDesertScroll" | "oDesertScroll2" | "oDesertTopScroll" | "oShrubScroll"
        | "oPalmTreeScroll" => {
            e.data.insert("scroll".into(), 0.0);
        }
        "oBGEnd3" => {
            e.pos.x -= 64.;
            e.previous_pos = e.pos;
            e.data.insert("x_off".into(), -64.);
        }
        "oIntroBG" => {
            // oIntroBG Create initializes xOff before the Credits1 Step pins
            // the sprite to the view. Credits1 creates it at x=-120, but
            // its first source Step moves it to view_xview + xOff (zero).
            e.data.insert("x_off".into(), 0.);
        }
        "oSprite" => {
            e.data.insert("animation_speed".into(), 0.);
        }
        "oLavaSpray" => {
            e.data.insert("y_acc".into(), 0.);
        }
        "oBricks" | "oGame" | "oEnd" | "oEnd2" | "oEnd3" | "oEndCustom" | "oTransition"
        | "oCredits1" | "oCredits2" => {
            e.data.insert("hidden".into(), 1.);
        }
        _ => {}
    }
    if s.kind == EndingKind::TitleCredits {
        let night = match e.object.as_str() {
            "oDesertScroll" => Some("sDesertNight"),
            "oDesertScroll2" => Some("sDesertNight2"),
            "oDesertTopScroll" => Some("sDesertTopNight"),
            "oPalmTreeScroll" => Some("sPalmTreeDark"),
            "oShrubScroll" => Some("sShrubDark"),
            _ => None,
        };
        if let Some(sprite) = night {
            e.sprite = sprite.into();
        }
    }
    if e.object.starts_with("oPDummy") {
        e.data
            .insert("image_xscale".into(), if e.facing > 0 { -1. } else { 1. });
    }
}
pub(super) fn spawn(game: &mut Game, s: &mut EndingState, object: &str, pos: Vec2) -> u64 {
    let id = game.world.spawn(object, pos);
    if game.generation_revision == crate::model::GenerationRevision::SourceClassicV2 {
        match object {
            "oPDummy5" | "oCape" | "oDamselKiss" | "oHeart" | "oPoof" | "oPDummy2" | "oBurn"
            | "oSprite" | "oDesertScroll" | "oDesertScroll2" => {
                if let Some(actor) = game.world.entity_mut(id) {
                    crate::world_events::initialize_source_drawn_sprite_create(actor);
                }
            }
            "oChain2" => {
                // The producer replaces linkVal after instance_create, but
                // the source object's own Create starts it at two.
                if let Some(actor) = game.world.entity_mut(id) {
                    actor.text.insert("type".into(), "Chain".into());
                    actor.data.insert("linkVal".into(), 2.);
                }
            }
            _ => {}
        }
    }
    init_actor(game, s, id);
    id
}

pub(super) fn add_carry_ornaments(game: &mut Game, s: &mut EndingState) {
    let Some(pos) = game
        .world
        .entities
        .iter()
        .find(|e| e.object == "oPDummy")
        .map(|e| e.pos)
    else {
        return;
    };
    if game.player.has("Cape") {
        spawn(game, s, "oCape", Vec2::default());
    }
    if game.data.get("kali_punish").copied().unwrap_or(0.) >= 2. {
        spawn(game, s, "oBall2", Vec2::new(pos.x, pos.y + 2.));
        for link in 1..=4 {
            let id = spawn(game, s, "oChain2", pos);
            game.world
                .entity_mut(id)
                .unwrap()
                .data
                .insert("linkVal".into(), link as f64);
        }
    }
}
fn alarm(s: &mut EndingState, id: u64, index: usize, value: i32) {
    s.actor_alarms.entry(id).or_insert([-1; 12])[index] = value;
}

pub(super) fn actor_alarm(game: &mut Game, s: &mut EndingState, id: u64, i: usize) {
    let Some((object, pos)) = game.world.entity(id).map(|e| (e.object.clone(), e.pos)) else {
        return;
    };
    match object.as_str() {
        "oPDummy" => match i {
            0 => alarm(s, id, 1, 100),
            1 => {
                if let Some(chest) = game
                    .world
                    .entities
                    .iter_mut()
                    .find(|e| e.object == "oBigChest")
                {
                    chest.sprite = "sBigChestOpen".into();
                    let pos = chest.pos;
                    let treasure = spawn(game, s, "oBigTreasure", pos);
                    let treasure = game.world.entity_mut(treasure).unwrap();
                    treasure.vel = Vec2::new(-3., -4.);
                    if game.generation_revision == crate::model::GenerationRevision::SourceClassicV2
                    {
                        treasure.data.insert("xVel".into(), -3.0);
                        treasure.data.insert("yVel".into(), -4.0);
                    }
                }
                game.sound("sndClick", pos);
                alarm(s, id, 2, 20);
            }
            2 => {
                if let Some(e) = game.world.entity_mut(id) {
                    e.state = 3;
                }
            }
            3 => {
                if let Some(pos) = game
                    .world
                    .entities
                    .iter()
                    .find(|e| e.object == "oEndPlat")
                    .map(|e| e.pos)
                {
                    spawn(game, s, "oLavaSpray", Vec2::new(pos.x, pos.y + 30.));
                }
                game.data.insert("shake".into(), 9999.);
                alarm(s, id, 4, 10);
            }
            4 => {
                if let Some(e) = game
                    .world
                    .entities
                    .iter_mut()
                    .find(|e| e.object == "oLavaSpray")
                {
                    e.data.insert("y_acc".into(), -0.1);
                }
            }
            5 => {
                let run = running_sprite(game).to_owned();
                if let Some(e) = game.world.entity_mut(id) {
                    e.state = 0;
                    e.sprite = run;
                }
            }
            _ => {}
        },
        "oPDummy2" => match i {
            0 => {
                spawn(game, s, "oBigTreasure", Vec2::new(160., -32.));
                game.sound("sndTFall", Vec2::new(160., -32.));
            }
            1 => {
                let sprite = standing_sprite(game).to_owned();
                if let Some(e) = game.world.entity_mut(id) {
                    e.sprite = sprite;
                }
            }
            2 => {
                s.stage = EndingStage::Summary;
                reveal_summary(game, s);
            }
            _ => {}
        },
        "oLavaSpray" if i == 0 => enter(game, s, EndingStage::Volcano, "rEnd2"),
        "oHeart" if i == 0 => {
            if let Some(e) = game.world.entity_mut(id) {
                e.alive = false;
            }
        }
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
            e.pos.x += e.vel.x;
            e.pos.y += e.vel.y;
            if e.pos.y < -32. {
                s.fade_out = true;
            }
        }
        "oBigTreasure" => treasure_step(game, s, e),
        "oBall2" => {
            crate::items::tick_single_item_body(game, e);
            if e.data.contains_key("myGrav") {
                e.data.insert("xVel".into(), e.vel.x);
                e.data.insert("yVel".into(), e.vel.y);
            }
            let family = crate::dispatcher::descendant_instances(game, "oPDummy");
            let mut targets: Vec<_> = game
                .world
                .entities
                .iter()
                .enumerate()
                .filter(|(_, target)| {
                    target.alive
                        && target.engine_active
                        && crate::catalog::is_a(&target.object, "oPDummy")
                })
                .collect();
            // Match the first current-family qualified getter. Raw pending
            // births follow registered entries by creation serial; the query
            // never registers or reactivates instances. Storage only breaks
            // synthetic equal-serial ties, as in moai_revival_anchor.
            targets.sort_by_key(|(storage, target)| {
                family
                    .iter()
                    .position(|instance| {
                        *instance == crate::dispatcher::Instance::Entity(target.id)
                    })
                    .map_or((1_u8, target.creation_serial, *storage), |rank| {
                        (0, rank as u64, *storage)
                    })
            });
            if let Some((_, dummy)) = targets.first() {
                let source = e.collision_mask().point_bounds();
                let distance = targets
                    .iter()
                    .fold(1_000_000.0_f64, |distance, (_, target)| {
                        distance.min(crate::world_events::mask_distance(
                            source,
                            target.collision_mask().point_bounds(),
                        ))
                    });
                if distance >= 24. {
                    // Qualified x uses the first active dummy, independently
                    // of which family member minimized the bounding-box gap.
                    e.pos.x = dummy.pos.x - 24.;
                }
            }
        }
        "oLavaSpray" => {
            e.pos.y += e.vel.y;
            if e.vel.y > -6. {
                e.vel.y += e.value("y_acc");
            }
            if object_at(game, Vec2::new(e.pos.x, e.pos.y - 1.), "oEndPlat") {
                for carried in &mut game.world.entities {
                    if matches!(
                        carried.object.as_str(),
                        "oEndPlat" | "oPDummy" | "oBigTreasure"
                    ) {
                        carried.vel.y = e.vel.y;
                        if game.generation_revision
                            == crate::model::GenerationRevision::SourceClassicV2
                        {
                            carried.data.insert("yVel".into(), e.vel.y);
                        }
                        if carried.object == "oBigTreasure" {
                            carried.data.insert("gravity".into(), 0.);
                            if game.generation_revision
                                == crate::model::GenerationRevision::SourceClassicV2
                            {
                                carried.data.insert("myGrav".into(), 0.);
                            }
                        }
                    }
                }
            }
            if e.pos.y < -16. && e.state == 0 {
                e.vel.y = 0.;
                e.data.insert("y_acc".into(), 0.);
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
            e.pos.x += e.vel.x;
            e.pos.y += e.vel.y;
            if e.vel.x < 0. {
                e.vel.x += 0.1;
            }
            if e.vel.y < 6. {
                e.vel.y += e.data.get("myGrav").copied().unwrap_or(0.6);
            }
            if source_motion_fields {
                e.data.insert("xVel".into(), e.vel.x);
                e.data.insert("yVel".into(), e.vel.y);
            }
            if e.object == "oTreasureSil" && e.pos.y > 240. {
                enter(game, s, EndingStage::Landing, "rEnd3");
            }
        }
        "oDamselKiss" => {
            if matches!(e.sprite.as_str(), "sDamselKissL" | "sPKissL") && e.animation == 7. {
                spawn(game, s, "oHeart", Vec2::new(e.pos.x - 8., e.pos.y - 8.));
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
        "oDesertScroll" | "oDesertScroll2" | "oDesertTopScroll" | "oShrubScroll"
        | "oPalmTreeScroll" => credits::step_scenery(e),
        "oTunnelMan" if s.stage == EndingStage::Transition => {
            transition::tunnel_step(game, e, input)
        }
        "oHeart" => e.pos.y -= 1.,
        "oPoof" => {
            e.pos.x += e.vel.x;
            e.pos.y += e.vel.y;
        }
        "oBurn" => {
            e.pos.y += e.vel.y;
            if game
                .world
                .solid_point_active(e.pos, CollisionPrecision::BoundingBox, None)
            {
                e.alive = false;
            }
        }
        "oVolcanoFlame" => {
            e.pos.x += e.vel.x;
            e.pos.y += e.vel.y;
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
            if let Some(dummy) = game.world.entities.iter().find(|a| a.object == "oPDummy") {
                let exit = matches!(
                    dummy.sprite.as_str(),
                    "sPExit" | "sDamselExit" | "sTunnelExit"
                );
                e.pos = Vec2::new(
                    dummy.pos.x + if exit { 0. } else { -4. },
                    dummy.pos.y + if exit { 4. } else { -2. },
                );
                e.sprite = if exit {
                    "sCapeBack"
                } else if matches!(
                    dummy.sprite.as_str(),
                    "sRunLeft" | "sDamselRunL" | "sTunnelRunL"
                ) {
                    "sCapeRight"
                } else {
                    "sCapeDR"
                }
                .into();
                e.data.insert("depth".into(), if exit { 0. } else { 100. });
            } else if s.stage == EndingStage::Transition {
                e.alive = false;
            }
        }
        "oChain2" => {
            if let Some(ball) = game.world.entities.iter().find(|a| a.object == "oBall2") {
                let target = game
                    .world
                    .entities
                    .iter()
                    .find(|a| a.object == "oPDummy")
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
    let speed = e.data.get("animation_speed").copied().unwrap_or(0.);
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
            e.data.insert("kissed".into(), 1.);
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
    if e.state != 99 {
        let target = game
            .world
            .entities
            .iter()
            .find(|person| {
                person.object == "oDamselKiss"
                    && person.value("kissed") == 0.
                    && person
                        .sprite_bounds()
                        .contains(Vec2::new(e.pos.x + 8., e.pos.y))
            })
            .map(|p| p.id);
        if let Some(id) = target {
            e.state = 99;
            e.vel = Vec2::default();
            e.sprite = standing_sprite(game).into();
            let sprite =
                if crate::characters::selected(game) == crate::characters::Character::Damsel {
                    "sPKissL"
                } else {
                    "sDamselKissL"
                };
            game.world.entity_mut(id).unwrap().sprite = sprite.into();
            alarm(s, e.id, 5, 30);
        }
        if e.state != 99 {
            let target = game
                .world
                .entities
                .iter()
                .find(|person| {
                    person.object == "oTunnelMan"
                        && person.value("talk") == 0.
                        && person
                            .sprite_bounds()
                            .contains(Vec2::new(e.pos.x + 8., e.pos.y))
                })
                .map(|p| p.id);
            if let Some(id) = target {
                e.state = 99;
                e.vel = Vec2::default();
                e.sprite = standing_sprite(game).into();
                game.world
                    .entity_mut(id)
                    .unwrap()
                    .data
                    .insert("talk".into(), 1.);
            }
        }
    }
    match e.state {
        0 => {
            if e.pos.x >= 280. {
                if !matches!(e.sprite.as_str(), "sPExit" | "sDamselExit" | "sTunnelExit") {
                    e.sprite = selected_sprite(game, "sPExit", "sDamselExit", "sTunnelExit").into();
                    game.sound("sndSteps", e.pos);
                }
            } else {
                e.pos.x += 2.;
            }
        }
        2 => {
            if !matches!(
                e.sprite.as_str(),
                "sStandLeft" | "sDamselLeft" | "sTunnelLeft"
            ) {
                if e.pos.x >= 456. {
                    e.sprite = standing_sprite(game).into();
                    alarm(s, e.id, 0, 20);
                } else {
                    e.pos.x += 2.;
                }
            }
        }
        3 => {
            alarm(s, e.id, 3, 50);
            e.state = 4;
        }
        4 => {
            if let Some(x) = game
                .world
                .entities
                .iter()
                .find(|a| a.object == "oEndPlat")
                .map(|a| a.pos.x)
            {
                let offset = game.rng.range(81) as f64;
                spawn(game, s, "oBurn", Vec2::new(x + offset, 224.));
            }
        }
        _ => {}
    }
}
fn landing_step(game: &mut Game, s: &mut EndingState, e: &mut Entity) {
    e.pos.x += e.vel.x;
    e.pos.y += e.vel.y;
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
                    let id = spawn(game, s, "oPoof", Vec2::new(e.pos.x + dx, e.pos.y + 6.));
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
                .entities
                .iter()
                .find(|a| a.object == "oBigTreasure")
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
                e.sprite = standing_sprite(game).into();
                e.facing = 1;
                e.data.insert("image_xscale".into(), -1.);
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
    e.pos.x += e.vel.x;
    e.pos.y += e.vel.y;
    if e.vel.y < 6. {
        e.vel.y += gravity;
    }
    let top = solid_edge(&game.world, Rect::new(e.pos.x, e.pos.y - 1., 32., 1.), e.id);
    let left = solid_edge(&game.world, Rect::new(e.pos.x - 1., e.pos.y, 1., 32.), e.id);
    let right = solid_edge(
        &game.world,
        Rect::new(e.pos.x + 32., e.pos.y, 1., 32.),
        e.id,
    );
    let bottom = solid_edge(
        &game.world,
        Rect::new(e.pos.x, e.pos.y + 32., 32., 1.),
        e.id,
    );
    if top && e.vel.y < 0. {
        e.vel.y = -e.vel.y * 0.8;
    }
    if left || right {
        e.vel.x = -e.vel.x * 0.5;
    }
    if bottom {
        if e.vel.y > 5. {
            for dx in [12., 20.] {
                let id = spawn(game, s, "oPoof", Vec2::new(e.pos.x + dx, e.pos.y + 30.));
                game.world.entity_mut(id).unwrap().vel.x = if dx == 12. { -0.4 } else { 0.4 };
            }
            game.sound("sndThump", e.pos);
        }
        e.vel.y = if e.vel.y > 1. { -e.vel.y * 0.5 } else { 0. };
        e.vel.x = if e.vel.x.abs() < 0.1 {
            0.
        } else {
            e.vel.x * 0.3
        };
    }
    if solid_edge(
        &game.world,
        Rect::new(e.pos.x, e.pos.y + 31., 32., 1.),
        e.id,
    ) && e.vel.y.abs() < 1.
    {
        e.pos.y -= 1.;
        e.vel.y = 0.;
    }
    if source_motion_fields {
        e.data.insert("xVel".into(), e.vel.x);
        e.data.insert("yVel".into(), e.vel.y);
    }
}

fn solid_edge(world: &World, probe: Rect, excluded: u64) -> bool {
    // oBigTreasure calls the shared isCollision* line helpers. Preserve their
    // RTE endpoint conversion, oSolid ancestry, active-instance filter, and
    // held-target visibility instead of treating this as a solid-flag Rect.
    world.solid_line_except(
        Vec2::new(probe.x.round_ties_even(), probe.y.round_ties_even()),
        Vec2::new(
            (probe.x + probe.w - 1.0).round_ties_even(),
            (probe.y + probe.h - 1.0).round_ties_even(),
        ),
        excluded,
    )
}

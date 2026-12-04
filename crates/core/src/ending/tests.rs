use super::*;
use super::{
    actors::{
        actor_alarm, actor_step, add_carry_ornaments, dummy_step, object_at, spawn, treasure_step,
    },
    rooms::{AuthoredInstance, initialize_room_terrain_creates},
};
use crate::model::{Area, Entity, RulesPreset, World};
fn game() -> Game {
    let mut g = Game::shell(19, RulesPreset::Classic);
    g.world.area = Area::Boss;
    g.world.level = 16;
    g.player.money = 150_000;
    g.data.insert("kills".into(), 120.);
    g.data.insert("damsels".into(), 8.);
    g.data.insert("time".into(), 549_000.);
    g
}

#[test]
fn treasure_source_collision_lines_round_each_fractional_endpoint() {
    let mut game = Game::shell(19, RulesPreset::Classic);
    game.world = World::new(20, 16, Area::Boss, 16);
    game.world.set_tile(7, 4, "oBlock");
    let mut ending = EndingState::new(&game, EndingKind::Campaign, EndingStage::Landing);
    let mut treasure = Entity::new(900, "oBigTreasure", Vec2::new(80.25, 81.0));
    treasure.vel = Vec2::new(0.25, -1.0);
    treasure.data.insert("gravity".into(), 0.6);

    treasure_step(&mut game, &mut ending, &mut treasure);

    assert_eq!(treasure.pos, Vec2::new(80.5, 80.0));
    assert!(
        (treasure.vel.y - 0.32).abs() < 1e-12,
        "rounded source top line hits x=112"
    );
}

#[test]
fn source_big_treasure_create_and_chest_alarm_keep_source_motion_fields() {
    let mut game = game();
    game.generation_revision = crate::model::GenerationRevision::SourceClassicV2;
    let mut ending = EndingState::new(&game, EndingKind::Campaign, EndingStage::Landing);
    game.world.spawn("oBigChest", Vec2::new(200.0, 200.0));
    let dummy = game.world.spawn("oPDummy", Vec2::new(160.0, 200.0));

    actor_alarm(&mut game, &mut ending, dummy, 1);

    let treasure_id = game
        .world
        .entities
        .iter()
        .find(|entity| entity.alive && entity.object == "oBigTreasure")
        .expect("the chest alarm creates its treasure")
        .id;
    let treasure = game.world.entity(treasure_id).unwrap();
    assert_eq!(
        treasure.text.get("type").map(String::as_str),
        Some("Big Treasure")
    );
    assert_eq!(treasure.vel, Vec2::new(-3.0, -4.0));
    assert_eq!(treasure.value("xVel"), -3.0);
    assert_eq!(treasure.value("yVel"), -4.0);
    assert_eq!(treasure.value("xAcc"), 0.0);
    assert_eq!(treasure.value("yAcc"), 0.0);
    assert_eq!(treasure.value("collision_left"), 0.0);
    assert_eq!(treasure.value("collision_top"), 0.0);
    assert_eq!(treasure.value("collision_right"), 32.0);
    assert_eq!(treasure.value("collision_bottom"), 32.0);
    assert_eq!(treasure.value("myGrav"), 0.6);
    assert_eq!(treasure.value("trigger"), 1.0);

    let mut moved = treasure.clone();
    actor_step(&mut game, &mut ending, &mut moved, &InputFrame::default());
    assert_eq!(moved.pos, Vec2::new(197.0, 196.0));
    assert_eq!(moved.value("xVel"), -3.0);
    assert!((moved.value("yVel") + 3.4).abs() < 1e-12);
}

#[test]
fn source_ending_spawn_runs_only_declared_drawn_sprite_inheritance() {
    let mut game = game();
    game.generation_revision = crate::model::GenerationRevision::SourceClassicV2;
    let mut ending = EndingState::new(&game, EndingKind::Campaign, EndingStage::Transition);

    for object in [
        "oPDummy5",
        "oCape",
        "oDamselKiss",
        "oHeart",
        "oPoof",
        "oPDummy2",
        "oBurn",
        "oSprite",
        "oDesertScroll",
        "oDesertScroll2",
    ] {
        let id = spawn(&mut game, &mut ending, object, Vec2::new(80.0, 80.0));
        let born = game.world.entity(id).unwrap();
        assert_eq!(
            born.text.get("type").map(String::as_str),
            Some(""),
            "{object}"
        );
        assert_eq!(born.value("blinkToggle"), 0.0, "{object}");
    }

    let id = spawn(
        &mut game,
        &mut ending,
        "oShrubScroll",
        Vec2::new(80.0, 80.0),
    );
    let not_inherited = game.world.entity(id).unwrap();
    assert!(!not_inherited.text.contains_key("type"));
    assert!(!not_inherited.data.contains_key("blinkToggle"));

    let id = spawn(&mut game, &mut ending, "oBall2", Vec2::new(80.0, 80.0));
    let ball = game.world.entity(id).unwrap();
    assert_eq!(ball.text.get("type").map(String::as_str), Some("Ball"));
    assert_eq!(ball.value("blinkToggle"), 0.0);

    let id = spawn(&mut game, &mut ending, "oChain2", Vec2::new(80.0, 80.0));
    let chain = game.world.entity(id).unwrap();
    assert_eq!(chain.text.get("type").map(String::as_str), Some("Chain"));
    assert_eq!(chain.value("linkVal"), 2.0);
}

#[test]
fn source_volcano_lava_spray_carries_authored_platform_and_treasure_motion() {
    let mut game = game();
    game.generation_revision = crate::model::GenerationRevision::SourceClassicV2;
    load_room(&mut game, "rEnd");
    let mut ending = EndingState::new(&game, EndingKind::Campaign, EndingStage::Volcano);

    let platform = game
        .world
        .entities
        .iter()
        .find(|entity| entity.alive && entity.object == "oEndPlat")
        .unwrap()
        .clone();
    let dummy_id = game
        .world
        .entities
        .iter()
        .find(|entity| entity.alive && entity.object == "oPDummy")
        .unwrap()
        .id;
    actor_alarm(&mut game, &mut ending, dummy_id, 1);
    let treasure_id = game
        .world
        .entities
        .iter()
        .find(|entity| entity.alive && entity.object == "oBigTreasure")
        .expect("the rEnd Big Chest alarm creates the carried treasure")
        .id;
    {
        let treasure = game.world.entity_mut(treasure_id).unwrap();
        treasure.pos = Vec2::new(500.0, 80.0);
        treasure.previous_pos = treasure.pos;
    }

    let bounds = platform.sprite_bounds();
    let probe = Vec2::new(bounds.x + bounds.w / 2.0, bounds.y + bounds.h / 2.0);
    assert!(
        object_at(&game, probe, "oEndPlat"),
        "rEnd's authored platform mask"
    );
    let mut spray = Entity::new(900, "oLavaSpray", Vec2::new(probe.x, probe.y + 3.0));
    spray.vel.y = -2.0;
    spray.data.insert("y_acc".into(), 0.0);

    actor_step(&mut game, &mut ending, &mut spray, &InputFrame::default());

    assert_eq!(game.world.entity(platform.id).unwrap().value("yVel"), -2.0);
    assert_eq!(game.world.entity(dummy_id).unwrap().value("yVel"), -2.0);
    let treasure = game.world.entity(treasure_id).unwrap();
    assert_eq!(treasure.vel.y, -2.0);
    assert_eq!(treasure.value("yVel"), -2.0);
    assert_eq!(treasure.value("gravity"), 0.0);
    assert_eq!(treasure.value("myGrav"), 0.0);

    let mut next_step = treasure.clone();
    let starting_y = next_step.pos.y;
    treasure_step(&mut game, &mut ending, &mut next_step);
    assert_eq!(next_step.pos.y, starting_y - 2.0);
    assert_eq!(next_step.vel.y, -2.0, "myGrav=0 prevents stale gravity");
    assert_eq!(next_step.value("yVel"), -2.0);
}

#[test]
fn source_lava_carry_motion_survives_the_live_game_step_dispatcher() {
    let mut game = game();
    game.generation_revision = crate::model::GenerationRevision::SourceClassicV2;
    let mut ending = EndingState::new(&game, EndingKind::Campaign, EndingStage::Chamber);
    enter(&mut game, &mut ending, EndingStage::Chamber, "rEnd");

    let platform = game
        .world
        .entities
        .iter()
        .find(|entity| entity.alive && entity.object == "oEndPlat")
        .unwrap()
        .clone();
    let dummy_id = game
        .world
        .entities
        .iter()
        .find(|entity| entity.alive && entity.object == "oPDummy")
        .unwrap()
        .id;
    actor_alarm(&mut game, &mut ending, dummy_id, 1);
    let treasure_id = game
        .world
        .entities
        .iter()
        .find(|entity| entity.alive && entity.object == "oBigTreasure")
        .expect("the chamber chest alarm creates the treasure")
        .id;
    {
        let treasure = game.world.entity_mut(treasure_id).unwrap();
        treasure.pos = Vec2::new(500.0, 80.0);
        treasure.previous_pos = treasure.pos;
    }

    actor_alarm(&mut game, &mut ending, dummy_id, 3);
    let spray_id = game
        .world
        .entities
        .iter()
        .find(|entity| entity.alive && entity.object == "oLavaSpray")
        .expect("the chamber alarm creates the lava spray")
        .id;
    let bounds = platform.sprite_bounds();
    let probe = Vec2::new(bounds.x + bounds.w / 2.0, bounds.y + bounds.h / 2.0);
    {
        let spray = game.world.entity_mut(spray_id).unwrap();
        spray.pos = Vec2::new(probe.x, probe.y + 3.0);
        spray.previous_pos = spray.pos;
        spray.vel.y = -2.0;
        spray.data.insert("yVel".into(), -2.0);
        spray.data.insert("y_acc".into(), 0.0);
    }

    game.ending = Some(ending);
    game.state = RunState::Ending;
    game.step(&InputFrame::default());

    let carried = game.world.entity(treasure_id).unwrap();
    assert_eq!(carried.value("yVel"), -2.0);
    assert_eq!(carried.value("myGrav"), 0.0);
    assert_eq!(carried.vel.y, -2.0);
    let after_carry_y = carried.pos.y;

    game.world.entity_mut(spray_id).unwrap().alive = false;
    game.step(&InputFrame::default());

    let carried = game.world.entity(treasure_id).unwrap();
    assert_eq!(carried.pos.y, after_carry_y - 2.0);
    assert_eq!(carried.value("yVel"), -2.0);
    assert_eq!(carried.vel.y, -2.0, "myGrav=0 preserves source carry speed");
}

#[test]
fn source_kali_ball_birth_projects_inherited_and_child_create_fields() {
    let mut game = game();
    game.generation_revision = crate::model::GenerationRevision::SourceClassicV2;
    game.data.insert("kali_punish".into(), 2.0);
    let dummy = game.world.spawn("oPDummy", Vec2::new(240.0, 184.0));
    let mut ending = EndingState::new(&game, EndingKind::Transition, EndingStage::Transition);

    add_carry_ornaments(&mut game, &mut ending);

    let ball = game
        .world
        .entities
        .iter()
        .find(|entity| entity.alive && entity.object == "oBall2")
        .expect("Kali punishment creates the carried Ball")
        .clone();
    assert_eq!(ball.text.get("type").map(String::as_str), Some("Ball"));
    assert_eq!(ball.value("blinkToggle"), 0.0);
    assert_eq!(ball.value("xVel"), 0.0);
    assert_eq!(ball.value("yVel"), 0.0);
    assert_eq!(ball.value("xAcc"), 0.0);
    assert_eq!(ball.value("yAcc"), 0.0);
    assert_eq!(ball.value("collision_left"), -5.0);
    assert_eq!(ball.value("collision_top"), -5.0);
    assert_eq!(ball.value("collision_right"), 5.0);
    assert_eq!(ball.value("collision_bottom"), 5.0);
    assert_eq!(ball.value("heavy"), 1.0);
    assert_eq!(ball.value("myGrav"), 1.0);
    assert!(game.world.entity(dummy).is_some());
}

#[test]
fn source_ending_silhouettes_step_from_their_create_motion_fields() {
    let mut game = game();
    game.generation_revision = crate::model::GenerationRevision::SourceClassicV2;
    let mut ending = EndingState::new(&game, EndingKind::Campaign, EndingStage::Volcano);

    for object in ["oPlayerSil", "oTreasureSil"] {
        let id = spawn(&mut game, &mut ending, object, Vec2::new(240.0, 132.0));
        let mut silhouette = game.world.entity(id).unwrap().clone();
        assert_eq!(silhouette.value("xVel"), -6.0);
        assert_eq!(silhouette.value("yVel"), -8.0);
        assert_eq!(silhouette.value("myGrav"), 0.6);

        actor_step(
            &mut game,
            &mut ending,
            &mut silhouette,
            &InputFrame::default(),
        );

        assert_eq!(silhouette.pos, Vec2::new(234.0, 124.0));
        assert!((silhouette.value("xVel") + 5.9).abs() < 1e-12);
        assert!((silhouette.value("yVel") + 7.4).abs() < 1e-12);
    }
}

#[test]
fn actual_tutorial_rock_pickup_clears_transition_state_and_all_dummy_copies() {
    let mut game = Game::tutorial(73, RulesPreset::Classic);
    // Controlled player placement at the existing tutorial Rock. Pickup,
    // both original doors, and the complete exit animation stay real.
    game.player.pos = Vec2::new(648., 264.);
    game.player.previous_pos = game.player.pos;
    for _ in 0..5 {
        game.step(&InputFrame::default());
    }
    game.step(&InputFrame {
        down: true,
        attack_pressed: true,
        ..Default::default()
    });
    let held = game
        .player
        .held
        .expect("controller Down+Attack picks up the authored Rock");
    assert_eq!(game.world.entity(held).unwrap().object, "oRock");
    assert_eq!(game.player.pickup_item_type, "Rock");
    game.player.equipment.insert("Cape".into());
    game.player.pos = Vec2::new(56., 248.);
    game.player.previous_pos = game.player.pos;
    for _ in 0..5 {
        game.step(&InputFrame::default());
    }
    assert_eq!(game.player.held, Some(held));
    game.step(&InputFrame {
        up: true,
        ..Default::default()
    });
    let exit = game
        .ending
        .as_ref()
        .expect("original lower exit starts animation");
    assert_eq!(exit.stage, EndingStage::Exit);
    assert!(matches!(exit.pickup_item.as_str(), "Rock" | "oRock"));
    for _ in 0..100 {
        game.step(&InputFrame::default());
        if game.world.name == "rTransition1" {
            break;
        }
    }
    assert_eq!(game.world.name, "rTransition1");
    let transition = game.ending.as_ref().unwrap();
    assert_eq!(transition.stage, EndingStage::Transition);
    assert!(transition.pickup_item.is_empty());
    let dummies: Vec<_> = game
        .world
        .entities
        .iter()
        .filter(|actor| matches!(actor.object.as_str(), "oPDummy" | "oPDummy2" | "oPDummy6"))
        .collect();
    assert!(
        !dummies.is_empty(),
        "the authored transition dummy is present"
    );
    for dummy in dummies {
        assert_eq!(dummy.text.get("pickup_item").map(String::as_str), Some(""));
    }
    assert!(
        game.world
            .entities
            .iter()
            .all(|actor| actor.text.get("pickup_item").is_none_or(String::is_empty))
    );
    assert_eq!(
        game.world
            .entities
            .iter()
            .filter(|actor| actor.object == "oCape")
            .count(),
        1,
        "source Cape Create precedes global equipment clear"
    );
    assert!(!game.player.has("Cape"));
    assert!(game.player.held.is_none());
    assert!(!game.flags.iter().any(|flag| flag.starts_with("carry:")));
}

fn until(g: &mut Game, limit: usize, predicate: impl Fn(&EndingState) -> bool) {
    for _ in 0..limit {
        if predicate(g.ending.as_ref().unwrap()) {
            return;
        }
        g.step(&InputFrame::default());
    }
    panic!(
        "cinematic failed to reach source event: {:?}; actor states {:?}",
        g.ending,
        g.world
            .entities
            .iter()
            .filter(|e| matches!(
                e.object.as_str(),
                "oPDummy" | "oPDummy2" | "oBigTreasure" | "oLavaSpray"
            ))
            .map(|e| (&e.object, e.pos, e.vel, e.state))
            .collect::<Vec<_>>()
    );
}
#[test]
fn natural_campaign_chamber_volcano_landing_bonus_and_credits_record_boundary() {
    let mut g = game();
    begin_exit(&mut g, EndingKind::Campaign);
    until(&mut g, 100, |s| s.stage == EndingStage::Chamber);
    assert_eq!(g.player.money, 150_000);
    until(&mut g, 1000, |s| s.stage == EndingStage::Volcano);
    until(&mut g, 300, |s| s.stage == EndingStage::Landing);
    // Treasure (resource 603) runs before the landing dummy (612),
    // although the dummy's Alarm 0 created it later in creation order.
    for _ in 0..250 {
        g.step(&InputFrame::default());
        if g.world.entities.iter().any(|e| e.object == "oBigTreasure") {
            break;
        }
    }
    let treasure = g
        .world
        .entities
        .iter()
        .find(|e| e.object == "oBigTreasure")
        .unwrap();
    assert_eq!(treasure.pos.y, -32.);
    assert_eq!(treasure.vel.y, 0.6);
    assert_eq!(
        g.world
            .entities
            .iter()
            .find(|e| e.object == "oPDummy2")
            .unwrap()
            .state,
        2,
        "the dummy waits for the treasure to land instead of jumping on its birth frame"
    );
    until(&mut g, 1000, |s| {
        s.stage == EndingStage::Summary && s.draw_status == 3
    });
    assert_eq!(g.player.money, 150_000);
    assert_eq!(g.ending.as_ref().unwrap().music, "musVictory");
    assert!(!g.ending.as_ref().unwrap().music_looping);
    assert!(!g.ending.as_ref().unwrap().record_ready);
    until(&mut g, 500, |s| s.draw_status == 7);
    assert_eq!(g.player.money, 200_000);
    assert!(g.ending.as_ref().unwrap().bonus_awarded);
    assert_eq!(g.state, RunState::Ending);
    tick(
        &mut g,
        &InputFrame {
            attack_pressed: true,
            ..Default::default()
        },
    );
    until(&mut g, 20, |s| s.draw_status == 8);
    tick(
        &mut g,
        &InputFrame {
            attack_pressed: true,
            ..Default::default()
        },
    );
    assert_eq!(g.ending.as_ref().unwrap().stage, EndingStage::Credits);
    assert!(!g.ending.as_ref().unwrap().record_ready);
    until(&mut g, 300, |s| s.music == "musCredits");
    assert!(!g.ending.as_ref().unwrap().music_looping);
    until(&mut g, 3000, |s| s.stage == EndingStage::Complete);
    assert_eq!(g.state, RunState::Won);
    assert!(g.ending.as_ref().unwrap().record_ready);
    assert_eq!(g.player.money, 200_000);
    assert_eq!(g.data["kills"], 120.);
    assert_eq!(g.data["damsels"], 8.);
    assert!(crate::hub::record_unlocks(g.player.money, Some(549.), 120, 8).contains("unlock_sun"));
}

#[test]
fn campaign_credits_start_camel_after_source_fade_delay_and_complete() {
    let mut g = game();
    let mut state = EndingState::new(&g, EndingKind::Campaign, EndingStage::Credits);
    enter(&mut g, &mut state, EndingStage::Credits, "rCredits2");
    assert_eq!(state.alarms[0], -1, "oCredits2 Create seeds no alarms");
    assert_eq!(state.alarms[1], -1, "oCredits2 Create seeds no alarms");
    assert!(state.fade_in);
    assert_eq!(state.fade_level, 1.);
    g.ending = Some(state);
    g.state = RunState::Ending;

    for _ in 0..20 {
        g.step(&InputFrame::default());
        if !g.ending.as_ref().unwrap().fade_in {
            break;
        }
    }
    let ending = g.ending.as_ref().unwrap();
    assert!(!ending.fade_in);
    assert_eq!(
        ending.alarms[0], 20,
        "oCredits2 Step starts Alarm 0 after fade-in"
    );
    assert_eq!(
        ending.alarms[1], -1,
        "Alarm 1 waits for the camel threshold"
    );
    assert!(!g.world.entities.iter().any(|e| e.object == "oCamel"));

    for remaining in (1..20).rev() {
        g.step(&InputFrame::default());
        assert_eq!(g.ending.as_ref().unwrap().alarms[0], remaining);
        assert!(!g.world.entities.iter().any(|e| e.object == "oCamel"));
    }
    g.step(&InputFrame::default());
    assert!(g.world.entities.iter().any(|e| e.object == "oCamel"));
    assert!(g.world.entities.iter().any(|e| e.object == "oCaravan"));

    for _ in 0..3000 {
        g.step(&InputFrame::default());
        if g.ending.as_ref().unwrap().stage == EndingStage::Complete {
            break;
        }
    }
    assert_eq!(g.ending.as_ref().unwrap().stage, EndingStage::Complete);
    assert_eq!(g.state, RunState::Won);
}

#[test]
fn chamber_skip_is_gated_and_cannot_bypass_landing_or_bonus() {
    let mut g = game();
    begin_exit(&mut g, EndingKind::Campaign);
    until(&mut g, 100, |s| s.stage == EndingStage::Chamber);
    for _ in 0..50 {
        tick(
            &mut g,
            &InputFrame {
                attack_pressed: true,
                ..Default::default()
            },
        );
        assert_eq!(g.ending.as_ref().unwrap().stage, EndingStage::Chamber);
    }
    tick(
        &mut g,
        &InputFrame {
            attack_pressed: true,
            ..Default::default()
        },
    );
    assert_eq!(g.ending.as_ref().unwrap().stage, EndingStage::Landing);
    assert_eq!(g.player.money, 150_000);
    until(&mut g, 1000, |s| s.draw_status == 7);
    for _ in 0..150 {
        tick(&mut g, &InputFrame::default());
    }
    assert_eq!(g.player.money, 200_000);
    assert!(!g.ending.as_ref().unwrap().record_ready);
}
#[test]
fn custom_bonus_and_summary_leave_without_campaign_record() {
    let mut g = game();
    g.flags.insert("custom".into());
    begin_custom(&mut g);
    for _ in 0..49 {
        tick(
            &mut g,
            &InputFrame {
                attack_pressed: true,
                ..Default::default()
            },
        );
        assert_eq!(g.ending.as_ref().unwrap().draw_status, 0);
    }
    tick(&mut g, &InputFrame::default());
    assert_eq!(g.ending.as_ref().unwrap().draw_status, 1);
    assert_eq!(g.ending.as_ref().unwrap().music, "musVictory");
    assert!(!g.ending.as_ref().unwrap().music_looping);
    until(&mut g, 500, |s| s.draw_status == 7);
    assert_eq!(g.player.money, 200_000);
    tick(
        &mut g,
        &InputFrame {
            attack_pressed: true,
            ..Default::default()
        },
    );
    until(&mut g, 20, |s| s.draw_status == 8);
    tick(
        &mut g,
        &InputFrame {
            attack_pressed: true,
            ..Default::default()
        },
    );
    assert_eq!(g.ending.as_ref().unwrap().stage, EndingStage::Complete);
    assert!(!g.ending.as_ref().unwrap().record_ready);
    assert_eq!(g.state, RunState::Ending);
    assert!(!g.events.contains(&crate::model::GameEvent::Won));
}
#[test]
fn exit_uses_existing_selected_animation_phase_not_fixed_delay() {
    for character in [
        crate::characters::Character::Explorer,
        crate::characters::Character::Damsel,
        crate::characters::Character::TunnelMan,
    ] {
        let mut g = game();
        crate::characters::apply(&mut g, character);
        g.player.sprite = selected_sprite(&g, "sRunLeft", "sDamselRunL", "sTunnelRunL").into();
        g.player.animation = 3.5;
        begin_exit(&mut g, EndingKind::Campaign);
        let frames = crate::catalog::sprite_frame_count(&g.player.sprite);
        let ticks = ((frames as f64 - 3.5) / 0.5).ceil() as usize;
        for _ in 0..ticks.saturating_sub(1) {
            g.step(&InputFrame::default());
            assert_eq!(g.ending.as_ref().unwrap().stage, EndingStage::Exit);
        }
        g.step(&InputFrame::default());
        assert_eq!(g.ending.as_ref().unwrap().stage, EndingStage::Chamber);
    }
}
#[test]
fn natural_right_and_up_walk_preserves_prior_phase_before_exit_animation() {
    let mut g = Game::shell(23, RulesPreset::Classic);
    g.world = World::new(40, 20, Area::Mines, 1);
    for x in 0..40 {
        g.world.set_tile(x, 3, "oBlock");
    }
    g.player.pos = Vec2::new(40., 40.);
    g.player.previous_pos = g.player.pos;
    g.world.spawn("oExit", Vec2::new(280., 32.));
    let input = InputFrame {
        right: true,
        up: true,
        ..Default::default()
    };
    let mut old_phase = 0.;
    let mut old_frames = 0.;
    for _ in 0..250 {
        old_phase = g.player.animation;
        old_frames = crate::catalog::sprite_frame_count(&g.player.sprite) as f64;
        g.step(&input);
        if g.state == RunState::Ending {
            break;
        }
    }
    assert_eq!(g.state, RunState::Ending);
    assert!(
        old_phase >= 0. && old_phase < old_frames,
        "the canonical endframe phase already loops the old running sprite"
    );
    let phase = g.player.animation;
    let run_frames = crate::catalog::sprite_frame_count("sRunLeft") as f64;
    assert!(
        (phase - (old_phase.rem_euclid(old_frames) + 0.5)).abs() < 1e-9,
        "entry frame advances the new Exit, rather than the old run sprite"
    );
    assert!(phase >= 0. && phase < run_frames);
    let exit_frames = crate::catalog::sprite_frame_count(&g.player.sprite) as f64;
    let duration = ((exit_frames - phase) / 0.5).ceil() as usize;
    assert!(duration > 1);
    for _ in 0..duration - 1 {
        g.step(&input);
        assert_eq!(g.ending.as_ref().unwrap().stage, EndingStage::Exit);
    }
    g.step(&input);
    assert_eq!(g.ending.as_ref().unwrap().stage, EndingStage::Transition);
}
#[test]
fn custom_ending_preserves_completed_link_context_after_transition_room() {
    let mut g = game();
    g.flags.insert("custom".into());
    g.world.name = "last playable level".into();
    let previous = EndingState::new(&g, EndingKind::Transition, EndingStage::Complete);
    g.ending = Some(previous);
    g.world.name = "rTransition1".into();
    g.world.level = 1;
    g.data.insert("time".into(), 0.);
    begin_custom(&mut g);
    let s = g.ending.as_ref().unwrap();
    assert_eq!(s.completed_name, "last playable level");
    assert_eq!(s.completed_level, 16);
    assert_eq!(s.source_time_ms, 549_000);
    assert_eq!(g.world.name, "rEndCustom");
}
#[test]
fn title_rope_ascent_fade_night_credits_and_quit_never_record_a_win() {
    let mut g = Game::shell(21, RulesPreset::Classic);
    g.player.pos = Vec2::new(176., 31.);
    begin_title_credits(&mut g);
    let dummy = g
        .world
        .entities
        .iter()
        .find(|e| e.object == "oPDummy5")
        .expect("title exit creates its ascent actor");
    assert_eq!(dummy.pos.y, 30.);
    assert_eq!(dummy.vel.y, -1.);
    for _ in 0..63 {
        tick(
            &mut g,
            &InputFrame {
                attack_pressed: true,
                ..Default::default()
            },
        );
        assert_eq!(g.ending.as_ref().unwrap().stage, EndingStage::Exit);
    }
    until(&mut g, 30, |s| s.stage == EndingStage::Credits);
    assert_eq!(g.world.name, "rCredits1");
    assert!(
        g.world
            .entities
            .iter()
            .any(|e| e.object == "oDesertScroll" && e.sprite == "sDesertNight")
    );
    until(&mut g, 3000, |s| s.stage == EndingStage::Complete);
    assert!(g.flags.contains("app_exit_requested"));
    assert!(!g.ending.as_ref().unwrap().record_ready);
    assert_eq!(g.state, RunState::Ending);
}
#[test]
fn alarm_number_passes_decrement_later_alarms_set_by_earlier_callbacks() {
    let mut g = game();
    begin_custom(&mut g);
    for _ in 0..50 {
        g.step(&InputFrame::default());
    }
    assert_eq!(g.ending.as_ref().unwrap().draw_status, 1);
    assert_eq!(g.ending.as_ref().unwrap().alarms[1], 49);
    for _ in 0..48 {
        g.step(&InputFrame::default());
    }
    assert_eq!(g.ending.as_ref().unwrap().draw_status, 1);
    g.step(&InputFrame::default());
    assert_eq!(g.ending.as_ref().unwrap().draw_status, 2);
    assert_eq!(g.ending.as_ref().unwrap().alarms[2], 49);
}
#[test]
fn credits_controller_interleaves_with_scroll_and_camel_resources() {
    for kind in [EndingKind::TitleCredits, EndingKind::Campaign] {
        let mut g = game();
        let mut s = EndingState::new(&g, kind, EndingStage::Credits);
        enter(
            &mut g,
            &mut s,
            EndingStage::Credits,
            if kind == EndingKind::TitleCredits {
                "rCredits1"
            } else {
                "rCredits2"
            },
        );
        s.fade_in = false;
        s.alarms = [-1; 12];
        let camel = spawn(&mut g, &mut s, "oCamel", Vec2::new(161., 144.));
        let desert = g
            .world
            .entities
            .iter()
            .find(|e| e.object == "oDesertScroll")
            .unwrap()
            .id;
        let x = g.world.entity(desert).unwrap().pos.x;
        let upper_layers: Vec<_> = ["oDesertScroll2", "oDesertTopScroll"]
            .into_iter()
            .map(|object| {
                let entity = g
                    .world
                    .entities
                    .iter()
                    .find(|e| e.object == object)
                    .unwrap_or_else(|| panic!("{object} is authored in the credits room"));
                (entity.id, entity.pos.x, object)
            })
            .collect();
        g.ending = Some(s);
        g.state = RunState::Ending;
        g.step(&InputFrame::default());
        assert_eq!(g.world.entity(camel).unwrap().pos.x, 160.);
        assert_eq!(g.ending.as_ref().unwrap().music, "musCredits");
        assert!(!g.ending.as_ref().unwrap().music_looping);
        assert_eq!(g.world.entity(desert).unwrap().pos.x, x);
        for (id, initial_x, object) in &upper_layers {
            assert_eq!(
                g.world.entity(*id).unwrap().pos.x,
                *initial_x,
                "{object} waits for Alarm 1"
            );
        }
        assert_eq!(
            g.ending.as_ref().unwrap().scrolling,
            kind == EndingKind::Campaign
        );
        g.step(&InputFrame::default());
        assert!(g.ending.as_ref().unwrap().scrolling);
        assert_eq!(
            g.world.entity(desert).unwrap().pos.x,
            x + if kind == EndingKind::Campaign { 1. } else { 0. }
        );
        for (id, initial_x, object) in &upper_layers {
            assert_eq!(
                g.world.entity(*id).unwrap().pos.x,
                *initial_x + if kind == EndingKind::Campaign { 1. } else { 0. },
                "{object} waits until the delayed Alarm 1 tick"
            );
        }
        g.step(&InputFrame::default());
        assert_eq!(
            g.world.entity(desert).unwrap().pos.x,
            x + if kind == EndingKind::Campaign { 2. } else { 1. }
        );
        for (id, initial_x, object) in &upper_layers {
            let entity = g.world.entity(*id).unwrap();
            assert_eq!(
                entity.value("scroll"),
                1.0,
                "{object} scroll flag after its delayed Alarm 1"
            );
            assert_eq!(
                entity.pos.x,
                *initial_x + if kind == EndingKind::Campaign { 2. } else { 1. },
                "{object} starts on the delayed Alarm 1 tick"
            );
        }
    }
}
#[test]
fn credits_skip_uses_authored_keyboard_edges_or_held_attack_only() {
    for (kind, room) in [
        (EndingKind::TitleCredits, "rCredits1"),
        (EndingKind::Campaign, "rCredits2"),
    ] {
        for (input, expected) in [
            (
                InputFrame {
                    start_pressed: true,
                    ..Default::default()
                },
                false,
            ),
            (
                InputFrame {
                    attack_pressed: true,
                    ..Default::default()
                },
                false,
            ),
            (
                InputFrame {
                    attack: true,
                    ..Default::default()
                },
                true,
            ),
            (
                InputFrame {
                    credits_keyboard_skip_pressed: true,
                    ..Default::default()
                },
                true,
            ),
        ] {
            let mut g = game();
            let mut s = EndingState::new(&g, kind, EndingStage::Credits);
            enter(&mut g, &mut s, EndingStage::Credits, room);
            s.fade_in = false;
            s.fade_level = 0.;
            s.alarms = [-1; 12];
            spawn(&mut g, &mut s, "oCamel", Vec2::new(200., 144.));
            g.ending = Some(s);
            g.state = RunState::Ending;

            g.step(&input);

            assert_eq!(
                g.ending.as_ref().unwrap().fade_out,
                expected,
                "{room} should match keyboard Enter/Escape or held checkAttack"
            );
        }
    }
}
#[test]
fn title_credits_intro_backdrop_runs_its_authored_step() {
    let mut g = game();
    let mut s = EndingState::new(&g, EndingKind::TitleCredits, EndingStage::Credits);
    enter(&mut g, &mut s, EndingStage::Credits, "rCredits1");
    s.fade_in = false;
    s.alarms = [-1; 12];
    s.alarms[0] = 1;
    let backdrop = g
        .world
        .entities
        .iter()
        .find(|entity| entity.object == "oIntroBG")
        .expect("oCredits1 Create adds the authored intro backdrop")
        .id;
    assert_eq!(g.world.entity(backdrop).unwrap().pos.x, -120.);
    g.ending = Some(s);
    g.state = RunState::Ending;

    // oCredits1 Alarm 0 creates the Camel, then the fresh Step phase runs
    // oIntroBG's lower-resource Step and pins x to view_xview + xOff.
    g.step(&InputFrame::default());

    assert!(
        g.world
            .entities
            .iter()
            .any(|entity| entity.object == "oCamel")
    );
    assert_eq!(g.world.entity(backdrop).unwrap().pos.x, 0.);

    g.camera.x = 8.;
    g.step(&InputFrame::default());
    assert_eq!(
        g.world.entity(backdrop).unwrap().pos.x,
        8.,
        "the camel branch leaves xOff unchanged before pinning to the view"
    );
    g.world.entities.retain(|entity| entity.object != "oCamel");
    g.step(&InputFrame::default());
    assert_eq!(
        g.world.entity(backdrop).unwrap().pos.x,
        7.98,
        "without a camel, a nonzero view decrements xOff by 0.02"
    );
}

#[test]
fn credits_alarm_eight_freezes_existing_scrollers_before_their_step() {
    let mut g = game();
    let mut s = EndingState::new(&g, EndingKind::Campaign, EndingStage::Credits);
    enter(&mut g, &mut s, EndingStage::Credits, "rCredits2");
    s.fade_in = false;
    s.alarms = [-1; 12];
    s.alarms[8] = 1;
    s.scrolling = true;
    s.scroll_started = true;

    let mut actors = Vec::new();
    for (index, object) in [
        "oDesertScroll",
        "oDesertScroll2",
        "oDesertTopScroll",
        "oPalmTreeScroll",
        "oShrubScroll",
    ]
    .into_iter()
    .enumerate()
    {
        let id = spawn(
            &mut g,
            &mut s,
            object,
            Vec2::new(80.0, 64.0 + index as f64 * 16.0),
        );
        let actor = g.world.entity_mut(id).unwrap();
        actor.pos.x = 80.0;
        actor.data.insert("scroll".into(), 1.0);
        actors.push((id, object));
    }
    // Keep the Camel away from the source's initial scrolling threshold.
    spawn(&mut g, &mut s, "oCamel", Vec2::new(200.0, 144.0));
    g.ending = Some(s);
    g.state = RunState::Ending;

    g.step(&InputFrame::default());

    for (id, object) in actors {
        let actor = g.world.entity(id).unwrap();
        assert_eq!(actor.pos.x, 80.0, "{object} must not advance on Alarm 8");
        assert_eq!(
            actor.value("scroll"),
            0.0,
            "{object} is frozen for later Steps"
        );
    }
}

#[test]
fn leaving_r_end_runs_its_room_end_shake_reset() {
    for (source_room, expected_shake) in [("rEnd", 0.), ("rEnd2", 17.)] {
        let mut g = game();
        g.world.name = source_room.into();
        g.data.insert("shake".into(), 17.);
        let mut s = EndingState::new(&g, EndingKind::Campaign, EndingStage::Landing);

        enter(&mut g, &mut s, EndingStage::Landing, "rEnd3");

        assert_eq!(
            g.data["shake"], expected_shake,
            "only oEnd's Room End clears the source shake global"
        );
    }
}

#[test]
fn authored_chamber_lava_uses_its_source_create_animation_speed() {
    let mut g = game();
    g.generation_revision = crate::model::GenerationRevision::SourceClassicV2;
    let mut s = EndingState::new(&g, EndingKind::Campaign, EndingStage::Chamber);
    enter(&mut g, &mut s, EndingStage::Chamber, "rEnd");
    let lava = g
        .world
        .entities
        .iter()
        .find(|entity| entity.object == "oLava")
        .expect("rEnd has animated lava instances")
        .id;
    let lava_entity = g.world.entity(lava).unwrap();
    assert_eq!(lava_entity.value("animation_speed"), 0.4);
    assert_eq!(
        lava_entity.text.get("type").map(String::as_str),
        Some("Lava")
    );
    assert_eq!(lava_entity.value("lava_initialized"), 1.0);
    assert!((100.0..=300.0).contains(&lava_entity.value("spurt_time")));
    assert_eq!(
        lava_entity.value("spurt_counter"),
        lava_entity.value("spurt_time")
    );
    g.ending = Some(s);

    let before = g.world.entity(lava).unwrap().animation;
    g.step(&InputFrame::default());
    assert_eq!(g.world.entity(lava).unwrap().animation, before + 0.4);
}

#[test]
fn authored_lava_create_consumes_one_source_rng_draw_per_instance_in_room_order() {
    let mut g = game();
    g.generation_revision = crate::model::GenerationRevision::SourceClassicV2;
    let first = g.world.spawn("oLava", Vec2::new(32.0, 48.0));
    let second = g.world.spawn("oLava", Vec2::new(64.0, 48.0));
    let mut expected = g.rng.clone();
    let first_time = 100 + expected.range(201);
    let second_time = 100 + expected.range(201);
    let next = expected.next_u64();
    let instances: Vec<AuthoredInstance> = serde_json::from_value(serde_json::json!([
        {"object": "oLava", "x": 32.0, "y": 48.0},
        {"object": "oLava", "x": 64.0, "y": 48.0}
    ]))
    .unwrap();

    initialize_room_terrain_creates(&mut g, &instances);

    assert_eq!(
        g.world.entity(first).unwrap().value("spurt_time"),
        first_time as f64
    );
    assert_eq!(
        g.world.entity(second).unwrap().value("spurt_time"),
        second_time as f64
    );
    assert_eq!(g.rng.next_u64(), next);
}
#[test]
fn higher_resource_newborn_steps_and_animation_follow_the_source_phases() {
    let mut g = game();
    begin_custom(&mut g);
    let mut s = g.ending.take().unwrap();
    let kiss = spawn(&mut g, &mut s, "oDamselKiss", Vec2::new(184., 184.));
    let actor = g.world.entity_mut(kiss).unwrap();
    actor.sprite = "sDamselKissL".into();
    actor.animation = 7.;
    g.ending = Some(s);
    g.step(&InputFrame::default());
    let heart = g
        .world
        .entities
        .iter()
        .find(|e| e.object == "oHeart")
        .unwrap();
    assert_eq!(
        heart.pos,
        Vec2::new(176., 175.),
        "Heart624 steps on its birth frame after Kiss623"
    );
    assert_eq!(g.world.entity(kiss).unwrap().animation, 7.5);

    let mut g = Game::shell(29, RulesPreset::Classic);
    g.player.equipment.insert("Cape".into());
    begin_exit(&mut g, EndingKind::Transition);
    until(&mut g, 100, |s| s.stage == EndingStage::Transition);
    let dummy = g
        .world
        .entities
        .iter()
        .find(|e| e.object == "oPDummy")
        .unwrap()
        .id;
    let actor = g.world.entity_mut(dummy).unwrap();
    actor.state = 99;
    actor.sprite = "sPExit".into();
    actor.animation = crate::catalog::sprite_frame_count("sPExit") as f64 - 1.;
    let expected = Vec2::new(actor.pos.x, actor.pos.y + 4.);
    g.step(&InputFrame::default());
    assert!(g.world.entity(dummy).is_none());
    assert_eq!(
        g.world
            .entities
            .iter()
            .find(|e| e.object == "oCape")
            .unwrap()
            .pos,
        expected,
        "Cape Step runs before the later global AnimationEnd phase destroys Dummy"
    );
    g.step(&InputFrame::default());
    assert!(!g.world.entities.iter().any(|e| e.object == "oCape"));
}

#[test]
fn damsel_kiss_animation_end_restores_the_source_role_sprite() {
    for (sprite, standing_sprite) in [("sDamselKissL", "sDamselLeft"), ("sPKissL", "sStandLeft")] {
        let mut g = game();
        begin_custom(&mut g);
        let mut s = g.ending.take().unwrap();
        let kiss = spawn(&mut g, &mut s, "oDamselKiss", Vec2::new(184., 184.));
        let actor = g.world.entity_mut(kiss).unwrap();
        actor.sprite = sprite.into();
        actor.animation = crate::catalog::sprite_frame_count(sprite) as f64 - 0.5;
        actor.set_image_speed(0.5);
        g.ending = Some(s);

        g.step(&InputFrame::default());

        let actor = g.world.entity(kiss).unwrap();
        assert_eq!(actor.value("kissed"), 1.0, "{sprite}");
        assert_eq!(actor.sprite, standing_sprite, "{sprite}");
    }
}

#[test]
fn transition_dummy_rechecks_stopped_state_before_tunnel_interaction() {
    let mut g = game();
    let point = Vec2::new(108., 100.);
    let kiss = g.world.spawn("oDamselKiss", point);
    let actor = g.world.entity_mut(kiss).unwrap();
    actor.set_sprite("sDamselKissL");
    actor.data.insert("kissed".into(), 0.);
    let tunnel = g.world.spawn("oTunnelMan", point);
    let actor = g.world.entity_mut(tunnel).unwrap();
    actor.set_sprite("sTunnelLeft");
    actor.data.insert("talk".into(), 0.);
    assert!(
        g.world
            .entity(kiss)
            .unwrap()
            .sprite_bounds()
            .contains(point)
    );
    assert!(
        g.world
            .entity(tunnel)
            .unwrap()
            .sprite_bounds()
            .contains(point)
    );

    let mut ending = EndingState::new(&g, EndingKind::Transition, EndingStage::Transition);
    let mut dummy = Entity::new(900, "oPDummy", Vec2::new(100., 100.));
    dummy.set_sprite("sStandLeft");
    dummy_step(&mut g, &mut ending, &mut dummy);

    assert_eq!(dummy.state, 99, "the Damsel kiss stops the dummy");
    assert_eq!(g.world.entity(tunnel).unwrap().value("talk"), 0.);

    g.world
        .entity_mut(kiss)
        .unwrap()
        .data
        .insert("kissed".into(), 1.);
    dummy.state = 0;
    dummy_step(&mut g, &mut ending, &mut dummy);
    assert_eq!(g.world.entity(tunnel).unwrap().value("talk"), 1.);
}

#[test]
fn transition_tally_hurry_and_kiss_reward_remain_independent_of_animation() {
    let mut g = Game::shell(22, RulesPreset::Classic);
    g.world.level = 2;
    g.data.insert("gold".into(), 2.);
    g.data.insert("bats".into(), 1.);
    g.data.insert("xmoney".into(), 350.);
    g.data.insert("pending_damsel_kisses".into(), 3.);
    begin_exit(&mut g, EndingKind::Transition);
    until(&mut g, 100, |s| s.stage == EndingStage::Transition);
    tick(
        &mut g,
        &InputFrame {
            attack_pressed: true,
            ..Default::default()
        },
    );
    for _ in 0..28 {
        tick(&mut g, &InputFrame::default());
        assert_eq!(g.ending.as_ref().unwrap().draw_loot, -2);
    }
    until(&mut g, 100, |s| s.draw_loot == 2 && s.money_count == 350);
    assert!(g.ending.as_ref().unwrap().is_loot);
    assert!(g.ending.as_ref().unwrap().is_kills);
    assert_eq!(g.player.health, 4.0);
    assert_eq!(g.data["pending_damsel_kisses"], 3.);
    tick(
        &mut g,
        &InputFrame {
            attack_pressed: true,
            ..Default::default()
        },
    );
    assert_eq!(g.state, RunState::Transition);
    assert!(
        g.world
            .entities
            .iter()
            .any(|e| e.object == "oDamselKiss" && e.value("kissed") == 0.)
    );
    g.next_level();
    assert_eq!(g.player.health, 5.0);
}
#[test]
fn cinematic_particles_use_source_motion_and_event_lifetimes() {
    let mut g = game();
    begin_custom(&mut g);
    let mut s = g.ending.take().unwrap();
    let heart = spawn(&mut g, &mut s, "oHeart", Vec2::new(200., 80.));
    let poof = spawn(&mut g, &mut s, "oPoof", Vec2::new(220., 80.));
    let flame = spawn(&mut g, &mut s, "oVolcanoFlame", Vec2::new(240., 100.));
    let initial = g.world.entity(flame).unwrap().clone();
    assert!((-4.0..=4.0).contains(&initial.vel.x));
    assert!((-3.0..=-1.0).contains(&initial.vel.y));
    assert!((0.1..=0.6 + f64::EPSILON).contains(&initial.value("gravity")));
    g.ending = Some(s);
    g.step(&InputFrame::default());
    assert_eq!(g.world.entity(heart).unwrap().pos.y, 79.);
    let moved = g.world.entity(flame).unwrap();
    assert_eq!(
        moved.pos,
        Vec2::new(initial.pos.x + initial.vel.x, initial.pos.y + initial.vel.y)
    );
    assert_eq!(moved.vel.y, initial.vel.y + initial.value("gravity"));
    for _ in 1..14 {
        g.step(&InputFrame::default());
    }
    assert!(g.world.entity(poof).is_some());
    g.step(&InputFrame::default());
    assert!(g.world.entity(poof).is_none());
    for _ in 15..29 {
        g.step(&InputFrame::default());
    }
    assert_eq!(g.world.entity(heart).unwrap().pos.y, 51.);
    g.step(&InputFrame::default());
    assert!(g.world.entity(heart).is_none());
}
fn activate_fixture_exit(g: &mut Game) {
    for x in 0..g.world.width {
        g.world.set_tile(x, 3, "oBlock");
    }
    g.player.pos = Vec2::new(40., 40.);
    g.player.previous_pos = g.player.pos;
    g.world.spawn("oExit", Vec2::new(32., 32.));
    g.step(&InputFrame {
        up: true,
        ..Default::default()
    });
    assert_eq!(g.ending.as_ref().unwrap().stage, EndingStage::Exit);
}
#[test]
fn cinematic_animation_keeps_stable_draw_depth_order_across_frames() {
    let mut g = game();
    begin_custom(&mut g);
    let first = g.world.spawn("oPoof", Vec2::new(40., 40.));
    let later = g.world.spawn("oPoof", Vec2::new(80., 40.));
    g.world
        .entity_mut(first)
        .unwrap()
        .data
        .insert("depth".into(), 1.);
    g.world
        .entity_mut(later)
        .unwrap()
        .data
        .insert("depth".into(), 100.);
    g.step(&InputFrame::default());
    let order = &g.ending.as_ref().unwrap().animation_order;
    assert!(order.iter().position(|id| *id == later) < order.iter().position(|id| *id == first));
    g.world
        .entity_mut(first)
        .unwrap()
        .data
        .insert("depth".into(), 100.);
    g.step(&InputFrame::default());
    let order = &g.ending.as_ref().unwrap().animation_order;
    assert!(
        order.iter().position(|id| *id == later) < order.iter().position(|id| *id == first),
        "equal depths preserve the prior global order rather than reverting to creation order"
    );
}
#[test]
fn cinematic_draw_view_precedes_actor_animation() {
    let mut g = game();
    begin_exit(&mut g, EndingKind::Campaign);
    until(&mut g, 100, |s| s.stage == EndingStage::Chamber);
    let id = g
        .world
        .entities
        .iter()
        .find(|e| e.object == "oPDummy")
        .unwrap()
        .id;
    let before = g.world.entity(id).unwrap().animation;
    g.step(&InputFrame::default());
    assert_eq!(g.presentation().world.entity(id).unwrap().animation, before);
    assert!(g.presentation().ending.is_some());
    assert_ne!(g.world.entity(id).unwrap().animation, before);
}
#[test]
fn cinematic_fade_snapshots_tick_start_and_resets_on_room_entry() {
    let mut g = game();
    begin_custom(&mut g);
    assert_eq!(
        g.ending.as_ref().unwrap().previous_fade_level,
        g.ending.as_ref().unwrap().fade_level
    );
    let before = g.ending.as_ref().unwrap().fade_level;
    g.step(&InputFrame::default());
    assert_eq!(g.ending.as_ref().unwrap().previous_fade_level, before);
    let mut state = g.ending.take().unwrap();
    state.fade_level = 0.37;
    state.previous_fade_level = 0.62;
    enter(&mut g, &mut state, EndingStage::Credits, "rCredits1");
    assert_eq!(state.previous_fade_level, state.fade_level);
    assert_eq!(state.fade_level, 1.);
}
#[test]
fn tunnel_first_visit_sentinel_and_dialogue_hold_repeat_and_payment() {
    let mut first = Game::shell(24, RulesPreset::Classic);
    first.world.level = 4;
    first.player.money = 100_000;
    first.data.insert("tunnel1_remaining".into(), 100_001.);
    assert_eq!(
        crate::progression::apply_donation(&mut first, 1, 100_000),
        0
    );
    assert_eq!(first.player.money, 100_000);
    activate_fixture_exit(&mut first);
    until(&mut first, 100, |s| s.stage == EndingStage::Transition);
    assert_eq!(first.data["tunnel1_remaining"], 100_000.);
    assert!(
        !first
            .world
            .entities
            .iter()
            .any(|e| e.object == "oTunnelMan")
    );

    let mut g = Game::shell(25, RulesPreset::Classic);
    g.world.level = 4;
    g.player.money = 100_000;
    g.data
        .insert("tunnel1_remaining".into(), first.data["tunnel1_remaining"]);
    activate_fixture_exit(&mut g);
    until(&mut g, 100, |s| s.stage == EndingStage::Transition);
    let tunnel = g
        .world
        .entities
        .iter()
        .find(|e| e.object == "oTunnelMan")
        .unwrap()
        .id;
    for _ in 0..60 {
        if g.world.entity(tunnel).unwrap().value("talk") == 1. {
            break;
        }
        g.step(&InputFrame::default());
    }
    assert_eq!(g.world.entity(tunnel).unwrap().value("talk"), 1.);
    let start = InputFrame {
        start_pressed: true,
        ..Default::default()
    };
    g.step(&start);
    assert_eq!(
        g.world.entity(tunnel).unwrap().value("talk"),
        1.,
        "Start accelerates the tally without advancing source Attack-only dialogue"
    );
    assert!(g.ending.as_ref().unwrap().hurry_up);
    g.step(&InputFrame {
        up: true,
        up_pressed: true,
        ..Default::default()
    });
    assert_eq!(
        g.world.entity(tunnel).unwrap().value("donate"),
        100.,
        "oTransition accepts a direction press during the introductory line"
    );
    g.step(&InputFrame::default());
    let attack = InputFrame {
        attack_pressed: true,
        ..Default::default()
    };
    g.step(&attack);
    assert_eq!(g.world.entity(tunnel).unwrap().value("talk"), 2.);
    g.step(&InputFrame {
        up: true,
        up_pressed: true,
        ..Default::default()
    });
    assert_eq!(
        g.world.entity(tunnel).unwrap().value("donate"),
        200.,
        "oTransition applies each fresh direction press immediately"
    );
    let up = InputFrame {
        up: true,
        ..Default::default()
    };
    for _ in 0..19 {
        g.step(&up);
    }
    assert_eq!(g.world.entity(tunnel).unwrap().value("donate"), 200.);
    g.step(&up);
    assert_eq!(g.world.entity(tunnel).unwrap().value("donate"), 300.);
    for _ in 0..79 {
        g.step(&up);
    }
    assert_eq!(g.world.entity(tunnel).unwrap().value("donate"), 8200.);
    let before = g.world.entity(tunnel).unwrap().value("donate");
    g.step(&up);
    assert_eq!(
        g.world.entity(tunnel).unwrap().value("donate"),
        before + 1000.
    );
    let donation = g.world.entity(tunnel).unwrap().value("donate");
    g.step(&start);
    assert_eq!(g.world.entity(tunnel).unwrap().value("talk"), 2.);
    assert_eq!(
        g.player.money, 100_000,
        "Start must not pay the requested donation"
    );
    g.step(&attack);
    assert_eq!(g.world.entity(tunnel).unwrap().value("talk"), 3.);
    assert_eq!(g.data["tunnel1_remaining"], 100_000. - donation);
    assert_eq!(g.player.money as f64, 100_000. - donation);
    assert_eq!(
        g.state,
        RunState::Ending,
        "payment click cannot also advance the room"
    );
    g.step(&start);
    assert_eq!(g.state, RunState::Transition);
}
#[test]
fn transition_dark_level_eligibility_uses_source_remainder_seconds() {
    for (milliseconds, disabled) in [
        (21_000, false),
        (61_000, true),
        (80_999, true),
        (81_000, false),
    ] {
        let mut g = Game::shell(26, RulesPreset::Classic);
        g.flags.insert("no_dark_level".into());
        g.data.insert("xtime".into(), milliseconds as f64 - 960.);
        activate_fixture_exit(&mut g);
        until(&mut g, 100, |s| s.stage == EndingStage::Transition);
        assert_eq!(g.ending.as_ref().unwrap().level_time_ms, milliseconds);
        until(&mut g, 100, |s| s.draw_loot > -2);
        assert_eq!(
            g.flags.contains("no_dark_level"),
            disabled,
            "source milliseconds {milliseconds}"
        );
    }
}

#[test]
fn city_of_gold_persists_through_level_fifteen_then_clears_for_olmec() {
    // oPlayer1 Step advances currLevel before Animation End; the latter
    // clears cityOfGold only when that new value is 16. Verify the flag
    // changes at that source callback and controls the following room.
    for (level, expected_next_name, expected_city) in
        [(14, "City of Gold", true), (15, "Olmec's Lair", false)]
    {
        let mut game = Game::shell(level, RulesPreset::Classic);
        game.world = World::new(40, 20, Area::Temple, level);
        game.flags.insert("cityOfGold".into());
        game.flags.insert("city_of_gold".into());
        activate_fixture_exit(&mut game);
        assert_eq!(game.data["next_level"], f64::from(level + 1));

        until(&mut game, 100, |state| {
            state.stage == EndingStage::Transition
        });
        assert_eq!(
            game.flags.contains("cityOfGold") || game.flags.contains("city_of_gold"),
            expected_city,
            "city flag after exiting level {level}"
        );

        game.next_level();
        assert_eq!(game.world.name, expected_next_name, "after level {level}");
    }
}

#[test]
fn natural_treasure_pickup_and_door_show_and_consume_transition_icon_once() {
    for (object, category, sprite, lifetime, expected_money) in [
        ("oRuby", "rubies", "sRuby", Some("collected:oRuby"), 400),
        ("oScarab", "scarabs", "sScarabDisp", None, 4000),
    ] {
        let mut g = Game::shell(27, RulesPreset::Classic);
        g.world = World::new(40, 20, Area::Mines, 1);
        for x in 0..40 {
            g.world.set_tile(x, 3, "oBlock");
        }
        g.player.pos = Vec2::new(40., 40.);
        g.player.previous_pos = g.player.pos;
        let pos = Vec2::new(32., 32.);
        let item = g.world.spawn(object, pos);
        g.world
            .entity_mut(item)
            .unwrap()
            .data
            .insert("gravity".into(), 0.);
        g.world.spawn("oExit", Vec2::new(280., 32.));
        g.step(&InputFrame::default());
        assert_eq!(g.player.money, 0, "{object} queues its collection payout");
        for _ in 1..75 {
            g.step(&InputFrame::default());
        }
        assert_eq!(g.data[category], 1., "source category for {object}");
        if let Some(key) = lifetime {
            assert_eq!(g.data[key], 1.);
        }
        assert_eq!(g.player.money, expected_money, "source payout for {object}");
        let walk = InputFrame {
            right: true,
            up: true,
            ..Default::default()
        };
        for _ in 0..250 {
            g.step(&walk);
            if g.state == RunState::Ending {
                break;
            }
        }
        until(&mut g, 100, |s| s.stage == EndingStage::Transition);
        until(&mut g, 100, |s| s.draw_loot == 2);
        assert_eq!(g.ending.as_ref().unwrap().level_money(), expected_money);
        assert!(g.ending.as_ref().unwrap().is_loot);
        assert_eq!(g.data[category], 0.);
        if let Some(key) = lifetime {
            assert_eq!(g.data[key], 1.);
        }
        assert_eq!(g.player.money, expected_money);
        assert_eq!(
            g.world
                .entities
                .iter()
                .filter(|e| e.object == "oSprite" && e.sprite == sprite)
                .count(),
            1,
            "one source icon for {object}"
        );
    }
}

#[test]
fn source_transition_room_steps_apply_the_authored_wall_boundary() {
    let cases: &[(Area, u32, &str, &[&str])] = &[
        (Area::Jungle, 5, "rTransition1x", &["oLush"]),
        (Area::Jungle, 6, "rTransition2", &["oLush"]),
        (Area::Jungle, 9, "rTransition2x", &["oLush", "oDark"]),
        (Area::Ice, 10, "rTransition3", &["oDark"]),
        (Area::Ice, 13, "rTransition3x", &["oDark", "oTemple"]),
        (Area::Temple, 14, "rTransition4", &["oTemple"]),
    ];

    for (index, (area, next, room, families)) in cases.iter().enumerate() {
        let mut game = Game::shell(index as u32 + 1, RulesPreset::Classic);
        game.world = World::new(40, 20, *area, *next - 1);
        game.world.name = "rLevel".into();
        game.data.insert("next_level".into(), f64::from(*next));
        begin_exit(&mut game, EndingKind::Transition);

        for _ in 0..100 {
            if game.world.name == *room
                && game
                    .ending
                    .as_ref()
                    .is_some_and(|ending| ending.stage == EndingStage::Transition)
            {
                break;
            }
            game.step(&InputFrame::default());
        }
        assert_eq!(game.world.name, *room);
        assert_eq!(game.ending.as_ref().unwrap().stage, EndingStage::Transition);

        for family in *families {
            let floor_index = game
                .world
                .tiles
                .iter()
                .enumerate()
                .find(|(index, tile)| {
                    tile.object == *family && *index / game.world.width * 16 == 224
                })
                .map(|(index, _)| index)
                .expect("authored transition terrain reaches scrSetupWalls(224)");
            let floor = Vec2::new(
                (floor_index % game.world.width) as f64 * 16.0 + 8.0,
                (floor_index / game.world.width) as f64 * 16.0 + 8.0,
            );
            let metadata = game
                .world
                .entities
                .iter()
                .find(|entity| {
                    entity.alive && entity.object == "oTerrainMetadata" && entity.pos == floor
                })
                .expect("SetupWalls materializes terrain metadata");
            assert_eq!(
                metadata.value("terrain_setup_initialized"),
                1.0,
                "{room} {family}"
            );
            assert_eq!(metadata.value("down"), 1.0, "{room} {family} floor bound");
            assert_eq!(
                metadata.value("terrain_initialized"),
                1.0,
                "{room} {family} Create runs before SetupWalls"
            );
            assert_eq!(
                metadata.value(if *family == "oLush" {
                    "source_ground_lush_created"
                } else {
                    "source_room_terrain_created"
                }),
                1.0
            );
            assert!((1.0..=100.0).contains(&metadata.value("n")));
        }
    }
}

#[test]
fn source_transition_room_terrain_creates_preserve_instance_rng_and_inherited_fields() {
    let cases: &[(Area, u32, &str, &[&str])] = &[
        (Area::Jungle, 5, "rTransition1x", &["oLush"]),
        (Area::Jungle, 6, "rTransition2", &["oLush"]),
        (Area::Jungle, 9, "rTransition2x", &["oLush", "oDark"]),
        (Area::Ice, 10, "rTransition3", &["oDark"]),
        (Area::Ice, 13, "rTransition3x", &["oDark", "oTemple"]),
        (Area::Temple, 14, "rTransition4", &["oTemple"]),
    ];
    let rooms: serde_json::Value =
        serde_json::from_str(include_str!("../../../../assets/cinematics.json")).unwrap();

    for (index, (area, next, room_name, families)) in cases.iter().enumerate() {
        let mut game = Game::shell(index as u32 + 101, RulesPreset::Classic);
        game.generation_revision = crate::model::GenerationRevision::SourceClassicV2;
        game.world = World::new(40, 16, *area, *next - 1);
        game.world.name = "rLevel".into();
        game.rng = crate::model::Rng::new(index as u32 + 301);

        let instances = rooms["rooms"][*room_name]["instances"].as_array().unwrap();
        let mut expected_rng = game.rng.clone();
        let mut expected_n = BTreeMap::new();
        for instance in instances {
            let object = instance["object"].as_str().unwrap();
            let x = instance["x"].as_f64().unwrap() as i32;
            let y = instance["y"].as_f64().unwrap() as i32;
            let n = match object {
                "oBrick" => {
                    expected_rng.range(10);
                    1 + expected_rng.range(100)
                }
                "oLush" | "oDark" | "oTemple" => 1 + expected_rng.range(100),
                _ => continue,
            };
            expected_n.insert((x, y), (object, n));
        }

        load_room(&mut game, room_name);

        let mut observed_gold =
            BTreeMap::from([("oLush", false), ("oDark", false), ("oTemple", false)]);
        for ((x, y), (object, n)) in expected_n {
            let tile = game
                .world
                .tile(x / 16, y / 16)
                .unwrap_or_else(|| panic!("{room_name} missing {object} tile at {x},{y}"));
            assert_eq!(tile.object, object, "{room_name} tile at {x},{y}");
            let metadata = game
                .world
                .tile_sprite_metadata(x / 16, y / 16)
                .unwrap_or_else(|| panic!("{room_name} missing Create metadata at {x},{y}"));
            assert_eq!(
                metadata.value("n"),
                f64::from(n),
                "{room_name} {object} at {x},{y}"
            );
            assert_eq!(metadata.value("terrain_initialized"), 1.0);
            assert_eq!(metadata.value("terrain_setup_initialized"), 1.0);
            assert_eq!(metadata.value("invincible"), 0.0, "inherited oSolid Create");
            assert_eq!(metadata.value("shopWall"), 0.0, "inherited oSolid Create");
            assert_eq!(metadata.value("cleanDeath"), 0.0, "inherited oSolid Create");
            assert_eq!(metadata.text.get("type").map(String::as_str), Some("None"));
            assert_eq!(metadata.text.get("treasure").map(String::as_str), Some(""));
            assert_eq!(
                metadata.value(if object == "oLush" {
                    "source_ground_lush_created"
                } else {
                    "source_room_terrain_created"
                }),
                1.0,
                "{room_name} {object} Create dispatch at {x},{y}"
            );

            let gold_sprite = match object {
                "oLush" => &["sLushGold", "sLushGoldBig"][..],
                "oDark" => &["sDarkGold", "sDarkGoldBig"][..],
                "oTemple" => &["sTempleGold", "sTempleGoldBig"][..],
                _ => continue,
            };
            let sprite = metadata
                .text
                .get("terrain_sprite")
                .map(String::as_str)
                .unwrap_or("");
            if gold_sprite.contains(&sprite) {
                observed_gold.insert(object, true);
                assert!(
                    n < 30,
                    "{room_name} {object} gold variant must match Create roll"
                );
                assert_eq!(metadata.value("gold_chunks"), 3.0);
                assert_eq!(
                    metadata.value("gold_nuggets"),
                    f64::from(sprite == gold_sprite[1])
                );
            }
        }
        for family in *families {
            assert!(
                observed_gold[family],
                "{room_name} should retain a source {family} gold variant"
            );
        }
    }
}

#[test]
fn source_end_room_runs_brick_and_temple_creates_in_authored_order() {
    let mut room_game = game();
    room_game.generation_revision = crate::model::GenerationRevision::SourceClassicV2;
    room_game.rng = crate::model::Rng::new(31);
    let room: serde_json::Value =
        serde_json::from_str(include_str!("../../../../assets/cinematics.json")).unwrap();
    let instances = room["rooms"]["rEnd"]["instances"].as_array().unwrap();
    let mut expected_rng = room_game.rng.clone();
    let mut expected_n = BTreeMap::new();
    let mut expected_lava_spurt_times = Vec::new();
    for instance in instances {
        let object = instance["object"].as_str().unwrap();
        let x = instance["x"].as_f64().unwrap() as i32;
        let y = instance["y"].as_f64().unwrap() as i32;
        let n = match object {
            "oBrick" => {
                expected_rng.range(10);
                1 + expected_rng.range(100)
            }
            "oTemple" => 1 + expected_rng.range(100),
            "oLava" => {
                expected_lava_spurt_times.push((x, y, 100 + expected_rng.range(201)));
                continue;
            }
            _ => continue,
        };
        expected_n.insert((x, y), n);
    }

    load_room(&mut room_game, "rEnd");

    for ((x, y), n) in expected_n {
        let metadata = room_game
            .world
            .tile_sprite_metadata(x / 16, y / 16)
            .unwrap_or_else(|| panic!("missing terrain metadata at {x},{y}"));
        assert_eq!(
            metadata.value("n"),
            f64::from(n),
            "terrain Create at {x},{y}"
        );
        assert_eq!(metadata.value("terrain_initialized"), 1.0);
        assert_eq!(metadata.value("source_room_terrain_created"), 1.0);
        assert_eq!(metadata.value("invincible"), 0.0, "inherited oSolid Create");
        assert_eq!(metadata.value("shopWall"), 0.0, "inherited oSolid Create");
        assert_eq!(metadata.value("cleanDeath"), 0.0, "inherited oSolid Create");
        assert_eq!(metadata.text.get("type").map(String::as_str), Some("None"));
        assert_eq!(metadata.text.get("treasure").map(String::as_str), Some(""));
    }
    assert_eq!(expected_lava_spurt_times.len(), 36);
    for (x, y, expected_time) in expected_lava_spurt_times {
        let lava = room_game
            .world
            .entities
            .iter()
            .find(|entity| entity.object == "oLava" && entity.pos == Vec2::new(x as f64, y as f64))
            .unwrap_or_else(|| panic!("missing authored oLava at {x},{y}"));
        assert_eq!(
            lava.value("spurt_time"),
            f64::from(expected_time),
            "Create RNG at {x},{y}"
        );
        assert_eq!(lava.value("spurt_counter"), f64::from(expected_time));
        assert_eq!(lava.value("lava_initialized"), 1.0);
        assert_eq!(lava.text.get("type").map(String::as_str), Some("Lava"));
        assert_eq!(lava.image_speed(), 0.4);
    }
    assert!(
        room_game
            .world
            .tiles
            .iter()
            .enumerate()
            .any(|(index, tile)| {
                if tile.object != "oTemple" {
                    return false;
                }
                let x = (index % room_game.world.width) as i32;
                let y = (index / room_game.world.width) as i32;
                room_game
                    .world
                    .tile_sprite_metadata(x, y)
                    .and_then(|metadata| metadata.text.get("terrain_sprite"))
                    .is_some_and(|sprite| {
                        matches!(sprite.as_str(), "sTempleGold" | "sTempleGoldBig")
                    })
            })
    );

    let mut city = game();
    city.generation_revision = crate::model::GenerationRevision::SourceClassicV2;
    city.flags.insert("cityOfGold".into());
    load_room(&mut city, "rEnd");
    assert!(city.world.tiles.iter().enumerate().all(|(index, tile)| {
        if tile.object != "oTemple" {
            return true;
        }
        let x = (index % city.world.width) as i32;
        let y = (index / city.world.width) as i32;
        city.world
            .tile_sprite_metadata(x, y)
            .and_then(|metadata| metadata.text.get("terrain_sprite"))
            .is_some_and(|sprite| sprite.starts_with("sGTemple"))
    }));
}

#[test]
fn transition_cape_and_punishment_ball_chain_follow_the_running_dummy() {
    let mut g = Game::shell(28, RulesPreset::Classic);
    g.player.equipment.insert("Cape".into());
    g.data.insert("kali_punish".into(), 2.);
    begin_exit(&mut g, EndingKind::Transition);
    until(&mut g, 100, |s| s.stage == EndingStage::Transition);
    let ball = g
        .world
        .entities
        .iter()
        .find(|e| e.object == "oBall2")
        .unwrap()
        .id;
    let start = g.world.entity(ball).unwrap().pos;
    for _ in 0..40 {
        g.step(&InputFrame::default());
    }
    let dummy = g
        .world
        .entities
        .iter()
        .find(|e| e.object == "oPDummy")
        .unwrap();
    let cape = g
        .world
        .entities
        .iter()
        .find(|e| e.object == "oCape")
        .unwrap();
    assert_eq!(cape.pos, Vec2::new(dummy.pos.x - 4., dummy.pos.y - 2.));
    assert_eq!(cape.sprite, "sCapeRight");
    assert_eq!(cape.value("depth"), 100.);
    let ball = g.world.entity(ball).unwrap();
    assert!(
        ball.pos.x > start.x,
        "inherited physics plus tether must advance the ball"
    );
    assert!(
        ball.pos.y > start.y,
        "inherited gravity must lower the ball to the floor"
    );
    let links = g
        .world
        .entities
        .iter()
        .filter(|e| e.object == "oChain2")
        .collect::<Vec<_>>();
    assert_eq!(links.len(), 4);
    for link in links {
        assert_eq!(link.text.get("type").map(String::as_str), Some("Chain"));
        let fraction = link.value("linkVal") / 4.;
        assert_eq!(
            link.pos,
            Vec2::new(
                ball.pos.x + (dummy.pos.x - ball.pos.x) * fraction,
                ball.pos.y + (dummy.pos.y - ball.pos.y) * fraction
            )
        );
    }
    for _ in 0..150 {
        g.step(&InputFrame::default());
    }
    assert!(
        !g.world
            .entities
            .iter()
            .any(|e| e.object == "oPDummy" || e.object == "oCape")
    );
    let last = g
        .world
        .entities
        .iter()
        .find(|e| e.object == "oChain2" && e.value("linkVal") == 4.)
        .unwrap();
    assert_eq!(last.pos, Vec2::new(280., 184.));
}
#[test]
fn real_exit_lava_death_enters_a_running_tally_without_reviving_player() {
    use crate::characters::{self, Character};
    use crate::model::GameEvent;
    for rules in [RulesPreset::Classic, RulesPreset::Assisted] {
        for character in [Character::Explorer, Character::Damsel, Character::TunnelMan] {
            // Natural door/animation route; only the arriving hazard is
            // controlled. Neither player life nor its Exit phase is set.
            for (arriving_lava, ankh, last_exit_frame) in [
                (false, false, false),
                (true, false, false),
                (true, false, true),
                (true, true, false),
            ] {
                let mut g = Game::shell(11, rules);
                g.world = crate::model::World::new(40, 20, Area::Mines, 1);
                g.world.name = "Mines".into();
                for x in 0..40 {
                    g.world.set_tile(x, 9, "oHardBlock");
                }
                // Controlled initial campaign room geometry. Ordinary
                // campaign exits use rTransition; no custom adapter flags.
                g.world.entrance = Vec2::new(120., 136.);
                g.player.pos = g.world.entrance;
                g.player.previous_pos = g.player.pos;
                g.spawn("oEntrance", Vec2::new(112., 128.));
                g.spawn("oExit", Vec2::new(128., 128.));
                characters::apply(&mut g, character);
                for _ in 0..8 {
                    g.step(&InputFrame::default());
                }
                let initial_health = g.player.health;
                if ankh {
                    let id = g.spawn("oAnkh", Vec2::new(g.player.pos.x, g.player.pos.y + 4.));
                    // Let oItem's real no-shop Step clear its Create cost.
                    g.step(&InputFrame::default());
                    assert_eq!(g.world.entity(id).unwrap().value("cost"), 0.);
                    g.step(&InputFrame {
                        down: true,
                        attack: true,
                        attack_pressed: true,
                        ..Default::default()
                    });
                    assert!(g.player.has("Ankh"));
                }
                for _ in 0..30 {
                    g.step(&InputFrame {
                        right: true,
                        up: true,
                        ..Default::default()
                    });
                    if g.player.is_exiting() {
                        break;
                    }
                }
                assert!(g.player.is_exiting(), "{rules:?}/{character:?}");
                assert_eq!(g.state, RunState::Ending);
                let exit_sprite = g.player.sprite.clone();
                if last_exit_frame {
                    // Source Step1809..1878 selects a Die sprite on the
                    // next dead Step. A fatal last Exit frame instead
                    // reaches Animation End in this same engine frame.
                    let frames = crate::catalog::sprite_frame_count(&exit_sprite) as f64;
                    for _ in 0..40 {
                        if (g.player.animation + g.player.image_speed()).floor() >= frames {
                            break;
                        }
                        g.step(&InputFrame::default());
                        assert_eq!(g.player.sprite, exit_sprite);
                        assert_eq!(g.ending.as_ref().unwrap().stage, EndingStage::Exit);
                    }
                    assert!((g.player.animation + g.player.image_speed()).floor() >= frames);
                }
                if arriving_lava {
                    g.spawn("oLava", Vec2::new(g.player.pos.x - 8., g.player.pos.y - 8.));
                    g.step(&InputFrame::default());
                    assert!(g.events.contains(&GameEvent::Damage { amount: 99 }));
                    assert_eq!(g.player.sprite, exit_sprite);
                    assert_eq!(g.player.health, if ankh { 4.0 } else { 0.0 });
                    assert_eq!(
                        g.state,
                        if ankh || last_exit_frame {
                            RunState::Ending
                        } else {
                            RunState::Dead
                        }
                    );
                    assert!(!g.player.has("Ankh"));
                    assert_eq!(g.events.contains(&GameEvent::Died), !ankh);
                    // Room replacement intentionally discards draw_view,
                    // so the pre-Animation snapshot cannot be read after
                    // this full Step. Damage/Died plus the unchanged Exit
                    // sprite and HP0 witness the lethal callback boundary.
                    if !last_exit_frame && !ankh {
                        // Early lava leaves enough time for the NEXT dead
                        // Step to select Die. It must NOT finish the exit.
                        // Lava's early source action still subtracts 99
                        // from dead/hidden players. DIED clamps only the
                        // first fatal Step; later Steps retain the damage.
                        for corpse_step in 1..=40 {
                            g.step(&InputFrame::default());
                            assert!(g.events.contains(&GameEvent::Damage { amount: 99 }));
                            assert_eq!(g.player.health, -99.0 * f64::from(corpse_step));
                            assert!(!g.events.contains(&GameEvent::Died));
                            assert_eq!(
                                g.player.data.get("hidden").copied().unwrap_or(0.0),
                                if corpse_step == 1 { 0.0 } else { 1.0 }
                            );
                        }
                        assert_eq!(g.world.name, "Mines");
                        assert_eq!(g.state, RunState::Dead);
                        assert_eq!(g.player.health, -99.0 * 40.0);
                        assert!(!g.player.is_exiting());
                        assert_eq!(
                            g.player.sprite,
                            selected_sprite(&g, "sDieL", "sDamselDieL", "sTunnelDieL")
                        );
                        assert_eq!(g.ending.as_ref().unwrap().stage, EndingStage::Exit);
                        assert!(g.game_over.destination.is_none());
                        continue;
                    }
                }
                let expected_health = if arriving_lava {
                    if ankh { 4.0 } else { 0.0 }
                } else {
                    initial_health
                };
                for _ in 0..40 {
                    if g.ending.as_ref().unwrap().stage != EndingStage::Exit {
                        break;
                    }
                    g.step(&InputFrame::default());
                }
                assert_eq!(g.world.name, "rTransition1");
                assert_eq!(g.ending.as_ref().unwrap().stage, EndingStage::Transition);
                assert_eq!(g.state, RunState::Ending);
                assert_eq!(g.player.health, expected_health);
                assert!(
                    g.game_over.destination.is_none(),
                    "no GameOver acknowledgment was sent"
                );
                let stage_tick = g.ending.as_ref().unwrap().stage_tick;
                for _ in 0..60 {
                    g.step(&InputFrame::default());
                }
                let tally = g.ending.as_ref().unwrap();
                assert_eq!(tally.stage_tick, stage_tick + 60);
                assert!(
                    tally.draw_loot >= 0,
                    "the new room's controller runs after dead-player departure"
                );
                assert_eq!(
                    g.player.health, expected_health,
                    "room routing must not revive the departed player"
                );
            }
        }
    }
}
#[test]
fn lava_spray_requests_flame_only_if_idle_each_source_step() {
    let mut g = game();
    begin_custom(&mut g);
    let mut s = g.ending.take().unwrap();
    spawn(&mut g, &mut s, "oLavaSpray", Vec2::new(40., 220.));
    g.ending = Some(s);
    for _ in 0..3 {
        g.step(&InputFrame::default());
        assert_eq!(g.events.iter().filter(|event|matches!(event,crate::model::GameEvent::SoundIfIdle{name,..} if name=="sndFlame")).count(),1);
        assert!(!g.events.iter().any(
            |event| matches!(event,crate::model::GameEvent::Sound{name,..} if name=="sndFlame")
        ));
    }
}

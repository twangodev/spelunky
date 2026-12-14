const SOURCE_CREATE_SKIPS_DRAWN_SPRITE: &[&str] = &[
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

use crate::{Game, RulesPreset, Vec2};

#[test]
fn source_actor_create_acceleration_projects_for_generated_and_runtime_births() {
    const ACTORS: [&str; 7] = [
        "oBat",
        "oGhost",
        "oScarab",
        "oPiranha",
        "oJaws",
        "oUFO",
        "oDeadFish",
    ];
    let expected_acceleration = |entity: &crate::Entity, object: &str| {
        assert!(
            !super::source_uses_make_active(object),
            "{object} assigns acceleration in its child Create event"
        );
        assert_eq!(entity.value("xAcc"), 0.2, "{object} xAcc");
        assert_eq!(entity.value("yAcc"), 0.2, "{object} yAcc");
    };
    let source_create_draws = |rng: &mut crate::Rng, object: &str| match object {
        // These are their own source Create draws, before the fields
        // projected by source_create_variables.
        "oScarab" => {
            rng.range(21);
        }
        "oPiranha" | "oUFO" => {
            rng.range(2);
        }
        _ => {}
    };

    let mut generated_world = crate::World::new(20, 16, crate::Area::Mines, 1);
    generated_world.source_create_projection = true;
    let mut generated_rng = crate::Rng::new(37);
    let mut generated_expected = generated_rng.clone();
    for (index, object) in ACTORS.into_iter().enumerate() {
        source_create_draws(&mut generated_expected, object);
        let id = crate::creation::spawn_generated_entity(
            &mut generated_world,
            &mut generated_rng,
            object,
            Vec2::new(48.0 + index as f64 * 24.0, 80.0),
        );
        expected_acceleration(generated_world.entity(id).unwrap(), object);
        assert_eq!(
            generated_rng.state_bits(),
            generated_expected.state_bits(),
            "generated {object} Create projection must not shift RNG"
        );
    }

    let mut runtime_game = Game::try_shell(37, RulesPreset::Classic).unwrap();
    let mut runtime_expected = runtime_game.rng.clone();
    for (index, object) in ACTORS.into_iter().enumerate() {
        source_create_draws(&mut runtime_expected, object);
        let id = runtime_game.spawn(object, Vec2::new(48.0 + index as f64 * 24.0, 80.0));
        expected_acceleration(runtime_game.world.entity(id).unwrap(), object);
        assert_eq!(
            runtime_game.rng.state_bits(),
            runtime_expected.state_bits(),
            "runtime {object} Create projection must not shift RNG"
        );
    }
}

#[test]
fn source_shopkeeper2_materializes_inherited_make_active_fields() {
    let mut world = crate::World::new(20, 16, crate::Area::Mines, 1);
    world.source_create_projection = true;
    let mut rng = crate::Rng::new(23);

    let id = crate::creation::spawn_generated_entity(
        &mut world,
        &mut rng,
        "oShopkeeper2",
        Vec2::new(80.0, 64.0),
    );

    let keeper = world.entity(id).expect("generated keeper remains live");
    for (key, expected) in [("xVel", 0.0), ("yVel", 0.0), ("xAcc", 0.0), ("yAcc", 0.0)] {
        assert_eq!(keeper.data.get(key), Some(&expected), "inherited {key}");
    }
    assert_eq!(keeper.value("collision_left"), 2.0);
    assert_eq!(keeper.value("collision_top"), 0.0);
    assert_eq!(keeper.value("collision_right"), 14.0);
    assert_eq!(keeper.value("collision_bottom"), 16.0);
}

#[test]
fn source_crystal_skull_materializes_gold_idols_make_active_fields() {
    let mut game = Game::shell(13, RulesPreset::Classic);
    let runtime_id = game.spawn("oCrystalSkull", Vec2::new(80.0, 64.0));
    let runtime_skull = game.world.entity(runtime_id).unwrap();
    for key in ["xVel", "yVel", "xAcc", "yAcc"] {
        assert_eq!(runtime_skull.value(key), 0.0, "runtime {key}");
    }

    let mut world = crate::World::new(20, 16, crate::Area::Mines, 1);
    world.source_create_projection = true;
    let mut rng = crate::Rng::new(13);
    let generated_id = crate::creation::spawn_generated_entity(
        &mut world,
        &mut rng,
        "oCrystalSkull",
        Vec2::new(80.0, 64.0),
    );
    let generated_skull = world.entity(generated_id).unwrap();
    for key in ["xVel", "yVel", "xAcc", "yAcc"] {
        assert_eq!(generated_skull.value(key), 0.0, "generated {key}");
    }
}

#[test]
fn both_altar_halves_receive_the_inherited_source_create_fields() {
    let mut game = Game::shell(13, RulesPreset::Classic);
    for (index, object) in ["oSacAltarLeft", "oSacAltarRight"].into_iter().enumerate() {
        let id = game.spawn(object, Vec2::new(80.0 + index as f64 * 16.0, 64.0));
        let altar = game.world.entity(id).unwrap();
        assert_eq!(altar.text.get("type").map(String::as_str), Some("Altar"));
        assert_eq!(altar.value("defile"), 1.0);
    }

    let mut world = crate::World::new(20, 16, crate::Area::Mines, 1);
    world.source_create_projection = true;
    let mut rng = crate::Rng::new(13);
    for (index, object) in ["oSacAltarLeft", "oSacAltarRight"].into_iter().enumerate() {
        let id = crate::creation::spawn_generated_entity(
            &mut world,
            &mut rng,
            object,
            Vec2::new(80.0 + index as f64 * 16.0, 64.0),
        );
        let altar = world.entity(id).unwrap();
        assert_eq!(altar.text.get("type").map(String::as_str), Some("Altar"));
        assert_eq!(altar.value("defile"), 1.0);
    }
}

#[test]
fn source_detritus_materializes_inherited_make_active_motion_fields() {
    let assert_motion_fields = |entity: &crate::Entity| {
        for (key, expected) in [
            ("xVel", entity.vel.x),
            ("yVel", entity.vel.y),
            ("xAcc", 0.0),
            ("yAcc", 0.0),
        ] {
            assert_eq!(
                entity.data.get(key),
                Some(&expected),
                "{} {key}",
                entity.object
            );
        }
    };

    let mut runtime_game = Game::shell(37, RulesPreset::Classic);
    runtime_game.generation_revision = crate::GenerationRevision::SourceClassicV2;
    for (index, object) in ["oBlood", "oBone", "oFlame"].into_iter().enumerate() {
        let id = runtime_game.spawn(object, Vec2::new(48.0 + index as f64 * 24.0, 80.0));
        assert_motion_fields(runtime_game.world.entity(id).unwrap());
    }

    let mut producer_game = Game::shell(41, RulesPreset::Classic);
    producer_game.generation_revision = crate::GenerationRevision::SourceClassicV2;
    let blood_id = super::spawn_detritus(&mut producer_game, "oBlood", Vec2::new(80.0, 80.0));
    assert_motion_fields(producer_game.world.entity(blood_id).unwrap());
    let bone_id = super::spawn_detritus(&mut producer_game, "oBone", Vec2::new(104.0, 80.0));
    assert_motion_fields(producer_game.world.entity(bone_id).unwrap());
}

#[test]
fn source_create_assignments_cover_water_lava_and_rubble_families() {
    let mut game = Game::shell(13, RulesPreset::Classic);
    let mut expected_rng = game.rng.clone();
    let expected_ice_alarm = (20 + expected_rng.range(381)) as i32;
    let expected_rng_state = expected_rng.state_bits();
    let ice_bottom = game.spawn("oIceBottom", Vec2::new(72.0, 80.0));
    let ice_bottom = game.world.entity(ice_bottom).unwrap();
    assert_eq!(ice_bottom.text.get("type").map(String::as_str), Some(""));
    assert_eq!(ice_bottom.value("blinkToggle"), 0.0);
    assert_eq!(ice_bottom.alarms[0], expected_ice_alarm);
    assert_eq!(game.rng.state_bits(), expected_rng_state);

    for object in ["oWater", "oWaterSwim"] {
        let id = game.spawn(object, Vec2::new(80.0, 80.0));
        let entity = game.world.entity(id).unwrap();
        assert_eq!(entity.text.get("type").map(String::as_str), Some("Water"));
        assert_eq!(entity.value("checked"), 0.0);
    }

    let lava = game.spawn("oLava", Vec2::new(96.0, 80.0));
    let lava = game.world.entity(lava).unwrap();
    assert_eq!(lava.text.get("type").map(String::as_str), Some("Lava"));
    assert!(!lava.data.contains_key("checked"));
    assert!((100.0..=300.0).contains(&lava.value("spurt_time")));
    assert_eq!(lava.value("randNum"), 201.0);
    assert_eq!(lava.image_speed(), 0.4);

    for (object, kind) in [
        ("oRubble", "None"),
        ("oRubbleSmall", "None"),
        ("oLavaDrip", "None"),
        ("oDrip", "Drip"),
        ("oLeaf", "Leaf"),
    ] {
        let id = game.spawn(object, Vec2::new(112.0, 80.0));
        assert_eq!(
            game.world
                .entity(id)
                .unwrap()
                .text
                .get("type")
                .map(String::as_str),
            Some(kind),
            "{object}"
        );
        assert_eq!(game.world.entity(id).unwrap().value("blinkToggle"), 0.0);
    }
    let drip = super::spawn_runtime_object(&mut game, "oDrip", Vec2::new(128.0, 80.0));
    assert_eq!(
        game.world
            .entity(drip)
            .unwrap()
            .text
            .get("type")
            .map(String::as_str),
        Some("Drip")
    );
    assert_eq!(game.world.entity(drip).unwrap().value("blinkToggle"), 0.0);

    for (object, kind) in [
        ("oEntrance", "Exit"),
        ("oExit", "Exit"),
        ("oXGold", "Exit"),
        ("oXMarket", "Market Exit"),
    ] {
        let id = game.spawn(object, Vec2::new(144.0, 80.0));
        let portal = game.world.entity(id).unwrap();
        assert_eq!(portal.text.get("type").map(String::as_str), Some(kind));
        assert_eq!(portal.text.get("leadsTo").map(String::as_str), Some(""));
    }

    for (object, kind) in [
        ("oSkull", "Skull"),
        ("oLockedChest", "Locked Chest"),
        ("oFlareCrate", "Flare Crate"),
        ("oMagmaMan", "Magma Man"),
        ("oHawkman", "Yeti"),
        ("oCaveman", "Caveman"),
    ] {
        let id = game.spawn(object, Vec2::new(160.0, 96.0));
        let entity = game.world.entity(id).unwrap();
        assert_eq!(entity.text.get("type").map(String::as_str), Some(kind));
        assert_eq!(entity.value("blinkToggle"), 0.0, "{object}");
    }

    for (object, speed) in [("oYellowTrail", 1.0), ("oPoof", 0.4)] {
        let id = game.spawn(object, Vec2::new(176.0, 96.0));
        let entity = game.world.entity(id).unwrap();
        assert_eq!(entity.text.get("type").map(String::as_str), Some(""));
        assert_eq!(entity.value("blinkToggle"), 0.0, "{object}");
        assert_eq!(entity.image_speed(), speed, "{object}");
    }

    let skull = game.spawn("oSkull", Vec2::new(192.0, 96.0));
    let skull = game.world.entity(skull).unwrap();
    assert_eq!(skull.value("collision_left"), -4.0);
    assert_eq!(skull.value("collision_top"), -4.0);
    assert_eq!(skull.value("collision_right"), 4.0);
    assert_eq!(skull.value("collision_bottom"), 4.0);
    for field in ["colTop", "colLeft", "colRight", "colBot"] {
        assert_eq!(skull.value(field), 0.0, "{field}");
    }

    for (object, top) in [("oLockedChest", -2.0), ("oFlareCrate", 0.0)] {
        let id = game.spawn(object, Vec2::new(208.0, 96.0));
        let entity = game.world.entity(id).unwrap();
        assert_eq!(entity.value("collision_left"), -6.0, "{object}");
        assert_eq!(entity.value("collision_top"), top, "{object}");
        assert_eq!(entity.value("collision_right"), 6.0, "{object}");
        assert_eq!(entity.value("collision_bottom"), 8.0, "{object}");
        assert_eq!(entity.value("y_acc"), 0.2, "{object}");
    }
}

#[test]
fn source_create_does_not_run_replaced_drawn_sprite_parent_events() {
    let mut game = Game::shell(31, RulesPreset::Classic);
    for &object in SOURCE_CREATE_SKIPS_DRAWN_SPRITE {
        let id = game.spawn(object, Vec2::new(160.0, 96.0));
        let entity = game
            .world
            .entity(id)
            .unwrap_or_else(|| panic!("{object} Create should leave its instance alive"));
        assert!(
            !entity.data.contains_key("blinkToggle"),
            "{object} replaces the relevant Create event without action_inherited"
        );
    }

    for (index, &object) in SOURCE_CREATE_SKIPS_DRAWN_SPRITE.iter().enumerate() {
        let mut generated =
            crate::Entity::new(10_000 + index as u64, object, Vec2::new(160.0, 96.0));
        super::initialize_source_generated_create(&mut generated);
        assert!(
            !generated.data.contains_key("blinkToggle"),
            "generated {object} must skip the same inherited Create"
        );
    }

    for object in ["oEndPlat", "oOlmec"] {
        let entity = game
            .world
            .entities
            .iter()
            .find(|entity| entity.object == object)
            .unwrap();
        assert!(
            !entity.text.contains_key("type"),
            "{object} does not execute oSolid.Create or oDrawnSprite.Create"
        );
    }
    for object in ["oKaliHead", "oLeaves", "oPlayerSil", "oTreasureSil"] {
        let entity = game
            .world
            .entities
            .iter()
            .find(|entity| entity.object == object)
            .unwrap();
        assert!(
            !entity.text.contains_key("type"),
            "{object} does not inherit oDrawnSprite's empty type"
        );
    }
    for (index, object) in [
        "oEndPlat",
        "oOlmec",
        "oKaliHead",
        "oLeaves",
        "oPlayerSil",
        "oTreasureSil",
    ]
    .into_iter()
    .enumerate()
    {
        let mut generated =
            crate::Entity::new(20_000 + index as u64, object, Vec2::new(160.0, 96.0));
        super::initialize_source_generated_create(&mut generated);
        assert!(
            !generated.text.contains_key("type"),
            "generated {object} must not materialize skipped parent Create variables"
        );
    }
}

#[test]
fn historical_create_projection_does_not_gain_source_only_variables() {
    let mut game = Game::legacy_shell(13, RulesPreset::Classic);
    for object in [
        "oWaterSwim",
        "oLava",
        "oRubble",
        "oDrip",
        "oLeaf",
        "oIceBottom",
        "oEntrance",
        "oExit",
        "oXGold",
        "oXMarket",
        "oSkull",
        "oLockedChest",
        "oFlareCrate",
        "oMagmaMan",
        "oHawkman",
        "oCaveman",
        "oYellowTrail",
        "oPoof",
    ] {
        let id = game.spawn(object, Vec2::new(80.0, 80.0));
        let entity = game.world.entity(id).unwrap();
        assert!(!entity.text.contains_key("type"), "{object}");
        assert!(!entity.data.contains_key("checked"), "{object}");
        assert!(!entity.data.contains_key("blinkToggle"), "{object}");
        assert!(!entity.text.contains_key("leadsTo"), "{object}");
    }

    // Runtime births use the revision-aware path: a legacy Gold Door must
    // retain raw World::spawn behavior instead of acquiring source Create.
    let id = super::spawn_runtime_object(&mut game, "oXGold", Vec2::new(96.0, 80.0));
    let gold_exit = game.world.entity(id).unwrap();
    assert!(!gold_exit.text.contains_key("type"));
    assert!(!gold_exit.text.contains_key("leadsTo"));
}

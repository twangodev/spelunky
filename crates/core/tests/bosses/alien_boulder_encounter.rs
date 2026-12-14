use spelunky_core::{Area, CollisionPrecision, Game, RulesPreset, Vec2, World};

pub(super) fn room(rules: RulesPreset, falling_boulder: bool) -> (Game, u64, Option<u64>, f64) {
    let mut game = Game::shell(7, rules);
    game.world = World::new(48, 16, Area::Ice, 9);
    game.world.name = "rLevel".into();
    for x in 0..game.world.width {
        game.world.set_tile(x, 10, "oBlock");
    }
    // Authored Player birth position. Its source-default Falling state and
    // zero velocity settle naturally on floor160; no state/phase override.
    game.player.pos = Vec2::new(208.0, 152.0);
    game.player.previous_pos = game.player.pos;
    let boss = game.spawn("oAlienBoss", Vec2::new(352.0, 128.0));
    let actor = game.world.entity(boss).unwrap();
    assert_eq!(actor.health, 10);
    assert_eq!(actor.state, 0);
    assert_eq!(actor.facing, -1);
    assert_eq!(actor.sprite, "sAlienBoss");
    assert_eq!(actor.image_speed(), 0.25);
    assert_eq!(actor.value("psychic_recover"), 100.0);
    assert_eq!(actor.vel.y, 0.0);
    // Permit the recorded old missing constructor value here so the old
    // executable must reach the actual crush before the causal assertion.
    let birth_x_velocity = actor.vel.x;
    assert!(birth_x_velocity == 0.0 || birth_x_velocity == 2.5);
    let boulder = falling_boulder.then(|| game.spawn("oBoulder", Vec2::new(352.0, 96.0)));
    if let Some(id) = boulder {
        let block = game.world.entity(id).unwrap();
        assert_eq!(block.pos, Vec2::new(352.0, 96.0));
        assert_eq!(block.vel, Vec2::default());
        assert_eq!(block.value("bounced"), 0.0);
        assert_eq!(block.value("invincible"), 1.0);
    }
    (game, boss, boulder, birth_x_velocity)
}

pub(super) fn approach_first_boss_step(
    game: &mut Game,
    boss: u64,
    boulder: Option<u64>,
    birth_vx: f64,
) {
    // Independently read source gameStepEvent + Boulder own moveTo both move
    // the same velocity before own gravity. Normal object IDs Player319,
    // Boulder521, Boss658 keep the falling Solid ahead of the Boss.
    let player_x = [208.0, 208.0, 210.0, 213.0, 216.0, 219.0, 222.0, 225.0];
    let boulder_y = [96.0, 96.0, 98.0, 102.0, 108.0, 114.0, 122.0, 130.0];
    let camera_x = [16.0, 16.0, 18.0, 21.0, 24.0, 27.0, 30.0, 33.0];
    for tick in 0..8 {
        let actor = game.world.entity(boss).unwrap();
        assert!(
            actor.pos.x >= game.camera.x + 320.0,
            "Boss own Step is still outside its strict viewport on entry"
        );
        game.step(&frame!(right));
        assert_eq!(game.player.pos, Vec2::new(player_x[tick], 152.0));
        assert_eq!(game.camera.x, camera_x[tick]);
        assert_eq!(game.player.health, 4.0);
        assert_eq!(game.player.stun, 0);
        assert_eq!(game.player.invincible, 0);
        let actor = game.world.entity(boss).unwrap();
        assert!(actor.alive && actor.engine_active);
        assert_eq!(actor.pos, Vec2::new(352.0, 128.0));
        assert_eq!(actor.health, 10);
        assert_eq!(actor.state, 0);
        assert_eq!(
            actor.value("psychic_recover"),
            100.0,
            "no Boss own Step has run"
        );
        assert_eq!(
            actor.vel.x, birth_vx,
            "the initial incoming velocity remains untouched"
        );
        assert_eq!(actor.vel.y, 0.0);
        if let Some(id) = boulder {
            let block = game.world.entity(id).unwrap();
            assert!(block.alive && block.engine_active);
            assert_eq!(block.pos, Vec2::new(352.0, boulder_y[tick]));
            assert_eq!(block.vel.x, 0.0);
            assert_eq!(
                block.value("bounced"),
                0.0,
                "no earlier floor bounce supplies a different producer"
            );
        }
    }
    assert_eq!(game.engine_time(), 9);
    assert_eq!(game.camera.x, 33.0);
    let actor = game.world.entity(boss).unwrap();
    assert!(
        actor.pos.x < game.camera.x + 320.0,
        "ordinary camera following now opens the first Boss own Step"
    );
    if let Some(id) = boulder {
        assert!(
            game.world
                .entity(id)
                .unwrap()
                .mask_contains(Vec2::new(360.0, 136.0), CollisionPrecision::BoundingBox)
        );
        assert!(game.world.solid_point_except(Vec2::new(360.0, 136.0), boss));
    } else {
        assert!(!game.world.solid_point_except(Vec2::new(360.0, 136.0), boss));
    }
}

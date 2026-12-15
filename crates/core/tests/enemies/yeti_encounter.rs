use spelunky_core::{catalog, level::Level, *};

pub(super) fn room(start_game: impl Fn(u32) -> Game) -> (Game, u64, u64) {
    let mut level = Level::default();
    level.set_tile(6, 8, '@').unwrap();
    level.set_tile(34, 8, 'X').unwrap();
    level.set_tile(9, 8, 'y').unwrap();
    // The supported ledge stops WALK and establishes a real positive IDLE counter.
    for x in 0..=10 {
        level.set_tile(x, 9, '1').unwrap();
    }
    // A lower platform catches ordinary shot knockback beyond the upper ledge.
    for x in 0..=20 {
        level.set_tile(x, 11, '1').unwrap();
    }
    // Keep the real Pistol Bullet knockback and first landing inside
    // the player's active viewport; the wall is beyond the IDLE ledge.
    for y in 7..=10 {
        level.set_tile(18, y, '1').unwrap();
    }
    // Select only initial source preconditions, never a hit/result or later route.
    for seed in 0..128 {
        let mut game = start_game(seed);
        game.load_custom(&level, "yeti-stun-landing", "");
        if game.rng.clone().range(2) != 1 {
            continue;
        }
        let enemies: Vec<_> = game
            .world
            .entities
            .iter()
            .filter(|e| e.alive && catalog::is_a(&e.object, "oEnemy"))
            .collect();
        if enemies.len() != 1 || enemies[0].object != "oYeti" {
            continue;
        }
        let yeti = enemies[0].id;
        let source = game.world.entity(yeti).unwrap();
        assert_eq!(source.health, 5);
        assert_eq!(source.state, 0);
        assert_eq!(source.vel, Vec2::new(2.5, 0.0));
        assert_eq!(source.value("counter"), 0.0);
        assert_eq!(source.value("bounced"), 0.0);
        let pistol = game.spawn("oPistol", game.player.pos);
        return (game, yeti, pistol);
    }
    panic!("bounded initial-only quiet/right-facing source fixture must exist");
}

pub(super) fn pickup_and_wait_for_idle(game: &mut Game, yeti: u64, pistol: u64) {
    game.step(&frame!(down, attack, attack_pressed));
    assert_eq!(game.player.held, Some(pistol), "actual pickup input");
    let mut saw_walk = false;
    for _ in 0..100 {
        let actor = game.world.entity(yeti).unwrap();
        saw_walk |= actor.state == 1;
        assert_eq!(actor.health, 5);
        assert_eq!(game.player.health, 4.0);
        assert!(!game.world.entities.iter().any(|e| e.object == "oBlood"));
        if actor.state == 0 && actor.value("counter") >= 20.0 {
            assert!(saw_walk);
            assert_eq!(actor.vel.x, 0.0);
            return;
        }
        game.step(&InputFrame::default());
    }
    panic!("ordinary default Yeti must naturally enter a positive-counter IDLE pause");
}

pub(super) fn shoot_paused_yeti(game: &mut Game, yeti: u64, pistol: u64) {
    pickup_and_wait_for_idle(game, yeti, pistol);
    game.step(&frame!(attack, attack_pressed));
    let mut saw_bullet = game
        .world
        .entities
        .iter()
        .any(|e| e.object == "oBullet" && e.vel.x > 0.0);
    let mut hit = false;
    for _ in 0..24 {
        let actor = game.world.entity(yeti).unwrap();
        if actor.health < 5 {
            assert_eq!(
                actor.health, 1,
                "one actual pistol Bullet deals source four damage"
            );
            assert_eq!(actor.state, 98);
            assert_eq!(actor.timer, 20);
            assert!(
                actor.value("counter") > 0.0,
                "real pre-hit idle pause remains in port alias"
            );
            assert_eq!(actor.value("bounced"), 0.0);
            assert!(saw_bullet);
            hit = true;
            break;
        }
        game.step(&InputFrame::default());
        saw_bullet |= game
            .world
            .entities
            .iter()
            .any(|e| e.object == "oBullet" && e.vel.x > 0.0);
    }
    assert!(
        hit,
        "ordinary pickup/fire must genuinely hit the naturally paused Yeti"
    );
}

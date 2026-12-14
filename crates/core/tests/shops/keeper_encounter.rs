use spelunky_core::*;
pub(super) const PRESETS: [RulesPreset; 2] = [RulesPreset::Classic, RulesPreset::Assisted];
pub(super) fn sound(g: &Game, name: &str) -> bool {
    g.events
        .iter()
        .any(|event| matches!(event, GameEvent::Sound{name:actual,..} if actual==name))
}
fn unharmed(g: &Game) {
    assert_eq!(g.player.health, 4.0, "FIXTURE_HERO_HP4");
    assert_eq!(g.player.stun, 0, "FIXTURE_HERO_STUN0");
    assert!(
        !g.player.is_stunned(),
        "FIXTURE_HERO_NO_THROW_OR_STUN_LATCH"
    );
    assert!(
        !g.events
            .iter()
            .any(|event| matches!(event, GameEvent::Damage { .. })),
        "FIXTURE_NO_DAMAGE_EVENT"
    );
}
pub(super) fn step(g: &mut Game, input: &InputFrame) {
    g.step(input);
    unharmed(g);
}
pub(super) fn room(rules: RulesPreset) -> (Game, u64) {
    let mut g = Game::shell(37, rules);
    g.world = World::new(40, 24, Area::Mines, 1);
    g.world.name = "rLevel".into();
    for x in 0..40 {
        g.world.set_tile(x, 10, "oHardBlock");
    }
    // Initial ordinary Running pose is authored, as in the accepted rear Whip
    // source fixture. Keeper health, state, gun, timers and fields are defaults.
    g.player.pos = Vec2::new(182.0, 152.0);
    g.player.previous_pos = g.player.pos;
    g.player.facing = 1;
    g.player.state = PlayerState::Running;
    g.player.grounded = true;
    g.player.vel.x = 4.0;
    g.world.entrance = g.player.pos;
    assert!(!g.player.has("SpikeShoes"));
    let id = g.spawn("oShopkeeper", Vec2::new(160.0, 144.0));
    let e = g.world.entity(id).unwrap();
    assert_eq!(e.state, 0);
    assert_eq!(e.health, 20);
    assert_eq!(e.value("has_gun"), 1.0);
    (g, id)
}
pub(super) fn real_whip_then_first_shot_jump(g: &mut Game, id: u64) {
    let first = g.world.next_id;
    let mut hit = false;
    for frame in 0..16 {
        step(
            g,
            &InputFrame {
                right: true,
                run: true,
                attack: frame == 0,
                attack_pressed: frame == 0,
                ..Default::default()
            },
        );
        let e = g.world.entity(id).unwrap();
        if e.value("whipped") == 0.0 {
            assert_eq!(e.state, 0, "FIXTURE_ATTACK_EARNED_ONLY_BY_WHIP");
            continue;
        }
        assert_eq!(e.state, 2);
        assert_eq!(e.health, 20);
        assert_eq!(e.alarms[0], 10);
        assert!((e.vel.y + 2.0).abs() < 1e-9);
        assert!(sound(g, "sndHit"));
        assert!(
            g.world
                .entities
                .iter()
                .any(|e| e.id >= first && matches!(e.object.as_str(), "oWhip" | "oWhipPre"))
        );
        hit = true;
        break;
    }
    assert!(hit, "FIXTURE_REAL_REAR_WHIP_REQUIRED");
    let first_shot = g.world.next_id;
    let mut source_rng = g.rng.clone();
    for _ in 0..6 {
        let _speed = source_rng.range(3);
        let _spread = source_rng.unit() - source_rng.unit();
    }
    step(g, &frame!(right, run, jump, jump_pressed));
    let e = g.world.entity(id).unwrap();
    assert_eq!(e.state, 2);
    assert_eq!(e.health, 20);
    assert_eq!(e.value("has_gun"), 1.0);
    assert_eq!(e.value("firing"), 30.0);
    assert!(sound(g, "sndShotgun"), "FIXTURE_REAL_FIRST_SHOT");
    assert_eq!(e.facing, 1, "FIXTURE_RIGHT_FIRST_SHOT");
    assert_eq!(
        g.world
            .entities
            .iter()
            .filter(|e| e.id >= first_shot && e.object == "oBullet")
            .count(),
        6,
        "FIXTURE_EXACT_SIX_FIRST_PELLETS"
    );
    assert_eq!(
        g.world
            .entities
            .iter()
            .filter(|e| e.id >= first_shot && e.object == "oShotgunBlastRight")
            .count(),
        1,
        "FIXTURE_EXACT_RIGHT_FIRST_BLAST"
    );
    assert_eq!(
        g.world
            .entities
            .iter()
            .filter(|e| e.id >= first_shot && e.object == "oShotgunBlastLeft")
            .count(),
        0
    );
    assert_eq!(
        g.rng.state_bits(),
        source_rng.state_bits(),
        "FIXTURE_FIRST_SHOT_EXACT_18_RNG_CALLS"
    );
}
// Read-only proxy matches the public Player sprite/transform for contact proof.
pub(super) fn hero_proxy(g: &Game) -> Entity {
    let mut p = Entity::new(0, "oPlayer1", g.player.pos);
    p.sprite = g.player.sprite.clone();
    p.animation = g.player.animation;
    p.data = g.player.data.clone();
    p
}

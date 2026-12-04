//! Historical SplitMix layout geometry acceptance starts at the actual generated entrance. Mines uses
//! full Game.step scheduling and physical key edges; Ice keeps its isolated
//! controller route. Enemy/hazard actors are deliberately excluded, so these
//! establish collision-scene reachability rather than complete-run balance.
//! Canonical layout/controller recordings are separate and do not establish original-runtime parity.
use crate::{Entity, Game, InputFrame, Rng, RulesPreset, catalog, player};
use std::collections::BTreeSet;

#[derive(Clone, Copy)]
enum TraversalMode {
    LegacyFullStep,
    IsolatedController,
    CanonicalFullStep,
}

fn collision_scene_actor(entity: &Entity) -> bool {
    entity.solid
        || catalog::is_a(&entity.object, "oLadder")
        || catalog::is_a(&entity.object, "oPlatform")
        || catalog::is_a(&entity.object, "oWater")
        || entity.object == "oExit"
}

fn traverse_legacy_recording(seed: u64, level: u32, actions: &[u8], mode: TraversalMode) {
    let mut game = Game::legacy_shell(seed, RulesPreset::Classic);
    game.world = super::generate(&mut Rng::legacy(seed), level, &BTreeSet::new());
    game.world.entities.retain(collision_scene_actor);
    traverse_recording(game, actions, mode);
}

fn controller_frames(actions: &[u8]) -> impl Iterator<Item = InputFrame> + '_ {
    actions.iter().flat_map(|&action| {
        (0..6).map(move |phase| {
            let jump = matches!(action, 3 | 4 | 5 | 10 | 11 | 12) && phase < 5;
            InputFrame {
                left: matches!(action, 1 | 3 | 6 | 11),
                right: matches!(action, 2 | 4 | 7 | 12),
                up: matches!(action, 6 | 7 | 8 | 10 | 11 | 12),
                down: action == 9,
                jump,
                jump_pressed: jump && phase == 0,
                jump_released: !jump && phase == 5,
                run: true,
                ..InputFrame::default()
            }
        })
    })
}

fn with_physical_edges(mut input: InputFrame, previous: InputFrame) -> InputFrame {
    input.left_released = previous.left && !input.left;
    input.right_released = previous.right && !input.right;
    input.up_pressed = input.up && !previous.up;
    input.down_pressed = input.down && !previous.down;
    input.jump_pressed = input.jump && !previous.jump;
    input.jump_released = previous.jump && !input.jump;
    input
}

fn traverse_recording(mut game: Game, actions: &[u8], mode: TraversalMode) {
    let seed = game.seed;
    let level = game.world.level;
    let spawn = game.world.entrance;
    game.player.pos = spawn;
    game.player.previous_pos = spawn;
    let full_step = !matches!(mode, TraversalMode::IsolatedController);
    let geometry = full_step.then(|| {
        game.world
            .tiles
            .iter()
            .map(|tile| tile.object.clone())
            .collect::<Vec<_>>()
    });
    if !full_step {
        // The isolated controller still queries the source registration ledger.
        crate::dispatcher::register_instances(&mut game);
    }
    let mut previous = InputFrame::default();
    for recorded in controller_frames(actions) {
        if full_step {
            let input = with_physical_edges(recorded, previous);
            game.step(&input);
            previous = input;
        } else {
            game.tick += 1;
            game.level_tick += 1;
            player::tick(&mut game, &recorded);
        }
        assert!(
            !game.world.solid_at(game.player.pos.x, game.player.pos.y),
            "seed {seed}, level {level}, tick {} player {:?}",
            game.tick,
            game.player.pos
        );
        match mode {
            TraversalMode::LegacyFullStep => {
                assert_eq!(game.state, crate::RunState::Playing);
                assert_eq!(game.player.health, 4.0);
                assert!(!game.player.is_stunned());
            }
            TraversalMode::CanonicalFullStep => assert!(
                game.player.health > 0.0 && game.player.state != crate::PlayerState::Dead,
                "ordinary controller route must remain alive"
            ),
            TraversalMode::IsolatedController => {}
        }
    }
    if let Some(geometry) = geometry {
        assert_eq!(
            game.world
                .tiles
                .iter()
                .map(|tile| tile.object.clone())
                .collect::<Vec<_>>(),
            geometry,
            "must traverse the generated geometry without changing its tiles"
        );
    }
    assert!(game.player.pos.distance(spawn) > 128.0);
    assert!(game.player.grounded, "must reach the actual supported exit");
    assert!(
        game.world
            .entities
            .iter()
            .any(|entity| entity.object == "oExit" && entity.bounds().contains(game.player.pos)),
        "seed {seed}, level {level}, pos {:?}, exit {:?}",
        game.player.pos,
        game.world.exit
    );
}

#[test]
fn legacy_recorded_mines_are_traversed_from_the_entrance_with_ordinary_jumps() {
    // Full-Step entrance replay uses physical input edges. Turn right one
    // action earlier than the old recording, which relied on two pixels of
    // upward head intrusion when jumping directly beneath a solid ceiling.
    traverse_legacy_recording(
        0,
        1,
        &[
            6, 7, 9, 3, 3, 1, 1, 1, 1, 0, 2, 9, 6, 1, 1, 1, 1, 1, 0, 9, 3, 2, 2, 1, 9, 1, 1, 2, 3,
            2, 0, 2, 1, 2, 1, 9, 7, 1, 2, 1, 0, 1, 1, 1, 3, 3, 1, 2, 9, 1,
        ],
        TraversalMode::LegacyFullStep,
    );
}

#[test]
fn legacy_recorded_ice_islands_are_traversed_without_an_artificial_bottom_floor() {
    // Recorded controller route through the source-ordered seed-zero layout.
    traverse_legacy_recording(
        0,
        9,
        &[
            6, 3, 1, 1, 1, 1, 0, 1, 0, 1, 0, 2, 2, 2, 4, 1, 3, 1, 9, 3, 3, 1, 0, 0, 3, 1, 1, 1, 3,
            3, 9, 6, 2, 2,
        ],
        TraversalMode::IsolatedController,
    );
}

// Separate canonical Rust layout/controller reachability; original runtime was not executed.
fn traverse_canonical_recording(
    seed: u32,
    level: u32,
    revision: crate::GenerationRevision,
    actions: &[u8],
) {
    let mut game = Game::shell(seed, RulesPreset::Classic);
    game.generation_revision = revision;
    // Keep the original separate generation RNG and untouched Game RNG seed.
    let mut generation_rng = Rng::new(seed);
    let mut generation_state = super::GenerationState::fresh(&generation_rng);
    generation_state.revision = revision;
    game.world = super::generate_with_campaign(
        &mut generation_rng,
        level,
        &BTreeSet::new(),
        super::GenerationContext::default(),
        &mut generation_state,
    );
    game.world.entities.retain(collision_scene_actor);
    traverse_recording(game, actions, TraversalMode::CanonicalFullStep);
}

// Exact historical port9a7ab011 worlds, captured by Root from the sealed
// pre-eager core5014582c with the original seed0/default context and actor
// filter. These are collision-scene/controller regressions, NOT current
// SourceClassicV2 generated-world traversal or Original-runtime captures.
fn traverse_historical_port_9a_collision_scene(level: u32, actions: &[u8]) {
    let raw = match level {
        1 => include_str!("fixtures/port_9a7ab011_seed0_level1.json"),
        9 => include_str!("fixtures/port_9a7ab011_seed0_level9.json"),
        _ => unreachable!("only the two exact historical recordings"),
    };
    let mut game = Game::shell(0, RulesPreset::Classic);
    game.world = serde_json::from_str(raw).expect("sealed historical port collision world");
    assert_eq!(game.world.level, level);
    assert_eq!(
        game.rng.state_bits(),
        0,
        "original untouched gameplay RNG seed"
    );
    assert!(
        game.world.entities.iter().all(collision_scene_actor),
        "captured actor filter must already be exact, never repaired at load"
    );
    traverse_recording(game, actions, TraversalMode::CanonicalFullStep);
}

#[test]
fn canonical_seed_zero_mines_is_traversed_from_the_generated_entrance() {
    // Preserve the original canonical-RNG recording under its historical selector contract.
    // Full Game.step, physical key edges, actor filter and assertions stay unchanged.
    traverse_canonical_recording(
        0,
        1,
        crate::GenerationRevision::HistoricalV1,
        &[
            4, 2, 1, 1, 3, 0, 2, 2, 2, 4, 2, 2, 1, 1, 1, 1, 1, 2, 2, 2, 2, 2, 4, 2, 2, 4, 0, 2, 4,
            2, 0, 4, 4, 2, 4, 2, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 3, 3, 1, 1, 1,
            3, 3, 0, 0, 1, 0, 1, 1, 0,
        ],
    );
}

#[test]
fn historical_port_9a_seed_zero_mines_collision_scene_retains_original_recording() {
    // The old recorded tape is unchanged; its exact earlier port geometry is
    // now explicit data, independently of current source generation.
    traverse_historical_port_9a_collision_scene(
        1,
        &[
            4, 2, 1, 1, 3, 0, 2, 2, 2, 4, 2, 2, 1, 1, 1, 1, 1, 2, 2, 2, 2, 2, 4, 2, 2, 4, 0, 2, 4,
            2, 0, 4, 4, 2, 4, 2, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 3, 3, 1, 1, 1,
            3, 3, 0, 0, 1, 0, 1, 1, 0, 3, 3, 2,
        ],
    );
}

#[test]
fn canonical_seed_zero_ice_is_traversed_without_an_artificial_bottom_floor() {
    // Independently discovered canonical route; generated islands and abyss remain intact.
    traverse_canonical_recording(
        0,
        9,
        crate::GenerationRevision::HistoricalV1,
        &[
            3, 1, 2, 2, 0, 2, 3, 0, 2, 2, 4, 2, 2, 0, 1, 1, 9, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 3, 1,
            2, 0,
        ],
    );
}

#[test]
fn historical_port_9a_seed_zero_ice_collision_scene_retains_original_recording() {
    // The original recording and every shared controller/assertion remain;
    // this test identifies the historical port collision scene honestly.
    traverse_historical_port_9a_collision_scene(
        9,
        &[
            4, 4, 4, 2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 1, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 4, 4, 4, 4, 0, 0, 2, 1, 0,
        ],
    );
}

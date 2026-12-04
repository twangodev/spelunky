use crate::{
    Game, GenerationRevision, HISTORICAL_SIMULATION_VERSION, InputFrame, RngAlgorithm, RulesPreset,
    SIMULATION_VERSION, generation, replay,
};
use std::panic::{AssertUnwindSafe, catch_unwind};

#[test]
fn jungle_contract_missing_revision_keeps_canonical_snapshot_historical() {
    let shell = Game::shell(42, RulesPreset::Classic);
    let mut old_snapshot = serde_json::to_value(&shell).unwrap();
    old_snapshot
        .as_object_mut()
        .unwrap()
        .remove("generation_revision");
    let mut restored: Game = serde_json::from_value(old_snapshot.clone()).unwrap();
    assert_eq!(restored.rng.algorithm(), RngAlgorithm::Gm8Lcg32V1);
    assert_eq!(
        restored.generation_revision,
        GenerationRevision::HistoricalV1
    );
    assert_eq!(restored.simulation_version(), HISTORICAL_SIMULATION_VERSION);
    assert_eq!(serde_json::to_value(&restored).unwrap(), old_snapshot);

    // A historical canonical snapshot must not begin reading the new
    // campaign projection merely because its RNG is canonical.
    restored.data.insert("marketChance".into(), -9_999_999.0);
    restored.generate_campaign_room(1);
    assert_eq!(restored.data["marketChance"], -9_999_999.0);
    assert_eq!(
        restored.generation_revision,
        GenerationRevision::HistoricalV1
    );
    assert!(
        serde_json::to_value(&restored)
            .unwrap()
            .get("generation_revision")
            .is_none()
    );
}

#[test]
fn jungle_contract_fresh_canonical_revision_survives_serialization() {
    let fresh = Game::new(42, RulesPreset::Classic);
    assert_eq!(
        fresh.generation_revision,
        GenerationRevision::SourceClassicV2
    );
    assert_eq!(fresh.simulation_version(), SIMULATION_VERSION);
    assert_eq!(fresh.data["marketChance"], 160.0);
    let json = serde_json::to_value(&fresh).unwrap();
    assert_eq!(json["generation_revision"], "SourceClassicV2");
    let restored: Game = serde_json::from_value(json.clone()).unwrap();
    assert_eq!(
        restored.generation_revision,
        GenerationRevision::SourceClassicV2
    );
    assert_eq!(serde_json::to_value(&restored).unwrap(), json);
}

#[test]
fn jungle_contract_historical_constructor_selects_revision_before_generation() {
    for algorithm in [RngAlgorithm::LegacySplitMix64V1, RngAlgorithm::Gm8Lcg32V1] {
        let historical =
            Game::new_historical_with_algorithm(42, RulesPreset::Classic, algorithm).unwrap();
        assert_eq!(
            historical.generation_revision,
            GenerationRevision::HistoricalV1
        );
        assert_eq!(historical.rng.algorithm(), algorithm);
        assert_eq!(
            historical.simulation_version(),
            HISTORICAL_SIMULATION_VERSION
        );
        assert!(!historical.data.contains_key("marketChance"));
        assert!(
            serde_json::to_value(&historical)
                .unwrap()
                .get("generation_revision")
                .is_none()
        );
    }
    for seed in [0, u64::MAX] {
        let legacy = Game::legacy(seed, RulesPreset::Classic);
        let explicit = Game::new_historical_with_algorithm(
            seed,
            RulesPreset::Classic,
            RngAlgorithm::LegacySplitMix64V1,
        )
        .unwrap();
        assert_eq!(
            serde_json::to_value(legacy).unwrap(),
            serde_json::to_value(explicit).unwrap()
        );
    }
    assert!(
        Game::new_historical_with_algorithm(
            u64::from(u32::MAX) + 1,
            RulesPreset::Classic,
            RngAlgorithm::Gm8Lcg32V1,
        )
        .is_err()
    );
}

#[test]
fn jungle_contract_versioned_replays_route_all_three_supported_pairs() {
    let frames = [
        InputFrame::default(),
        InputFrame {
            right: true,
            ..InputFrame::default()
        },
        InputFrame {
            jump: true,
            jump_pressed: true,
            ..InputFrame::default()
        },
    ];
    for (algorithm, version) in [
        (
            RngAlgorithm::LegacySplitMix64V1,
            HISTORICAL_SIMULATION_VERSION,
        ),
        (RngAlgorithm::Gm8Lcg32V1, HISTORICAL_SIMULATION_VERSION),
        (RngAlgorithm::Gm8Lcg32V1, SIMULATION_VERSION),
    ] {
        let mut manual = if version == HISTORICAL_SIMULATION_VERSION {
            Game::new_historical_with_algorithm(42, RulesPreset::Classic, algorithm).unwrap()
        } else {
            Game::new_with_algorithm(42, RulesPreset::Classic, algorithm).unwrap()
        };
        for frame in &frames {
            manual.step(frame);
        }
        let result = replay::from_frames_with_simulation_version(
            42,
            RulesPreset::Classic,
            &frames,
            algorithm,
            version,
        )
        .unwrap();
        assert_eq!(result.simulation_version, version);
        assert_eq!(result.algorithm, algorithm);
        assert_eq!(result.hash, format!("{:016x}", manual.state_hash()));
        assert_eq!(result.ticks, manual.tick);
    }
    let historical = replay::from_frames_with_simulation_version(
        42,
        RulesPreset::Classic,
        &frames,
        RngAlgorithm::Gm8Lcg32V1,
        HISTORICAL_SIMULATION_VERSION,
    )
    .unwrap();
    let fresh = replay::from_frames(42, RulesPreset::Classic, &frames).unwrap();
    assert_eq!(fresh.simulation_version, SIMULATION_VERSION);
    assert_ne!(
        historical.hash, fresh.hash,
        "the serialized contracts are distinct"
    );
    let existing_legacy_api = replay::from_frames_with_algorithm(
        u64::MAX,
        RulesPreset::Classic,
        &[],
        RngAlgorithm::LegacySplitMix64V1,
    )
    .unwrap();
    assert_eq!(
        existing_legacy_api.simulation_version,
        HISTORICAL_SIMULATION_VERSION
    );
}

#[test]
fn jungle_contract_unsupported_replay_pair_rejected_before_constructor_validation() {
    for version in [0, SIMULATION_VERSION, u32::MAX] {
        assert!(
            replay::validate_simulation_version(RngAlgorithm::LegacySplitMix64V1, version).is_err()
        );
        assert!(
            replay::from_frames_with_simulation_version(
                42,
                RulesPreset::Classic,
                &[],
                RngAlgorithm::LegacySplitMix64V1,
                version,
            )
            .unwrap_err()
            .contains("Unsupported replay simulation version")
        );
    }
    // This seed would fail canonical construction. Contract validation
    // must win first, rather than constructing any procedural game.
    let error = replay::from_frames_with_simulation_version(
        u64::MAX,
        RulesPreset::Classic,
        &[],
        RngAlgorithm::Gm8Lcg32V1,
        u32::MAX,
    )
    .unwrap_err();
    assert!(error.contains("Unsupported replay simulation version"));
}

#[test]
fn jungle_contract_market_state_carries_between_rooms_and_resets_for_new_run() {
    let mut game = Game::shell(42, RulesPreset::Classic);
    game.data.insert("marketChance".into(), -37.0);
    game.flags.insert("madeMarketEntrance".into());
    game.generate_campaign_room(1);
    assert_eq!(game.data["marketChance"], -37.0);
    assert!(game.flags.contains("made_market_entrance"));
    game.data.insert("next_level".into(), 2.0);
    game.next_level();
    assert_eq!(game.world.level, 2);
    assert_eq!(game.data["marketChance"], -37.0);
    assert!(game.flags.contains("made_market_entrance"));

    let before_clear_rng = game.rng.state_bits();
    game.clear_run_globals();
    assert_eq!(game.data["marketChance"], 160.0);
    assert!(!game.flags.contains("made_market_entrance"));
    assert_eq!(game.rng.state_bits(), before_clear_rng);

    game.data.insert("marketChance".into(), -37.0);
    game.flags.insert("made_market_entrance".into());
    game.start_from_hub(false, 1);
    assert_eq!(game.data["marketChance"], 160.0);
    assert!(!game.flags.contains("made_market_entrance"));
    assert_eq!(
        game.generation_revision,
        GenerationRevision::SourceClassicV2
    );
}

#[test]
fn jungle_contract_invalid_market_projection_rejected_before_procedural_rng() {
    for invalid in [
        f64::NAN,
        f64::INFINITY,
        1.5,
        f64::from(generation::MIN_SUPPORTED_MARKET_CHANCE) - 1.0,
        f64::from(1 << 21) + 1.0,
    ] {
        let mut game = Game::shell(42, RulesPreset::Classic);
        game.data.insert("marketChance".into(), invalid);
        let before_rng = game.rng.state_bits();
        let before_world = serde_json::to_value(&game.world).unwrap();
        assert!(catch_unwind(AssertUnwindSafe(|| game.generate_campaign_room(5))).is_err());
        assert_eq!(game.rng.state_bits(), before_rng);
        assert_eq!(serde_json::to_value(&game.world).unwrap(), before_world);
    }
}

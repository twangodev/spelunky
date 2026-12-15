//! Authored Classic room placement from the distributed 1.1 XML.
//!
//! rTutorial.xml is 672x304; rOlmec.xml is 672x880. The Olmec room
//! combines generated upper/underground rooms with this authored arena, floor,
//! worshippers, and lava basin. No room-generation randomness is consumed here.
//! Copyright (c) 2008, 2009 Derek Yu and Mossmouth, LLC.
//! Source-derived layout is covered by the Spelunky User License; see LICENSE.

use super::BuriedTreasure;
use crate::model::{Area, Rng, Vec2, World};
use std::collections::BTreeSet;

include!(concat!(env!("OUT_DIR"), "/special_rooms.rs"));

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct BossTempleCreate {
    pub roll: u8,
    pub treasure: Option<BuriedTreasure>,
}

/// The source Create results captured before any route or room draws. Temple
/// outcomes are attached at their source phase, before oGame.Create starts the
/// generated level.
pub(super) struct BossCreateTape {
    city_of_gold: bool,
    has_spectacles: bool,
    temple_creates: [BossTempleCreate; 80],
    olmec_facing: i8,
    lava_spurt_times: [u16; 240],
}

fn create_boss_temple(rng: &mut Rng, city: bool) -> BossTempleCreate {
    let roll = (rng.range(100) + 1) as u8;
    let treasure = if !city && roll >= 30 {
        BuriedTreasure::roll(rng, "oTemple")
    } else {
        None
    };
    BossTempleCreate { roll, treasure }
}

pub(super) fn create_source_boss_tape(
    rng: &mut Rng,
    city_of_gold: bool,
    has_spectacles: bool,
) -> BossCreateTape {
    // oTemple.Create always consumes rand(1,100). Its treasure predicates
    // short-circuit in source order when the tile is in the level interior.
    let temple_creates = std::array::from_fn(|_| create_boss_temple(rng, city_of_gold));
    let olmec_facing = if rng.range(2) == 0 { -1 } else { 1 };
    let lava_spurt_times = std::array::from_fn(|_| (100 + rng.range(201)) as u16);
    BossCreateTape {
        city_of_gold,
        has_spectacles,
        temple_creates,
        olmec_facing,
        lava_spurt_times,
    }
}

/// A Temple created later by oFinalBoss runs its Create event immediately,
/// using the live room RNG rather than the room-entry tape.
pub(super) fn create_source_runtime_boss_temple(
    world: &mut World,
    rng: &mut Rng,
    x: usize,
    y: usize,
    city_of_gold: bool,
    has_spectacles: bool,
) {
    let create = create_boss_temple(rng, city_of_gold);
    super::terrain::create_authored_boss_temple(
        world,
        rng,
        x,
        y,
        create,
        city_of_gold,
        has_spectacles,
    );
}

/// Birth rOlmec's authored Temple instances at the source room-entry boundary.
/// rOlmec.xml lists these before oGame, so their parent serials precede
/// scrInitLevel's boundaries and generated rooms.
pub(super) fn create_source_boss_temples(world: &mut World, rng: &mut Rng, tape: &BossCreateTape) {
    assert_eq!(world.area, Area::Boss);
    for (&position, create) in BOSS_TEMPLE_CREATE_ORDER.iter().zip(tape.temple_creates) {
        let position = usize::from(position);
        let x = 1 + position % 40;
        let y = 35 + position / 40;
        super::terrain::create_authored_boss_temple(
            world,
            rng,
            x,
            y,
            create,
            tape.city_of_gold,
            tape.has_spectacles,
        );
    }
}

/// Replace the normal layout only for the authored tutorial cave.
pub(super) fn generate_special(
    world: &mut World,
    _rng: &mut Rng,
    flags: &BTreeSet<String>,
) -> bool {
    if !flags.contains("tutorial") {
        return false;
    }
    *world = tutorial();
    true
}

fn tutorial() -> World {
    let mut world = World::new(42, 19, Area::Mines, 0);
    world.name = "Tutorial Cave".into();
    world.entrance = Vec2::new(24.0, 72.0);
    world.exit = Vec2::new(56.0, 248.0);
    for &(index, object) in TUTORIAL_TILES {
        world.set_tile(index % world.width, index / world.width, object);
    }
    for &(object, x, y) in TUTORIAL_ENTITIES {
        let id = world.spawn(object, Vec2::new(x, y));
        let entity = world.entity_mut(id).expect("new tutorial entity");
        entity.sprite = crate::catalog::sprite(object).unwrap().into();
        if object == "oMsgSign" {
            let (index, message, message2) = tutorial_sign(x as i32, y as i32);
            entity.data.insert("tutorial_sign".into(), index as f64);
            entity.text.insert("message".into(), message.into());
            entity.text.insert("message2".into(), message2.into());
        }
        if object == "oCrate" {
            // The tutorial explicitly teaches bombs at its single crate.
            entity.text.insert("contents".into(), "oBombBag".into());
        }
    }
    world
}

/// Complete each authored tutorial brick's Create event at its source
/// instance-order slot, sharing the normal room-terrain constructor so
/// embedded loot receives its own synchronous Create and producer overrides.
pub(super) fn create_tutorial_source_terrain(
    world: &mut World,
    rng: &mut Rng,
    context: super::GenerationContext,
) {
    debug_assert_eq!(world.name, "Tutorial Cave");
    debug_assert_eq!((world.width, world.height), (42, 19));
    // The encoded room grid is convenient storage, but GameMaker instantiates
    // these bricks in XML order. Reassign only their existing serial slots so
    // family iteration (notably SetupWalls) sees that order without colliding
    // with other room instances' serials.
    let mut brick_serials: Vec<_> = TUTORIAL_BRICK_CREATE_ORDER
        .iter()
        .map(|&position| world.tiles[usize::from(position)].creation_serial)
        .collect();
    brick_serials.sort_unstable();
    for (&position, serial) in TUTORIAL_BRICK_CREATE_ORDER.iter().zip(brick_serials) {
        world.tiles[usize::from(position)].creation_serial = serial;
    }
    for &position in &TUTORIAL_BRICK_CREATE_ORDER {
        let position = usize::from(position);
        let x = position % world.width;
        let y = position / world.width;
        debug_assert_eq!(world.tiles[position].object, "oBrick");
        super::terrain::create_source_room_terrain(world, rng, x, y, context);
    }
}

// The portable core seeds dynamic tutorial labels with semantic action names.
// Native and web hosts replace those names from active bindings after creating
// the tutorial, matching the source sign Create event without platform input in
// core generation.
fn tutorial_sign(x: i32, y: i32) -> (u32, &'static str, &'static str) {
    match (x, y) {
        (32, 64) => (
            0,
            "WELCOME TO THE TUTORIAL CAVE!",
            "THIS MIGHT BE YOUR FIRST TIME PLAYING.",
        ),
        (80, 96) => (1, "PRESS JUMP TO JUMP.", ""),
        (176, 96) => (2, "YOU CAN HANG ON LEDGES, TOO!", ""),
        (240, 64) => (3, "PRESS ATTACK TO USE YOUR WHIP.", ""),
        (384, 96) => (4, "COLLECT THE TREASURE!", ""),
        (512, 32) => (5, "HOLD UP AND PRESS ATTACK TO OPEN CHESTS.", ""),
        (544, 112) => (6, "HOLD DOWN TO DUCK AND CRAWL.", ""),
        (576, 128) => (
            7,
            "CRAWL OVER THE EDGE TO DO A FLIP HANG.",
            "FALLING TOO FAR CAN REALLY HURT!",
        ),
        (640, 96) => (8, "HOLD UP TO CLIMB THE LADDER.", ""),
        (608, 256) => (9, "DUCK AND PRESS ATTACK TO PICK UP ITEMS.", ""),
        (576, 256) => (
            10,
            "PRESS ATTACK TO THROW OR USE ITEMS.",
            "HOLD UP TO THROW HIGH AND DOWN TO DROP.",
        ),
        (496, 256) => (11, "SELECT YOUR ROPE AND PRESS ATTACK TO USE IT.", ""),
        (432, 176) => (
            12,
            "CROUCH AND PRESS ATTACK",
            "TO THROW A ROPE DOWN A LEDGE.",
        ),
        (384, 208) => (13, "TO RUN, HOLD DOWN ATTACK OR RUN.", ""),
        (256, 208) => (14, "OPEN THIS CRATE FOR A BAG OF BOMBS.", ""),
        (224, 208) => (15, "SELECT BOMBS AND PRESS ATTACK TO USE THEM.", ""),
        (96, 256) => (
            16,
            "THERE'S LOTS MORE AHEAD!",
            "USE YOUR WITS AND BEWARE OF TRAPS!",
        ),
        _ => (u32::MAX, "", ""),
    }
}

/// Overlay source-authored placements after the procedural room templates.
pub(super) fn apply(
    world: &mut World,
    rng: &mut Rng,
    flags: &BTreeSet<String>,
    revision: crate::GenerationRevision,
    boss_create_tape: Option<&BossCreateTape>,
) {
    if world.area == Area::Boss {
        boss_arena(world, rng, revision, boss_create_tape);
    }
    if flags.contains("city_of_gold") {
        // Tile identities remain oTemple; rendering chooses the golden temple
        // tileset from this level identity. Replacing them with oGold would
        // incorrectly change collision and destruction behavior.
        world.name = "City of Gold".into();
    }
    if flags.contains("cemetery") {
        for entity in &mut world.entities {
            entity.sprite = match entity.sprite.as_str() {
                "sTreeTop" => "sTreeTopDead".into(),
                "sLeaves" => "sLeavesDead".into(),
                "sLeavesRight" => "sLeavesDeadR".into(),
                "sTreeBranchLeft" => "sTreeBranchDeadL".into(),
                "sTreeBranchRight" => "sTreeBranchDeadR".into(),
                _ => continue,
            };
        }
    }
}

fn boss_arena(
    world: &mut World,
    rng: &mut Rng,
    revision: crate::GenerationRevision,
    boss_create_tape: Option<&BossCreateTape>,
) {
    world.name = "Olmec's Lair".into();
    world.entrance = Vec2::new(24.0, 552.0);
    world.exit = Vec2::new(648.0, 552.0);
    // The four underground rooms start at y=592, leaving a 176px arena
    // between the last upper rooms and the authored two-tile-thick floor.
    for y in 25..35 {
        for x in 1..41 {
            world.set_tile(x, y, "");
        }
    }
    world.entities.retain(|entity| {
        !matches!(
            entity.object.as_str(),
            "oEntrance"
                | "oExit"
                | "oOlmec"
                | "oFinalBoss"
                | "oCavemanWorship"
                | "oHawkmanWorship"
                | "oLava"
                | "oLavaSolid"
        )
    });
    if boss_create_tape.is_none() {
        for y in [35, 36] {
            for x in 1..41 {
                world.set_tile(x, y, "oTemple");
            }
        }
    }
    for y in 48..54 {
        for x in 1..41 {
            world.set_tile(x, y, "");
        }
    }
    // SourceClassic follows rOlmec.xml's authored instance order so its timer
    // tape remains attached to the right positions. SetupWalls later mutates
    // surface sprite masks, so its exact-origin probes also need this order.
    if let Some(tape) = boss_create_tape {
        assert_eq!(revision, crate::GenerationRevision::SourceClassicV2);
        for (birth, &position) in BOSS_LAVA_CREATE_ORDER.iter().enumerate() {
            let position = usize::from(position);
            let x = 1 + position % 40;
            let y = 48 + position / 40;
            let id = world.spawn("oLava", Vec2::new(x as f64 * 16.0, y as f64 * 16.0));
            // The room resource's Lava Create precedes oGame and generation.
            // Its timer was consumed in the source prefix tape; attach that
            // result and finish the remaining Create state at this birth.
            super::terrain::initialize_source_lava_create(
                world.entity_mut(id).expect("new authored lava"),
                f64::from(tape.lava_spurt_times[birth]),
            );
        }
    } else {
        // HistoricalV1 retains its original producer order. This also keeps
        // direct legacy special-room fixtures independent of the source tape.
        for x in 1..41 {
            for y in (48..54).rev() {
                world.spawn("oLava", Vec2::new(x as f64 * 16.0, y as f64 * 16.0));
            }
        }
    }
    for x in 1..41 {
        world.set_tile(x, 54, "oLavaSolid");
    }
    for (object, x, y, sprite) in [
        ("oEntrance", 16.0, 544.0, "sEntrance"),
        ("oEntrance", 640.0, 544.0, "sEntrance"),
        ("oOlmec", 304.0, 496.0, "sOlmecStart1"),
        ("oCavemanWorship", 264.0, 544.0, "sCavemanWorshipR"),
        ("oCavemanWorship", 248.0, 544.0, "sCavemanWorshipR"),
        ("oCavemanWorship", 232.0, 544.0, "sCavemanWorshipR"),
        ("oHawkmanWorship", 280.0, 544.0, "sHawkLeft"),
    ] {
        let id = if object == "oOlmec" && revision == crate::GenerationRevision::SourceClassicV2 {
            if let Some(tape) = boss_create_tape {
                // Reuse the authored Create draw made before route generation.
                let id = world.spawn(object, Vec2::new(x, y));
                {
                    let entity = world.entity_mut(id).expect("new authored Olmec");
                    entity.facing = tape.olmec_facing;
                    entity.data.insert("olmec_facing_created".into(), 1.0);
                }
                // Run the source Create projection after recording the taped
                // random facing, so its shared local handler cannot draw a
                // second facing value.
                crate::creation::initialize_entity_local(world, rng, id);
                crate::world_events::initialize_source_generated_create(
                    world.entity_mut(id).expect("initialized authored Olmec"),
                );
                id
            } else {
                // Preserve standalone arena fixtures that do not run the
                // level-generation preamble.
                crate::creation::spawn_generated_entity(world, rng, object, Vec2::new(x, y))
            }
        } else {
            world.spawn(object, Vec2::new(x, y))
        };
        let entity = world.entity_mut(id).expect("new authored boss entity");
        entity.sprite = sprite.into();
        if object == "oEntrance" && x == 640.0 {
            entity.data.insert("boss_exit".into(), 1.0);
        }
    }
    // rOlmec instance128448: its Step opens the end portal after Olmec dies.
    // It remains an actual resource580 controller, after Olmec559.
    world.spawn("oFinalBoss", Vec2::new(48., 0.));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tutorial_preserves_authored_terrain_and_interactive_placements() {
        let world = tutorial();
        assert_eq!((world.width, world.height), (42, 19));
        assert_eq!(world.entrance, Vec2::new(24.0, 72.0));
        assert_eq!(world.exit, Vec2::new(56.0, 248.0));
        assert_eq!(
            world
                .tiles
                .iter()
                .filter(|tile| tile.object == "oBrick")
                .count(),
            246
        );
        assert_eq!(
            world
                .tiles
                .iter()
                .filter(|tile| tile.object == "oHardBlock")
                .count(),
            117
        );
        assert_eq!(
            world
                .entities
                .iter()
                .filter(|entity| entity.object == "oMsgSign")
                .count(),
            17
        );
        assert!(
            world
                .entities
                .iter()
                .filter(|entity| entity.object == "oMsgSign")
                .all(|entity| !entity.text["message"].is_empty())
        );
        assert_eq!(
            world
                .entities
                .iter()
                .filter(|entity| entity.object == "oGoldBar")
                .count(),
            6
        );
        assert!(
            world
                .entities
                .iter()
                .any(|entity| entity.object == "oSnake" && entity.pos == Vec2::new(352.0, 64.0))
        );
    }

    fn source_tutorial_brick_create_rng(rng: &mut Rng) {
        for &position in &TUTORIAL_BRICK_CREATE_ORDER {
            // oBrick/Create.xml:29-41. This seed deliberately reaches no
            // underground-item branch, whose child Create has its own RNG.
            rng.range(10);
            let n = 1 + rng.range(100);
            let x = usize::from(position) % 42;
            let y = usize::from(position) / 42;
            if n < 30 || x == 0 || y == 0 || x + 1 >= 42 || y + 1 >= 19 {
                continue;
            }
            if rng.range(100) == 0 || rng.range(120) == 0 || rng.range(140) == 0 {
                continue;
            }
            assert_ne!(rng.range(1200), 0, "seed 13 selects an underground item");
        }
    }

    fn source_tutorial_initialization_rng(seed: u32, graphics_high: bool) -> Rng {
        let mut rng = Rng::new(seed);
        let mut world = tutorial();
        world.source_create_projection = true;
        for entity in &mut world.entities {
            crate::world_events::initialize_source_generated_create(entity);
        }
        super::create_tutorial_source_terrain(
            &mut world,
            &mut rng,
            super::super::GenerationContext::default(),
        );
        super::super::source_tutorial_boundaries(&mut world, &mut rng);

        let mut flags = BTreeSet::from(["tutorial".to_owned()]);
        if !graphics_high {
            flags.insert("low_graphics".into());
        }
        let state = super::super::GenerationState::fresh(&rng);
        let _ = super::super::room_path_with_probabilities(
            &mut rng,
            crate::Area::Mines,
            0,
            &mut flags,
            true,
            state.probabilities,
        );
        let _ = rng.source_rand(1, 0).unwrap();
        let _ = super::super::select_cemetery_with_probability(
            &mut rng,
            crate::Area::Mines,
            false,
            true,
            state.probabilities.cemetery,
        );
        let _ = super::super::select_dark_level_with_probability(
            &mut rng,
            0,
            crate::Area::Mines,
            &flags,
            state.probabilities.dark_level,
        );
        super::super::population::initialize_source_schedules(&mut rng, 0, &flags);
        super::super::terrain::setup_generated_with_revision(
            &mut world,
            &mut rng,
            graphics_high,
            state.revision,
            false,
        );
        if graphics_high {
            super::super::background_extras(&mut world, &mut rng, true);
        }
        super::super::init_cleanup::cleanup(&mut world, state.revision);
        super::super::terrain::finalize_generated(&mut world, state.revision);
        rng
    }

    fn assert_seed_13_tutorial_brick(world: &World) {
        assert_eq!(world.tiles[7 * world.width + 15].object, "oBrick");
        let brick = world.tile_sprite_metadata(15, 7).unwrap();
        assert_eq!(brick.value("n"), 54.0);
        assert_eq!(brick.value("source_room_terrain_created"), 1.0);
        assert_eq!(brick.value("terrain_setup_initialized"), 1.0);

        let loot = world
            .entities
            .iter()
            .find(|entity| {
                entity.alive
                    && entity.object == "oEmeraldBig"
                    && entity.pos == Vec2::new(248.0, 120.0)
            })
            .expect("source Create embeds an Emerald in the selected tutorial brick");
        assert_eq!(loot.value("cost"), 0.0);
        assert_eq!(loot.value("forSale"), 0.0);
    }

    #[test]
    fn tutorial_routes_project_authored_brick_create_and_continue_the_game_rng() {
        // The first authored oBrick in rTutorial.xml is at (80,144), unlike
        // the first row-major brick in TUTORIAL_TILES.
        assert_eq!(TUTORIAL_BRICK_CREATE_ORDER[0], 9 * 42 + 5);

        let mut brick_only = Rng::new(13);
        source_tutorial_brick_create_rng(&mut brick_only);
        assert_eq!(brick_only.state_bits(), 1_726_824_778);
        let expected = source_tutorial_initialization_rng(13, true);
        assert_eq!(expected.state_bits(), 3_584_169_550);
        let expected_continuation = expected.clone().next_u64();

        let direct = crate::Game::try_tutorial(13, crate::RulesPreset::Classic).unwrap();
        assert_eq!(
            direct.generation_revision,
            crate::GenerationRevision::SourceClassicV2
        );
        assert!(direct.world.source_create_projection);
        assert_seed_13_tutorial_brick(&direct.world);
        assert_eq!(direct.rng.state_bits(), expected.state_bits());
        assert_eq!(direct.rng.clone().next_u64(), expected_continuation);

        let mut from_hub = crate::Game::shell(13, crate::RulesPreset::Classic);
        from_hub.start_from_hub(true, 1);
        assert_seed_13_tutorial_brick(&from_hub.world);
        assert_eq!(from_hub.rng.state_bits(), expected.state_bits());
        assert_eq!(from_hub.rng.clone().next_u64(), expected.clone().next_u64());
    }

    #[test]
    fn tutorial_runs_invincible_boundaries_setup_walls_and_graphics_setting() {
        let high = crate::Game::tutorial(13, crate::RulesPreset::Classic);
        let boundaries: Vec<_> = high
            .world
            .entities
            .iter()
            .filter(|entity| {
                entity.object == "oBrick" && entity.value("source_boundary_birth") != 0.0
            })
            .collect();
        assert_eq!(boundaries.len(), 150);
        assert_eq!(
            boundaries
                .iter()
                .filter(|entity| {
                    entity.pos.x >= 0.0
                        && entity.pos.x < 672.0
                        && entity.pos.y >= 0.0
                        && entity.pos.y < 304.0
                })
                .count(),
            78
        );
        for y in [6, 7] {
            assert_eq!(high.world.tile(0, y).unwrap().object, "oBrick");
            assert!(boundaries.iter().any(|entity| {
                entity.pos == Vec2::new(0.0, f64::from(y * 16)) && entity.value("invincible") != 0.0
            }));
        }
        for (index, tile) in high.world.tiles.iter().enumerate() {
            if tile.object == "oBrick" {
                let metadata = high
                    .world
                    .tile_sprite_metadata(
                        (index % high.world.width) as i32,
                        (index / high.world.width) as i32,
                    )
                    .expect("SetupWalls initializes every authored tutorial brick");
                assert_eq!(metadata.value("terrain_setup_initialized"), 1.0);
            }
        }
        assert_eq!(
            high.world
                .entities
                .iter()
                .filter(|entity| {
                    entity.object == "oGenerationDecoration"
                        && entity.sprite.starts_with("bgExtras")
                })
                .count(),
            20
        );

        let low = crate::Game::tutorial_with_music_and_graphics(
            13,
            crate::RulesPreset::Classic,
            crate::SourceMusicState::default(),
            false,
        );
        assert!(low.flags.contains("low_graphics"));
        assert!(!low.world.entities.iter().any(|entity| {
            entity.object == "oGenerationDecoration" && entity.sprite.starts_with("bgExtras")
        }));
        assert_ne!(high.rng.state_bits(), low.rng.state_bits());
    }

    #[test]
    fn boss_uses_deep_authored_arena_and_a_sealed_victory_door() {
        let mut world = World::new(42, 55, Area::Boss, 16);
        boss_arena(
            &mut world,
            &mut Rng::new(0),
            crate::GenerationRevision::SourceClassicV2,
            None,
        );
        assert_eq!(world.entrance, Vec2::new(24.0, 552.0));
        assert_eq!(
            world
                .entities
                .iter()
                .filter(|entity| entity.object == "oLava")
                .count(),
            240
        );
        assert_eq!(
            world
                .tiles
                .iter()
                .filter(|tile| tile.object == "oTemple")
                .count(),
            80
        );
        assert_eq!(
            world
                .tiles
                .iter()
                .filter(|tile| tile.object == "oLavaSolid")
                .count(),
            40
        );
        assert!(
            world
                .entities
                .iter()
                .any(|entity| entity.object == "oOlmec" && entity.pos == Vec2::new(304.0, 496.0))
        );
        assert!(!world.entities.iter().any(|entity| entity.object == "oExit"));
        assert_eq!(
            world
                .entities
                .iter()
                .filter(|e| e.object == "oFinalBoss" && e.pos == Vec2::new(48., 0.))
                .count(),
            1
        );
        assert!(
            world
                .entities
                .iter()
                .any(|entity| entity.value("boss_exit") == 1.0)
        );
    }

    #[test]
    fn authored_temple_underground_item_reuses_its_recorded_choice_without_later_draws() {
        let mut rng = Rng::new(32);
        let tape = create_source_boss_tape(&mut rng, false, false);
        assert_eq!(
            tape.temple_creates[78].treasure,
            Some(BuriedTreasure::Underground(6))
        );
        let mut world = World::new(42, 55, Area::Boss, 16);
        super::create_source_boss_temples(&mut world, &mut rng, &tape);
        let state_after_source_creates = rng.state_bits();
        boss_arena(
            &mut world,
            &mut rng,
            crate::GenerationRevision::SourceClassicV2,
            Some(&tape),
        );
        assert_eq!(rng.state_bits(), state_after_source_creates);
        let olmec = world
            .entities
            .iter()
            .find(|entity| entity.object == "oOlmec")
            .expect("authored Olmec is created");
        assert_eq!(olmec.facing, tape.olmec_facing);
        assert_eq!(olmec.state, -1);
        assert_eq!(olmec.image_speed(), 0.4);
        assert_eq!(olmec.value("collision_left"), 2.0);
        assert_eq!(olmec.value("collision_top"), 0.0);
        assert_eq!(olmec.value("collision_right"), 62.0);
        assert_eq!(olmec.value("collision_bottom"), 64.0);
        assert_eq!(olmec.value("xAcc"), 0.0);
        assert_eq!(olmec.value("yAcc"), 0.0);
        assert_eq!(olmec.value("yDelta"), -0.4);
        assert_eq!(olmec.value("view_yview[0]"), 400.0);
        assert_eq!(
            olmec.text.get("view_object[0]").map(String::as_str),
            Some("oOlmec")
        );
        let entities_before_terrain = world.entities.len();
        super::super::terrain::create_generated_with_context(
            &mut world,
            &mut rng,
            super::super::GenerationContext::default(),
        );
        assert_eq!(
            rng.state_bits(),
            state_after_source_creates,
            "the later terrain pass must not rerun authored Temple or Lava Create draws"
        );
        assert_eq!(
            world.entities.len(),
            entities_before_terrain,
            "the later terrain pass must not duplicate authored Temple treasure"
        );
        let spectacles = world
            .entities
            .iter()
            .find(|entity| entity.object == "oSpectacles")
            .expect("recorded Underground-set Temple item is born");
        assert_eq!(spectacles.pos, Vec2::new(72.0, 584.0));
        assert_eq!(spectacles.value("cost"), 0.0);
        assert_eq!(spectacles.value("forSale"), 0.0);
    }

    #[test]
    fn authored_olmec_completes_one_facing_draw_before_following_births() {
        for seed in 0..16 {
            for revision in [
                crate::GenerationRevision::SourceClassicV2,
                crate::GenerationRevision::HistoricalV1,
            ] {
                let mut world = World::new(42, 55, Area::Boss, 16);
                let mut actual = Rng::new(seed);
                let mut expected = actual.clone();
                let facing = if revision == crate::GenerationRevision::SourceClassicV2 {
                    if expected.range(2) == 0 { -1 } else { 1 }
                } else {
                    1
                };
                boss_arena(&mut world, &mut actual, revision, None);
                let boss = world
                    .entities
                    .iter()
                    .find(|e| e.object == "oOlmec")
                    .unwrap();
                assert_eq!(boss.pos, Vec2::new(304., 496.));
                assert_eq!(boss.sprite, "sOlmecStart1");
                assert_eq!(boss.facing, facing);
                assert_eq!(
                    boss.value("olmec_facing_created"),
                    if revision == crate::GenerationRevision::SourceClassicV2 {
                        1.
                    } else {
                        0.
                    }
                );
                let worship = world
                    .entities
                    .iter()
                    .find(|e| e.object == "oCavemanWorship")
                    .unwrap();
                assert!(boss.creation_serial < worship.creation_serial);
                assert_eq!(actual.state_bits(), expected.state_bits());
                assert_eq!(actual.next_u64(), expected.next_u64());
            }
        }
    }
}

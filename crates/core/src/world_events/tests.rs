use super::particles::flame;
use super::*;
use crate::{Area, RulesPreset, World};
fn room() -> Game {
    let mut g = Game::shell(1, RulesPreset::Classic);
    g.world = World::new(20, 15, Area::Mines, 1);
    g.player.pos = Vec2::new(40.0, 40.0);
    g
}
fn advance(g: &mut Game) {
    g.tick += 1;
    g.level_tick += 1;
    for e in &mut g.world.entities {
        e.age += 1;
    }
    g.events.clear();
    begin_step(g);
    prepare_tick(g);
    let ids: Vec<_> = g
        .world
        .entities
        .iter()
        .filter(|e| e.alive)
        .map(|e| e.id)
        .collect();
    for number in 0..12 {
        for &id in &ids {
            let fire = if let Some(e) = g.world.entity_mut(id) {
                if e.alarms[number] > 0 {
                    e.alarms[number] -= 1;
                    e.alarms[number] == 0
                } else {
                    false
                }
            } else {
                false
            };
            if fire {
                alarm(g, id, number as u8);
            }
        }
    }
    tick(g, &InputFrame::default());
    let ids: Vec<_> = g
        .world
        .entities
        .iter()
        .filter(|e| e.alive)
        .map(|e| e.id)
        .collect();
    for id in ids {
        let Some(e) = g.world.entity(id).cloned() else {
            continue;
        };
        if e.sprite_bounds().intersects(g.player.sprite_bounds()) {
            collision(g, id, crate::dispatcher::Instance::Player);
        }
        let others: Vec<_> = g
            .world
            .entities
            .iter()
            .filter(|o| o.alive && o.id != id && e.event_intersects(o))
            .map(|o| o.id)
            .collect();
        for other in others {
            collision(g, id, crate::dispatcher::Instance::Entity(other));
        }
        let tiles: Vec<_> = g
            .world
            .tiles
            .iter()
            .enumerate()
            .filter(|(i, t)| {
                !t.object.is_empty()
                    && e.sprite_bounds().intersects(
                        g.world
                            .tile_bounds((*i % g.world.width) as i32, (*i / g.world.width) as i32),
                    )
            })
            .map(|(i, _)| i)
            .collect();
        for tile in tiles {
            collision(g, id, crate::dispatcher::Instance::Terrain(tile));
        }
    }
    let ids: Vec<_> = g
        .world
        .entities
        .iter()
        .filter(|e| e.alive)
        .map(|e| e.id)
        .collect();
    for id in ids {
        let e = g.world.entity_mut(id).unwrap();
        let speed = e.image_speed();
        let frames = catalog::sprite_frame_count(&e.sprite);
        if crate::animation::advance(&mut e.animation, speed, frames) {
            animation_end(g, id);
        }
    }
}
#[test]
fn sign_preserves_both_metadata_lines_bounds_and_repeated_source_assignments() {
    let mut g = room();
    let id = g.world.spawn("oMsgSign", Vec2::new(32.0, 32.0));
    let sign = g.world.entity_mut(id).unwrap();
    sign.text.insert("message".into(), "FIRST".into());
    sign.text.insert("message2".into(), "SECOND".into());
    advance(&mut g);
    assert_eq!(
        g.events,
        vec![GameEvent::Dialogue(crate::SourceMessage {
            first: "FIRST".into(),
            second: "SECOND".into(),
            ticks: 200
        })]
    );
    for _ in 0..199 {
        advance(&mut g);
        assert_eq!(
            g.events,
            vec![GameEvent::Dialogue(crate::SourceMessage {
                first: "FIRST".into(),
                second: "SECOND".into(),
                ticks: 200,
            })]
        );
    }
    assert_eq!(g.data["message_timer"], 200.0);
    advance(&mut g);
    assert_eq!(g.events.len(), 1);
    g.player.pos.x = 80.0;
    for _ in 0..200 {
        advance(&mut g);
    }
    assert!(g.events.is_empty());
    assert_eq!(g.data["message_timer"], 0.0);
}
#[test]
fn source_lights_have_correct_ranges_origins_and_animation() {
    let mut g = room();
    for name in ["oLamp", "oLampRed", "oTikiTorch"] {
        g.world.spawn(name, Vec2::new(80.0, 80.0));
    }
    advance(&mut g);
    for e in &g.world.entities {
        assert_eq!(e.animation, 0.5);
        assert_eq!(e.value("light_offset_x"), 8.0);
        assert_eq!(e.value("light_offset_y"), 8.0);
        assert_eq!(
            e.value("light_radius"),
            match e.object.as_str() {
                "oTikiTorch" => 32.0,
                _ => 96.0,
            }
        );
    }
    assert_eq!(g.world.entities[1].value("red_light_range"), 96.0);
}
#[test]
fn actual_damsel_help_rises_and_expires_after_its_source_alarm() {
    let mut g = room();
    for x in 0..g.world.width {
        g.world.set_tile(x, 9, "oBlock");
    }
    g.world.spawn("oDamsel", Vec2::new(120.0, 136.0));
    let (id, initial_y) = (0..240)
        .find_map(|_| {
            g.step(&InputFrame::default());
            g.world
                .entities
                .iter()
                .find_map(|e| (e.alive && e.object == "oYellHelp").then_some((e.id, e.pos.y)))
        })
        .expect("the ordinary Damsel idle/yell sequence emits help");
    assert!((initial_y - 119.9).abs() < 1e-9);
    for _ in 0..39 {
        g.step(&InputFrame::default());
    }
    assert!((g.world.entity(id).unwrap().pos.y - (initial_y - 3.9)).abs() < 1e-9);
    g.step(&InputFrame::default());
    assert!(g.world.entity(id).is_none());
}
#[test]
fn actual_tree_loss_collapses_both_directional_canopies_and_removes_support() {
    let mut g = room();
    g.world.set_tile(5, 5, "oTree");
    g.world.set_tile(5, 6, "oBlock");
    let left = g.world.spawn("oLeaves", Vec2::new(64.0, 80.0));
    initialize_leaves(&mut g.world, left, false);
    let right = g.world.spawn("oLeaves", Vec2::new(96.0, 80.0));
    initialize_leaves(&mut g.world, right, false);
    assert_eq!(g.world.entity(left).unwrap().sprite, "sLeaves");
    assert_eq!(g.world.entity(right).unwrap().sprite, "sLeavesRight");
    g.step(&InputFrame::default());
    assert!(g.world.entity(left).is_some() && g.world.entity(right).is_some());
    g.world.set_tile(5, 5, "");
    g.step(&InputFrame::default());
    assert!(g.world.entity(left).is_none() && g.world.entity(right).is_none());
    assert_eq!(
        g.world
            .entities
            .iter()
            .filter(|e| e.object == "oLeaf")
            .count(),
        4
    );
    assert!(
        g.world
            .entities
            .iter()
            .filter(|e| e.object == "oLeaf")
            .all(|leaf| leaf.text.get("type").map(String::as_str) == Some("Leaf"))
    );
    g.player.pos = Vec2::new(72.0, 64.0);
    g.player.vel = Vec2::new(0.0, 2.0);
    for _ in 0..8 {
        g.step(&InputFrame::default());
    }
    assert!(
        g.player.pos.y > 80.0,
        "unsupported canopy no longer catches the player"
    );
}
#[test]
fn actual_top_canopy_requires_both_sides_and_dead_leaves_emit_no_debris() {
    let mut g = room();
    for x in [4, 6] {
        g.world.set_tile(x, 5, "oTree");
        g.world.set_tile(x, 6, "oBlock");
    }
    let top = g.world.spawn("oLeaves", Vec2::new(80.0, 80.0));
    initialize_leaves(&mut g.world, top, false);
    g.step(&InputFrame::default());
    assert_eq!(g.world.entity(top).unwrap().sprite, "sLeavesTop");
    g.world.set_tile(4, 5, "");
    g.step(&InputFrame::default());
    assert!(g.world.entity(top).is_none());
    assert_eq!(
        g.world
            .entities
            .iter()
            .filter(|e| e.object == "oLeaf")
            .count(),
        2
    );

    let mut g = room();
    g.world.set_tile(5, 5, "oTree");
    let dead = g.world.spawn("oLeaves", Vec2::new(96.0, 80.0));
    initialize_leaves(&mut g.world, dead, true);
    assert_eq!(g.world.entity(dead).unwrap().sprite, "sLeavesDeadR");
    g.world.set_tile(5, 5, "");
    g.step(&InputFrame::default());
    assert!(g.world.entity(dead).is_none());
    assert!(!g.world.entities.iter().any(|e| e.object == "oLeaf"));
}
#[test]
fn actual_blast_removes_unsupported_branch_but_preserves_tile_variants() {
    let mut g = room();
    g.player.pos = Vec2::new(240.0, 40.0);
    g.world.set_tile(5, 5, "oTree");
    let branch = g.world.spawn("oTreeBranch", Vec2::new(96.0, 80.0));
    let branch_tile = g.world.spawn("oTreeBranchTile", Vec2::new(144.0, 80.0));
    let leaves_tile = g.world.spawn("oLeavesTile", Vec2::new(176.0, 80.0));
    g.world.spawn("oExplosion", Vec2::new(88.0, 88.0));
    g.step(&InputFrame::default());
    assert!(g.world.tile(5, 5).unwrap().object.is_empty());
    assert!(g.world.entity(branch).is_none());
    assert_eq!(
        g.world
            .entities
            .iter()
            .filter(|e| e.object == "oLeaf")
            .count(),
        1
    );
    assert!(g.world.entity(branch_tile).is_some());
    assert!(g.world.entity(leaves_tile).is_some());
}
#[test]
fn actual_canopy_collapse_preserves_strict_view_boundary_and_dead_branches() {
    let mut g = room();
    g.world = World::new(50, 15, Area::Jungle, 5);
    let edge = g
        .world
        .spawn("oTreeBranch", Vec2::new(VIEW_WIDTH + 16.0, 80.0));
    let dead = g.world.spawn("oTreeBranch", Vec2::new(80.0, 80.0));
    g.world.entity_mut(dead).unwrap().sprite = "sTreeBranchDeadL".into();
    g.step(&InputFrame::default());
    assert!(g.world.entity(edge).is_some());
    assert!(g.world.entity(dead).is_none());
    assert!(!g.world.entities.iter().any(|e| e.object == "oLeaf"));
    g.world.entity_mut(edge).unwrap().pos.x -= 1.0;
    g.step(&InputFrame::default());
    assert!(g.world.entity(edge).is_none());
    assert_eq!(
        g.world
            .entities
            .iter()
            .filter(|e| e.object == "oLeaf")
            .count(),
        1
    );
}
#[test]
fn actual_psychic_player_effect_moves_collides_and_expires() {
    let mut g = room();
    let id = spawn_psychic_create_p(&mut g, Vec2::new(100.0, 80.0), Vec2::new(0.75, -2.0));
    g.step(&InputFrame::default());
    let e = g.world.entity(id).unwrap();
    assert_eq!(e.pos, Vec2::new(100.75, 78.0));
    assert!((e.vel.y + 1.4).abs() < 1e-9);
    assert_eq!(e.animation, 0.2);
    g.world.entity_mut(id).unwrap().vel.y = 5.8;
    g.step(&InputFrame::default());
    assert!((g.world.entity(id).unwrap().vel.y - 6.4).abs() < 1e-9);

    let mut g = room();
    let id = spawn_psychic_create_p(&mut g, Vec2::new(100.0, 40.0), Vec2::default());
    for _ in 0..29 {
        g.step(&InputFrame::default());
    }
    assert!(g.world.entity(id).is_some());
    g.step(&InputFrame::default());
    assert!(g.world.entity(id).is_none());

    let mut g = room();
    g.world.set_tile(5, 5, "oBlock");
    let id = spawn_psychic_create_p(&mut g, Vec2::new(79.0, 88.0), Vec2::default());
    assert!(!g.world.tiles_point(Vec2::new(79.0, 88.0), "oSolid"));
    g.step(&InputFrame::default());
    assert!(
        g.world.entity(id).is_none(),
        "sprite event collision extends beyond the origin"
    );
}
#[test]
fn actual_olmec_create_effect_keeps_its_creation_heading_and_expires() {
    let mut g = room();
    // Olmec Create writes canonical Y400 before the first Level activation.
    // Exact320x240 selects Original; one extra row keeps this configured
    // whole-room effect eligible without changing its heading/lifetime.
    g.set_simulation_view_extent(320.0, 256.0).unwrap();
    let olmec = g.world.spawn("oOlmec", Vec2::new(200.0, 80.0));
    let id = spawn_psychic_create_2(&mut g, Vec2::new(100.0, 96.0), Vec2::new(232.0, 96.0));
    let effect = g.world.entity(id).unwrap();
    assert_eq!(effect.text.get("type").map(String::as_str), Some(""));
    assert_eq!(effect.value("blinkToggle"), 0.0);
    assert_eq!(g.world.entity(id).unwrap().vel, Vec2::new(2.0, 0.0));
    g.step(&InputFrame::default());
    assert_eq!(g.world.entity(id).unwrap().pos, Vec2::new(102.0, 96.0));
    g.world.entity_mut(olmec).unwrap().pos = Vec2::new(100.0, 200.0);
    g.step(&InputFrame::default());
    assert_eq!(g.world.entity(id).unwrap().pos, Vec2::new(104.0, 96.0));
    for _ in 2..14 {
        g.step(&InputFrame::default());
    }
    assert!(g.world.entity(id).is_some());
    g.step(&InputFrame::default());
    assert!(g.world.entity(id).is_none());
}
#[test]
fn synchronous_bone_create_precedes_following_producer_draws_and_keeps_overrides() {
    let mut g = room();
    let mut source_draws = crate::Rng::new(1);
    let mut bones = Vec::new();
    for _ in 0..3 {
        source_draws.unit();
        source_draws.unit();
        source_draws.unit();
        source_draws.range(6);
        bones.push(spawn_detritus(&mut g, "oBone", Vec2::new(80.0, 80.0)));
    }
    assert_eq!(g.rng.range(9), source_draws.range(9));
    let bone = g.world.entity_mut(bones[0]).unwrap();
    bone.vel = Vec2::new(7.0, -3.0);
    g.step(&InputFrame::default());
    assert_eq!(g.world.entity(bones[0]).unwrap().vel.x, 7.0);
}
#[test]
fn actual_generated_tree_order_collapses_in_step_after_explosion_collision() {
    let mut g = room();
    g.player.pos = Vec2::new(240.0, 40.0);
    g.world.set_tile(5, 9, "oBlock");
    let mut branch = 0;
    // Source tree() creates the trunk bottom-to-top, interleaving births.
    // Step still dispatches all Trees before Leaves and TreeBranches.
    for y in (4..=8).rev() {
        g.world.set_tile(5, y, "oTree");
        initialize_tree(&mut g.world, 5, y);
        if y == 6 {
            branch = g.world.spawn("oTreeBranch", Vec2::new(96.0, 96.0));
        }
    }
    let leaves: Vec<_> = [64.0, 96.0]
        .into_iter()
        .map(|x| {
            let id = g.world.spawn("oLeaves", Vec2::new(x, 64.0));
            initialize_leaves(&mut g.world, id, false);
            id
        })
        .collect();
    g.world.spawn("oExplosion", Vec2::new(88.0, 136.0));
    g.step(&InputFrame::default());
    g.step(&InputFrame::default());
    assert!((4..=8).all(|y| g.world.tile(5, y).unwrap().object.is_empty()));
    assert!(g.world.entity(branch).is_none());
    assert!(leaves.iter().all(|&id| g.world.entity(id).is_none()));
    assert_eq!(
        g.world
            .entities
            .iter()
            .filter(|e| e.object == "oLeaf")
            .count(),
        5
    );
    let output: Vec<_> = g
        .world
        .entities
        .iter()
        .filter(|e| matches!(e.object.as_str(), "oRubble" | "oRubbleSmall" | "oLeaf"))
        .map(|e| e.object.as_str())
        .collect();
    let first_leaf = output.iter().position(|&object| object == "oLeaf").unwrap();
    assert!(
        output[first_leaf..].iter().all(|&object| object == "oLeaf"),
        "Tree Destroy outputs precede the later Leaves/Branch Step phases"
    );
}
#[test]
fn actual_canopy_step_uses_object_order_even_when_instance_births_are_reversed() {
    let mut g = room();
    g.world.spawn("oTreeBranch", Vec2::new(96.0, 80.0));
    let leaves = g.world.spawn("oLeaves", Vec2::new(64.0, 80.0));
    g.world.spawn("oTree", Vec2::new(80.0, 80.0));
    initialize_leaves(&mut g.world, leaves, false);
    g.step(&InputFrame::default());
    let output: Vec<_> = g
        .world
        .entities
        .iter()
        .filter(|e| matches!(e.object.as_str(), "oRubble" | "oRubbleSmall" | "oLeaf"))
        .collect();
    assert_eq!(
        output.iter().map(|e| e.object.as_str()).collect::<Vec<_>>(),
        [
            "oRubble",
            "oRubbleSmall",
            "oRubbleSmall",
            "oLeaf",
            "oLeaf",
            "oLeaf"
        ]
    );
    assert!(
        output[3..5].iter().all(|e| e.pos.x <= 80.0),
        "Leaves Step precedes Branch Step"
    );
    assert!(
        output[5].pos.x >= 96.0,
        "Branch emits the final Leaf despite being born first"
    );
}
#[test]
fn actual_authored_top_to_bottom_tree_order_cascades_once_per_source_step() {
    let mut g = room();
    g.player.pos = Vec2::new(240.0, 40.0);
    g.world.set_tile(5, 9, "oBlock");
    for y in 4..=8 {
        g.world.set_tile(5, y, "oTree");
        initialize_tree(&mut g.world, 5, y);
    }
    g.world.spawn("oExplosion", Vec2::new(88.0, 136.0));
    for remaining in [3, 2, 1, 0] {
        g.step(&InputFrame::default());
        assert_eq!(
            (4..=8)
                .filter(|&y| g.world.tile(5, y).unwrap().object == "oTree")
                .count(),
            remaining
        );
    }
}
#[test]
fn actual_dynamic_tree_order_uses_full_destroy_and_preserves_tree_tile() {
    let mut g = room();
    g.player.pos = Vec2::new(240.0, 40.0);
    g.world.set_tile(5, 9, "oBlock");
    let trees: Vec<_> = (4..=8)
        .rev()
        .map(|y| g.world.spawn("oTree", Vec2::new(80.0, f64::from(y) * 16.0)))
        .collect();
    let tile = g.world.spawn("oTreeTile", Vec2::new(160.0, 80.0));
    g.world.spawn("oExplosion", Vec2::new(88.0, 136.0));
    g.step(&InputFrame::default());
    g.step(&InputFrame::default());
    assert!(trees.iter().all(|&id| g.world.entity(id).is_none()));
    assert!(g.world.entity(tile).is_some());
    assert!(g.world.entities.iter().any(|e| e.object == "oRubbleSmall"));
}
#[test]
fn tree_create_reuses_metadata_and_keeps_the_creation_slot_idempotently() {
    let mut g = room();
    let metadata = g.world.spawn("oTerrainMetadata", Vec2::new(88.0, 88.0));
    g.world
        .entity_mut(metadata)
        .unwrap()
        .data
        .insert("cleanDeath".into(), 1.0);
    let earlier = g.world.spawn("oTreeBranch", Vec2::new(96.0, 80.0));
    g.world.set_tile(5, 5, "oTree");
    assert_eq!(initialize_tree(&mut g.world, 5, 5), metadata);
    assert_eq!(
        g.world
            .entities
            .iter()
            .filter(|e| e.object == "oTerrainMetadata")
            .count(),
        1
    );
    let tree_metadata = g.world.entity(metadata).unwrap();
    assert_eq!(tree_metadata.value("cleanDeath"), 1.0);
    assert_eq!(
        tree_metadata.text.get("type").map(String::as_str),
        Some("Tree")
    );
    assert_eq!(tree_metadata.value("burning"), 0.0);
    assert_eq!(tree_metadata.value("tree_initialized"), 1.0);
    let order: Vec<_> = g.world.entities.iter().map(|e| e.id).collect();
    assert_eq!(order, vec![earlier, metadata]);
    assert_eq!(initialize_tree(&mut g.world, 5, 5), metadata);
    assert_eq!(
        g.world.entities.iter().map(|e| e.id).collect::<Vec<_>>(),
        order
    );

    let fresh = initialize_tree(&mut g.world, 6, 5);
    let fresh_tree = g.world.entity(fresh).unwrap();
    assert_eq!(
        fresh_tree.text.get("type").map(String::as_str),
        Some("Tree")
    );
    assert_eq!(fresh_tree.value("burning"), 0.0);
    assert_eq!(fresh_tree.value("tree_initialized"), 1.0);
}
#[test]
fn source_one_shot_animation_lifetimes() {
    for (object, lifetime) in [
        ("oPoof", 15),
        ("oSmokePuff", 20),
        ("oBloodTrail", 9),
        ("oBloodSpark", 18),
        ("oLavaDrip", 13),
    ] {
        let mut g = room();
        let id = g.world.spawn(object, Vec2::new(80.0, 80.0));
        for _ in 1..lifetime {
            advance(&mut g);
            assert!(g.world.entity(id).is_some(), "{object}");
        }
        advance(&mut g);
        assert!(g.world.entity(id).is_none(), "{object}");
    }
}
#[test]
fn lava_drips_inherit_motion_gravity_and_solid_collision() {
    let mut g = room();
    let id = g.world.spawn("oLavaDrip", Vec2::new(80.0, 80.0));
    g.step(&InputFrame::default());
    assert_eq!(g.world.entity(id).unwrap().pos.y, 80.0);
    assert_eq!(g.world.entity(id).unwrap().vel.y, 0.6);
    g.step(&InputFrame::default());
    assert_eq!(g.world.entity(id).unwrap().pos.y, 80.6);
    assert_eq!(g.world.entity(id).unwrap().vel.y, 1.2);
    assert_eq!(g.world.entity(id).unwrap().animation, 0.8);
    g.world.set_tile(6, 5, "oBrick");
    let blocked = g.world.spawn("oLavaDrip", Vec2::new(100.0, 84.0));
    g.step(&InputFrame::default());
    assert!(g.world.entity(blocked).is_none());
}
#[test]
fn dark_rubble_outside_room_uses_complete_sprite_bounds() {
    let mut g = room();
    let outside = g.world.spawn("oRubbleDarkSmall", Vec2::new(-10.0, 80.0));
    let partial = g.world.spawn("oRubbleDark", Vec2::new(-1.0, 80.0));
    g.step(&InputFrame::default());
    assert!(g.world.entity(outside).is_none());
    assert!(g.world.entity(partial).is_some());
}
#[test]
fn webbed_leaf_and_lava_drip_stop_animation_and_remain_caught() {
    let mut g = room();
    for x in 0..20 {
        g.world.set_tile(x, 3, "oBrick");
    }
    g.world.spawn("oWeb", Vec2::new(76.0, 76.0));
    let leaf = g.world.spawn("oLeaf", Vec2::new(80.0, 80.0));
    let drip = g.world.spawn("oLavaDrip", Vec2::new(80.0, 80.0));
    for _ in 0..20 {
        g.step(&InputFrame::default());
    }
    assert_eq!(g.world.entity(leaf).unwrap().animation, 0.0);
    assert_eq!(g.world.entity(drip).unwrap().animation, 0.0);
}
fn dark_room() -> Game {
    let mut g = room();
    for x in 0..20 {
        g.world.set_tile(x, 3, "oBrick");
    }
    g.world.dark = true;
    g.player.facing = -1;
    g
}
#[test]
fn canonical_darkness_tracks_lamp_approach_and_source_family_inheritance() {
    let mut g = dark_room();
    g.world.spawn("oLampRed", Vec2::new(80.0, 32.0));
    g.step(&InputFrame::default());
    // Aggregate StandLeft ends at x45; LampRed aggregate starts at x81.
    assert_eq!(g.data["darkness"], 36.0 / 160.0);
    g.player.pos.x = 60.0;
    g.step(&InputFrame::default());
    assert_eq!(g.data["darkness"], 16.0 / 160.0);
}
#[test]
fn canonical_darkness_clamps_unlit_rooms_and_honors_crown_during_dead_simulation() {
    let mut g = dark_room();
    g.step(&InputFrame::default());
    assert_eq!(g.data["darkness"], 0.9);
    g.player.equipment.insert("Crown".into());
    g.step(&InputFrame::default());
    assert_eq!(g.data["darkness"], 0.0);
    g.player.health = 0.0;
    g.state = crate::RunState::Dead;
    g.step(&InputFrame::default());
    assert_eq!(g.data["darkness"], 0.0);
}
#[test]
fn canonical_darkness_keeps_source_explosion_flash_below_zero() {
    let mut g = dark_room();
    g.player.health = 100.0;
    let id = g.world.spawn("oExplosion", g.player.pos);
    let explosion = g.world.entity_mut(id).unwrap();
    crate::items::init_entity(explosion);
    explosion.animation = 3.0;
    g.step(&InputFrame::default());
    assert_eq!(g.data["darkness"], -48.0 / 160.0);
}
#[test]
fn canonical_darkness_consumes_flare_step_cache_after_player_repositioning() {
    let mut g = dark_room();
    let flare = g.world.spawn("oFlare", Vec2::new(80.0, 32.0));
    g.step(&InputFrame::default());
    assert_eq!(
        g.data["darkness"], 0.0,
        "Flare Create initializes its cache to zero"
    );
    let cached = g.world.entity(flare).unwrap().value("dist_to_player");
    assert!(cached > 0.0);
    g.player.pos.x = 200.0;
    g.step(&InputFrame::default());
    assert_eq!(g.data["darkness"], (cached / 160.0).min(0.9));
    assert_eq!(g.data.get("darkness_lerp").copied().unwrap_or(0.0), 0.0);
}
#[test]
fn canonical_darkness_lerp_consumption_and_room_create_reset_follow_source() {
    let mut g = dark_room();
    g.player.equipment.insert("Crown".into());
    g.data.insert("darkness_lerp".into(), 1.0);
    for expected in [0.9, 0.9, 0.8] {
        g.step(&InputFrame::default());
        assert!((g.data["darkness"] - expected).abs() < 1e-9);
    }
    g.next_level();
    assert_eq!(g.data["darkness_lerp"], 0.0);
    assert_eq!(g.data["darkness"], if g.world.dark { 1.0 } else { 0.0 });
}
#[test]
fn title_hint_hand_loops_source_frames_without_moving_or_expiring() {
    let mut g = room();
    g.flags.insert("hub".into());
    for x in 0..20 {
        g.world.set_tile(x, 3, "oBrick");
    }
    let pos = Vec2::new(88.0, 80.0);
    let id = g.world.spawn("oHintHand", pos);
    for step in 1..=20 {
        g.step(&InputFrame::default());
        let hand = g.world.entity(id).unwrap();
        assert_eq!(hand.pos, pos);
        assert_eq!(hand.animation, (f64::from(step) * 0.5) % 5.0);
        assert_eq!(hand.sprite, "sHintPoint");
    }
}
fn contained_pool(object: &str, tiles: bool) -> Game {
    let mut g = room();
    g.flags.insert("custom".into());
    for x in 0..20 {
        g.world.set_tile(x, 3, "oBrick");
    }
    for x in 5..9 {
        g.world.set_tile(x, 6, "oBrick");
        if tiles {
            g.world.set_tile(x, 5, object);
        } else {
            g.world.spawn(object, Vec2::new(x as f64 * 16.0, 80.0));
        }
    }
    g.world.set_tile(4, 5, "oBrick");
    g.world.set_tile(9, 5, "oBrick");
    g.world.fluid_dirty = false;
    g
}
#[test]
fn mattock_breach_triggers_source_fluid_drainage_on_next_global_pass() {
    for object in ["oWaterSwim", "oLava"] {
        for tiles in [false, true] {
            let mut g = contained_pool(object, tiles);
            g.player.pos = Vec2::new(64.0, 88.0);
            g.player.facing = 1;
            g.player.attack_timer = 3;
            g.player.set_sprite("sWhipRight");
            let hit = g.world.spawn("oMattockHit", Vec2::new(80.0, 96.0));
            let hit = g.world.entity_mut(hit).unwrap();
            hit.animation = catalog::sprite_frame_count(&hit.sprite) as f64 - 0.5;
            g.step(&InputFrame::default());
            assert!(g.world.tile(5, 6).unwrap().object.is_empty());
            assert!(
                g.world.fluid_dirty,
                "solid Destroy must request the global pass"
            );
            for _ in 0..8 {
                g.step(&InputFrame::default());
            }
            assert!(
                !g.world
                    .entities
                    .iter()
                    .any(|e| e.alive && catalog::is_a(&e.object, "oWater")),
                "{object} dynamic={}",
                !tiles
            );
            assert!(
                !g.world
                    .tiles
                    .iter()
                    .any(|tile| catalog::is_a(&tile.object, "oWater"))
            );
            assert!(!g.world.fluid_dirty);
        }
    }
}
#[test]
fn unrequested_pool_stays_intact_and_fluid_pass_keeps_source_exemptions() {
    let mut quiet = contained_pool("oWaterSwim", false);
    quiet.step(&InputFrame::default());
    assert_eq!(
        quiet
            .world
            .entities
            .iter()
            .filter(|e| e.object == "oWaterSwim")
            .count(),
        4
    );
    for (boss, custom, load_level, y, expected) in [
        (true, false, false, 80.0, 1),
        (false, false, false, 512.0, 1),
        (false, true, false, 512.0, 0),
        (false, false, true, 512.0, 0),
    ] {
        let mut g = room();
        g.world = World::new(20, 40, if boss { Area::Boss } else { Area::Jungle }, 5);
        for x in 0..20 {
            g.world.set_tile(x, 3, "oBrick");
        }
        if custom {
            g.flags.insert("custom".into());
            // Classic plays custom files in rLoadLevel. The Rust adapter
            // keeps the authored filename as the world's visible name.
            g.world.name = "bottom-row-custom.lvl".into();
        }
        if load_level {
            g.world.name = "rLoadLevel".into();
        }
        if y >= 512.0 {
            g.camera.y = y - 160.0;
        }
        g.world.spawn("oWaterSwim", Vec2::new(80.0, y));
        g.world.fluid_dirty = true;
        g.step(&InputFrame::default());
        assert_eq!(
            g.world
                .entities
                .iter()
                .filter(|e| e.alive && e.object == "oWaterSwim")
                .count(),
            expected
        );
    }
}

fn bottom_row_custom_water_pool() -> crate::level::Level {
    let mut level = crate::level::Level::default();
    level.set_tile(3, 31, '1').unwrap();
    level.set_tile(4, 31, 'w').unwrap();
    level.set_tile(5, 31, '1').unwrap();
    level
}

fn break_bottom_row_pool_wall_and_drain(game: &mut Game, name: &str) {
    assert_eq!(game.world.name, name);
    assert!(
        game.world
            .tile(5, 32)
            .is_some_and(|tile| tile.object == "oWaterSwim")
    );
    // oSolid Destroy is the source checkWater trigger. Its next oGame
    // Step runs before the player and drains this y=512 water in rLoadLevel.
    assert!(crate::items::explosives::destroy_terrain_self(game, 4, 32));
    assert!(game.world.fluid_dirty);
    game.step(&InputFrame::default());
    assert!(
        game.world
            .tile(5, 32)
            .is_some_and(|tile| tile.object.is_empty()),
        "{name}"
    );
    assert_eq!(game.data["water_counter"], 1.0, "{name}");
    assert!(game.world.fluid_dirty, "{name}");
    game.step(&InputFrame::default());
    assert_eq!(game.data["water_counter"], 0.0, "{name}");
    assert!(!game.world.fluid_dirty, "{name}");
}

#[test]
fn initial_custom_load_drains_bottom_row_water_in_rloadlevel() {
    let mut game = room();
    let level = bottom_row_custom_water_pool();
    game.load_custom(&level, "initial-bottom-row.lvl", "");
    // oLoadLevel Create runs scrLoadLevel() and builds the map in rLoadLevel.
    break_bottom_row_pool_wall_and_drain(&mut game, "initial-bottom-row.lvl");
}

#[test]
fn linked_custom_load_drains_bottom_row_water_in_rloadlevel() {
    let mut game = room();
    let first = crate::level::Level::default();
    game.load_custom(&first, "initial.lvl", "");
    let linked = bottom_row_custom_water_pool();
    game.continue_custom(&linked, "linked-bottom-row.lvl", "initial.lvl");
    // oTransition Step returns to rLoadLevel; oLoadLevel Create calls
    // scrLoadLevel(-1), so the linked room has the same bottom-row rule.
    break_bottom_row_pool_wall_and_drain(&mut game, "linked-bottom-row.lvl");
}

#[test]
fn dirty_boss_fluid_pass_resets_source_counter_before_skipping_water_work() {
    let mut game = room();
    game.world = World::new(20, 40, Area::Boss, 16);
    game.world.fluid_dirty = true;
    game.data.insert("water_counter".into(), 7.0);

    fluid_tick(&mut game);

    assert_eq!(game.data["water_counter"], 0.0);
    assert!(!game.world.fluid_dirty);
}
#[test]
fn fluid_pass_uses_prior_activation_and_fixed_descendant_count() {
    let mut g = room();
    g.world = World::new(80, 20, Area::Jungle, 5);
    g.flags.insert("custom".into());
    for x in 0..80 {
        g.world.set_tile(x, 3, "oBrick");
    }
    let chain: Vec<_> = [392.0, 408.0, 424.0, 440.0]
        .into_iter()
        .map(|x| g.world.spawn("oWaterSwim", Vec2::new(x, 80.0)))
        .collect();
    let isolated = g.world.spawn("oWaterSwim", Vec2::new(600.0, 80.0));
    // Fresh source instances start active. The first Level553 Step performs
    // the initial region deactivation before a later Game318 fluid request.
    g.step(&InputFrame::default());
    g.world.fluid_dirty = true;
    g.step(&InputFrame::default());
    assert!(chain[..2].iter().all(|id| g.world.entity(*id).is_none()));
    assert!(chain[2..].iter().all(|id| g.world.entity(*id).is_some()));
    assert_eq!(g.data["water_counter"], 2.0);
    assert!(g.world.entity(isolated).is_some());
    g.step(&InputFrame::default());
    assert!(g.world.entity(isolated).is_some());
    assert!(!g.world.fluid_dirty);
}

#[test]
fn fluid_neighbor_query_ignores_a_cell_drained_earlier_in_the_same_pass() {
    let mut g = room();
    g.flags.insert("custom".into());
    // The right cell remains supported. Its exposed top is blocked, and
    // its left point is covered by the solid beneath the drained cell.
    for (x, y) in [(5, 5), (5, 6), (6, 4), (6, 6), (7, 5)] {
        g.world.set_tile(x, y, "oBrick");
    }
    let drained = g.world.spawn("oWaterSwim", Vec2::new(80.0, 80.0));
    g.world.entity_mut(drained).unwrap().set_sprite("sWaterTop");
    let survivor = g.world.spawn("oWaterSwim", Vec2::new(96.0, 80.0));
    g.world.fluid_dirty = true;
    crate::dispatcher::register_instances(&mut g);

    fluid_tick(&mut g);

    assert!(
        g.world
            .entities
            .iter()
            .any(|entity| entity.id == drained && !entity.alive)
    );
    let survivor = g.world.entity(survivor).unwrap();
    assert!(survivor.alive);
    assert_eq!(survivor.sprite, "sWater");
}

#[test]
fn magma_inherits_detritus_lifetime_and_instance_cap_without_replacing_launch() {
    let mut g = room();
    for x in 0..20 {
        g.world.set_tile(x, 3, "oBrick");
    }
    let id = g.world.spawn("oMagma", Vec2::new(80.0, 80.0));
    let magma = g.world.entity_mut(id).unwrap();
    magma.data.insert("started".into(), 1.0);
    magma.data.insert("world_effect_initialized".into(), 1.0);
    magma.data.insert("life".into(), 1.0);
    magma.data.insert("gravity".into(), 0.0);
    magma.vel = Vec2::new(1.0, 0.0);
    g.step(&InputFrame::default());
    assert_eq!(g.world.entity(id).unwrap().pos, Vec2::new(81.0, 80.0));
    g.step(&InputFrame::default());
    assert!(g.world.entity(id).is_none());
    let mut g = room();
    for _ in 0..32 {
        g.world.spawn("oBone", Vec2::new(80.0, 80.0));
    }
    let rejected = g.world.spawn("oMagma", Vec2::new(80.0, 80.0));
    g.step(&InputFrame::default());
    assert!(g.world.entity(rejected).is_none());
}
fn configured_lava(g: &mut Game, pos: Vec2, terrain: bool) -> u64 {
    for x in 0..20 {
        g.world.set_tile(x, 3, "oBrick");
    }
    let id = if terrain {
        g.world
            .set_tile((pos.x / 16.0) as usize, (pos.y / 16.0) as usize, "oLava");
        g.world
            .spawn("oTerrainMetadata", Vec2::new(pos.x + 8.0, pos.y + 8.0))
    } else {
        g.world.spawn("oLava", pos)
    };
    let lava = g.world.entity_mut(id).unwrap();
    if terrain {
        lava.text.insert("terrain_sprite".into(), "sLavaTop".into());
    } else {
        lava.set_sprite("sLavaTop");
    }
    lava.data.insert("lava_initialized".into(), 1.0);
    lava.data.insert("spurt".into(), 1.0);
    lava.data.insert("spurt_time".into(), 100.0);
    lava.data.insert("spurt_counter".into(), 1.0);
    id
}
#[test]
fn lava_and_tile_metadata_animate_and_spurt_on_source_counter_boundary() {
    for terrain in [false, true] {
        let mut g = room();
        // Canonical seed 10 selects Flame, whose resource 456 Step has
        // already passed when Lava 573 creates it. This preserves the birth
        // position witness; Magma 649 would move during this same Step.
        g.rng = crate::Rng::new(10);
        let id = configured_lava(&mut g, Vec2::new(80.0, 96.0), terrain);
        g.step(&InputFrame::default());
        let lava = g.world.entity(id).unwrap();
        assert_eq!(lava.animation, 0.4);
        assert_eq!(lava.value("spurt_counter"), 0.0);
        assert!(
            !g.world
                .entities
                .iter()
                .any(|e| matches!(e.object.as_str(), "oFlame" | "oMagma"))
        );
        g.step(&InputFrame::default());
        let lava = g.world.entity(id).unwrap();
        assert_eq!(lava.animation, 0.8);
        assert_eq!(lava.value("spurt_counter"), 100.0);
        let particle = g
            .world
            .entities
            .iter()
            .find(|e| matches!(e.object.as_str(), "oFlame" | "oMagma"))
            .unwrap();
        assert_eq!(particle.pos, Vec2::new(88.0, 92.0));
        assert!((-4.0..=-1.0).contains(&particle.vel.y));
        let particle_id = particle.id;
        g.step(&InputFrame::default());
        assert!(
            g.world.entity(particle_id).unwrap().pos.y < 92.0,
            "Create must preserve launch override"
        );
    }
}
#[test]
fn lava_spurt_clock_pauses_at_exact_240_pixel_distance_and_authored_defaults_stay_off() {
    let mut g = room();
    let id = configured_lava(&mut g, Vec2::new(280.0, 40.0), false);
    g.step(&InputFrame::default());
    assert_eq!(g.world.entity(id).unwrap().value("spurt_counter"), 1.0);
    g.player.pos.x = 41.0;
    g.step(&InputFrame::default());
    assert_eq!(g.world.entity(id).unwrap().value("spurt_counter"), 0.0);
    let authored = g.world.spawn("oLava", Vec2::new(96.0, 96.0));
    g.step(&InputFrame::default());
    let authored = g.world.entity(authored).unwrap();
    assert_eq!(authored.value("spurt"), 0.0);
    assert!((100.0..=300.0).contains(&authored.value("spurt_time")));
    assert_eq!(
        authored.value("spurt_counter"),
        authored.value("spurt_time")
    );
    assert_eq!(authored.animation, 0.4);
}

#[test]
fn lava_spurts_in_ending_rooms_without_a_player_distance_gate() {
    let mut g = room();
    g.world.name = "rEnd".into();
    g.player.pos = Vec2::new(1000.0, 1000.0);
    g.rng = crate::Rng::new(10);
    assert!(!g.is_level());
    let id = configured_lava(&mut g, Vec2::new(80.0, 96.0), false);

    g.step(&InputFrame::default());
    assert_eq!(g.world.entity(id).unwrap().value("spurt_counter"), 0.0);
    assert!(
        !g.world
            .entities
            .iter()
            .any(|e| matches!(e.object.as_str(), "oFlame" | "oMagma"))
    );

    g.step(&InputFrame::default());
    assert_eq!(g.world.entity(id).unwrap().value("spurt_counter"), 100.0);
    assert!(
        g.world
            .entities
            .iter()
            .any(|e| matches!(e.object.as_str(), "oFlame" | "oMagma"))
    );
}

#[test]
fn lava_spurts_initialize_both_flame_and_magma_before_overriding_launch() {
    let mut seen = std::collections::BTreeSet::new();
    for seed in 0..128 {
        let mut g = room();
        g.rng = crate::Rng::new(seed);
        let id = configured_lava(&mut g, Vec2::new(80.0, 96.0), false);
        g.world
            .entity_mut(id)
            .unwrap()
            .data
            .insert("spurt_counter".into(), 0.0);
        let mut source = g.rng.clone();
        let magma = source.chance(1, 8);
        source.unit();
        source.unit();
        source.unit();
        let gravity = f64::from(1 + source.range(6)) * 0.1;
        let launch = -f64::from(1 + source.range(4));
        g.step(&InputFrame::default());
        let particle = g
            .world
            .entities
            .iter()
            .find(|e| matches!(e.object.as_str(), "oFlame" | "oMagma"))
            .unwrap();
        seen.insert(particle.object.clone());
        assert_eq!(particle.object == "oMagma", magma);
        // Magma649 receives Step after Lava573 creates it. Flame456's
        // resource phase has already passed, so its first Step is tomorrow.
        assert!((particle.vel.y - (launch + if magma { gravity } else { 0.0 })).abs() < 1e-9);
        assert_eq!(particle.value("life"), if magma { 59.0 } else { 60.0 });
        assert_eq!(particle.value("world_effect_initialized"), 1.0);
        if particle.object == "oMagma" {
            assert_eq!(particle.health, 200);
            assert_eq!(particle.value("started"), 1.0);
            assert_eq!(particle.value("collision_left"), -8.0);
        }
    }
    assert_eq!(
        seen,
        ["oFlame".to_owned(), "oMagma".to_owned()]
            .into_iter()
            .collect()
    );
}
#[test]
fn game_steps_animate_and_remove_splash_burn_and_laser_explosion() {
    // These are real gameplay-spawned effects, not persistent decorations.
    // Previously each survived indefinitely at frame zero in Game::step.
    for (object, speed, lifetime) in [
        ("oSplash", 0.6, 11),
        ("oBurn", 0.4, 23),
        ("oLaserExplode", 0.8, 11),
        ("oFlameTrail", 0.4, 13),
        ("oYellowTrail", 1.0, 12),
        ("oLaserTrail", 0.8, 7),
    ] {
        let mut g = room();
        for x in 0..20 {
            g.world.set_tile(x, 3, "oBrick");
        }
        let id = spawn_effect(&mut g, object, Vec2::new(80.0, 80.0));
        assert_eq!(
            g.events
                .iter()
                .filter(
                    |event| matches!(event,GameEvent::Sound{name,..} if name=="sndSmallExplode")
                )
                .count(),
            usize::from(object == "oLaserExplode")
        );
        for step in 1..lifetime {
            g.step(&InputFrame::default());
            let effect = g.world.entity(id).expect(object);
            assert!((effect.animation - speed * f64::from(step)).abs() < 1e-9);
            if object == "oBurn" {
                assert!((effect.pos.y - (80.0 - 0.1 * f64::from(step))).abs() < 1e-9);
            }
            let sounds = g.events.iter().filter(|event| {
                matches!(event, GameEvent::Sound { name, .. } if name == "sndSmallExplode")
            }).count();
            assert_eq!(sounds, 0);
        }
        g.step(&InputFrame::default());
        assert!(g.world.entity(id).is_none(), "{object} must finish once");
        assert!(g.player.health > 0.0);
    }
}
#[test]
fn burn_uses_source_origin_point_collision_against_moving_solids() {
    let mut g = room();
    for x in 0..20 {
        g.world.set_tile(x, 3, "oBrick");
        g.world.set_tile(x, 7, "oBrick");
    }
    g.world.spawn("oPushBlock", Vec2::new(80.0, 96.0));
    let touching = g.world.spawn("oBurn", Vec2::new(80.0, 104.0));
    let outside = g.world.spawn("oBurn", Vec2::new(79.9, 104.0));
    g.step(&InputFrame::default());
    assert!(g.world.entity(touching).is_none());
    assert!(g.world.entity(outside).is_some());
}
#[test]
fn burn_point_queries_see_tall_tile_masks_below_their_storage_cell() {
    let mut g = room();
    for x in 0..20 {
        g.world.set_tile(x, 3, "oBrick");
    }
    g.world.set_tile(5, 4, "oMoai");
    let id = g.world.spawn("oBurn", Vec2::new(88.0, 104.0));
    assert!(g.world.tile(5, 6).unwrap().object.is_empty());
    g.step(&InputFrame::default());
    assert!(g.world.entity(id).is_none());
}
#[test]
fn laser_wall_collision_produces_a_finite_animated_explosion() {
    let mut g = room();
    for x in 0..20 {
        g.world.set_tile(x, 3, "oBrick");
    }
    g.world.set_tile(6, 6, "oBlock");
    let laser = g.world.spawn("oLaser", Vec2::new(104.0, 104.0));
    g.step(&InputFrame::default());
    assert!(g.world.entity(laser).is_none());
    let explosion = g
        .world
        .entities
        .iter()
        .find(|e| e.object == "oLaserExplode")
        .unwrap();
    assert_eq!(explosion.animation, 0.8);
    let id = explosion.id;
    assert!(g.events.iter().any(|event| {
        matches!(event, GameEvent::Sound { name, .. } if name == "sndSmallExplode")
    }));
    for _ in 1..11 {
        g.step(&InputFrame::default());
    }
    assert!(g.world.entity(id).is_none());
}
#[test]
fn altar_flames_bounce_emit_bounded_trails_and_finish_as_smoke() {
    let mut g = room();
    for x in 0..20 {
        g.world.set_tile(x, 3, "oBrick");
        g.world.set_tile(x, 7, "oBrick");
    }
    let id = g.world.spawn("oFlame", Vec2::new(80.0, 104.0));
    // Fixed initial launch isolates the source life/grounding behavior from
    // random launch velocity; all updates still run through Game::step.
    let flame = g.world.entity_mut(id).unwrap();
    flame.data.insert("world_effect_initialized".into(), 1.0);
    flame.data.insert("life".into(), 60.0);
    flame.data.insert("gravity".into(), 0.6);
    flame.vel = Vec2::new(0.0, 1.0);
    g.step(&InputFrame::default());
    assert_eq!(g.world.entity(id).unwrap().sprite, "sFlame");
    g.step(&InputFrame::default());
    assert!(g.world.entities.iter().any(|e| e.object == "oFlameTrail"));
    for _ in 0..60 {
        g.step(&InputFrame::default());
        assert!(
            g.world
                .entities
                .iter()
                .filter(|e| e.object == "oFlameTrail")
                .count()
                <= 12
        );
    }
    assert!(g.world.entity(id).is_none());
    assert!(
        g.world
            .entities
            .iter()
            .all(|e| !matches!(e.object.as_str(), "oFlame" | "oFlameTrail" | "oSmokePuff"))
    );
}
#[test]
fn water_extinguishes_flame_with_collision_and_destroy_smoke_events() {
    let mut g = room();
    for x in 0..20 {
        g.world.set_tile(x, 3, "oBrick");
    }
    g.world.set_tile(5, 5, "oWaterSwim");
    let id = g.world.spawn("oFlame", Vec2::new(88.0, 88.0));
    let flame = g.world.entity_mut(id).unwrap();
    flame.data.insert("world_effect_initialized".into(), 1.0);
    flame.data.insert("life".into(), 60.0);
    flame.data.insert("gravity".into(), 0.0);
    g.step(&InputFrame::default());
    assert!(g.world.entity(id).is_none());
    assert_eq!(
        g.world
            .entities
            .iter()
            .filter(|e| e.object == "oSmokePuff")
            .count(),
        2
    );
}

#[test]
fn flame_bottom_probe_uses_the_active_solid_family_even_when_entity_is_not_solid() {
    let mut g = room();
    let id = g.world.spawn("oFlame", Vec2::new(100.0, 100.0));
    let trap = g.world.spawn("oArrowTrapLeft", Vec2::new(100.0, 104.0));
    // GameMaker's object has its own `solid` property false; the source
    // collision query still selects it through the oSolid family.
    g.world.entity_mut(trap).unwrap().solid = false;

    let mut particle = g.world.entity(id).unwrap().clone();
    particle.data.insert("world_effect_initialized".into(), 1.0);
    particle.data.insert("life".into(), 60.0);
    particle.data.insert("gravity".into(), 0.0);
    particle.vel = Vec2::new(0.0, 0.0);
    flame(&mut g, &mut particle);

    assert_eq!(particle.value("life"), 20.0);
}

#[test]
fn flame_bottom_probe_respects_rotating_boulder_mask_pixels() {
    // Frame zero of sBoulderRotateR has an empty top-left corner. The
    // source's precise collision_line must leave that Flame alive, while
    // an eight-pixel line over the opaque span clamps its life to 20.
    for (flame_x, expected_life) in [(68.0, 59.0), (79.0, 20.0)] {
        let mut g = room();
        let id = g.world.spawn("oFlame", Vec2::new(flame_x, 60.0));
        let boulder = g.world.spawn("oBoulder", Vec2::new(80.0, 80.0));
        g.world
            .entity_mut(boulder)
            .unwrap()
            .set_sprite("sBoulderRotateR");

        let mut particle = g.world.entity(id).unwrap().clone();
        particle.data.insert("world_effect_initialized".into(), 1.0);
        particle.data.insert("life".into(), 60.0);
        particle.data.insert("gravity".into(), 0.0);
        particle.vel = Vec2::new(0.0, 0.0);
        flame(&mut g, &mut particle);

        assert_eq!(particle.value("life"), expected_life, "flame x={flame_x}");
    }
}

#[test]
fn detritus_move_to_ignores_head_overlap_in_horizontal_probe() {
    let mut g = room();
    g.world.set_tile(5, 4, "oBlock");
    let id = g.world.spawn("oBone", Vec2::new(76.0, 80.0));
    let bone = g.world.entity_mut(id).unwrap();
    bone.data.insert("world_effect_initialized".into(), 1.0);
    bone.data.insert("life".into(), 60.0);
    bone.data.insert("gravity".into(), 0.0);
    bone.vel = Vec2::new(1.0, 0.0);
    g.step(&InputFrame::default());
    assert_eq!(g.world.entity(id).unwrap().pos.x, 77.0);
}
#[test]
fn particle_alarm_trails_remain_at_pre_movement_position() {
    for (object, trail, first_emission) in
        [("oBlood", "oBloodTrail", 1), ("oFlame", "oFlameTrail", 2)]
    {
        let mut g = room();
        let id = g.world.spawn(object, Vec2::new(80.0, 80.0));
        let particle = g.world.entity_mut(id).unwrap();
        particle.data.insert("world_effect_initialized".into(), 1.0);
        particle.data.insert("life".into(), 60.0);
        particle.data.insert("gravity".into(), 0.0);
        particle.vel = Vec2::new(2.0, 0.0);
        for _ in 0..first_emission {
            g.step(&InputFrame::default());
        }
        let particle = g.world.entity(id).unwrap();
        let trail = g.world.entities.iter().find(|e| e.object == trail).unwrap();
        assert_eq!(trail.pos, Vec2::new(particle.pos.x - 2.0, particle.pos.y));
    }
}
#[test]
fn particle_alarm_trail_cap_ignores_offscreen_deactivated_instances() {
    for (object, trail) in [("oBlood", "oBloodTrail"), ("oFlame", "oFlameTrail")] {
        let mut g = Game::shell(1, RulesPreset::Classic);
        g.world = World::new(100, 40, Area::Mines, 1);
        g.player.pos = Vec2::new(160.0, 152.0);
        g.player.previous_pos = g.player.pos;
        g.player.grounded = true;
        g.player.state = crate::PlayerState::Standing;
        g.flags.remove("low_graphics");

        let mut offscreen_trails = Vec::new();
        for index in 0..12 {
            let id = g.spawn(
                trail,
                Vec2::new(
                    1000.0 + f64::from(index % 4) * 16.0,
                    128.0 + f64::from(index / 4) * 16.0,
                ),
            );
            let effect = g.world.entity_mut(id).unwrap();
            effect.alarms = [-1; 12];
            effect.data.insert("gravity".into(), 0.0);
            effect.vel = Vec2::default();
            offscreen_trails.push(id);
        }

        let particle = g.spawn(object, Vec2::new(160.0, 128.0));
        let effect = g.world.entity_mut(particle).unwrap();
        effect.alarms[0] = -1;
        effect.data.insert("gravity".into(), 0.0);
        effect.vel = Vec2::default();

        g.step(&InputFrame::default());

        assert!(offscreen_trails.iter().all(|id| {
            g.world
                .entity(*id)
                .is_some_and(|trail| trail.alive && !trail.engine_active)
        }));
        assert!(
            g.world
                .entity(particle)
                .is_some_and(|effect| effect.alive && effect.engine_active)
        );
        g.world.entity_mut(particle).unwrap().alarms[0] = 1;
        g.step(&InputFrame::default());
        let live_trails: Vec<_> = g
            .world
            .entities
            .iter()
            .filter(|effect| effect.alive && effect.object == trail)
            .collect();
        assert_eq!(
            live_trails.len(),
            13,
            "{object} alarm should ignore inactive trails"
        );
        assert!(live_trails.iter().any(|effect| effect.engine_active));
    }
}
#[test]
fn ice_trim_creates_initialized_drips_and_requires_ceiling_support() {
    let mut g = room();
    g.world.set_tile(5, 3, "oIce");
    let id = g.world.spawn("oIceBottom", Vec2::new(80.0, 64.0));
    g.world
        .entity_mut(id)
        .unwrap()
        .data
        .insert("drip_alarm".into(), 1.0);
    advance(&mut g);
    let drip = g
        .world
        .entities
        .iter()
        .find(|e| e.object == "oDrip")
        .unwrap();
    assert_eq!(drip.pos, Vec2::new(88.0, 68.0));
    assert_eq!(drip.text.get("type").map(String::as_str), Some("Drip"));
    g.world.set_tile(5, 3, "");
    advance(&mut g);
    assert!(g.world.entity(id).is_none());
}
#[test]
fn explicit_frozen_caveman_releases_once_with_source_stun() {
    let mut g = room();
    g.world.set_tile(5, 4, "oIce");
    let frozen = g.world.spawn("oFrozenCaveman", Vec2::new(80.0, 64.0));
    advance(&mut g);
    assert!(g.world.entity(frozen).is_some());
    g.world.set_tile(5, 4, "");
    advance(&mut g);
    advance(&mut g);
    let released: Vec<_> = g
        .world
        .entities
        .iter()
        .filter(|e| e.alive && e.object == "oCaveman")
        .collect();
    assert_eq!(released.len(), 1);
    assert_eq!(released[0].state, 98);
    assert_eq!(released[0].timer, 200);
    assert_eq!(released[0].value("invincible"), 20.0);
}
#[test]
fn fake_bones_rise_once_and_make_a_real_skeleton() {
    let mut g = room();
    g.player.pos = Vec2::new(40.0, 40.0);
    let id = g.world.spawn("oFakeBones", Vec2::new(32.0, 32.0));
    for _ in 0..6 {
        advance(&mut g);
    }
    assert!(g.world.entity(id).is_none());
    assert_eq!(
        g.world
            .entities
            .iter()
            .filter(|e| e.object == "oSkeleton")
            .count(),
        1
    );
}
#[test]
fn parachute_visual_follows_opens_and_becomes_used() {
    let mut g = room();
    g.player.data.insert("parachute_open".into(), 1.0);
    for _ in 0..5 {
        advance(&mut g);
    }
    let e = g
        .world
        .entities
        .iter()
        .find(|e| e.alive && e.object == "oParachute")
        .unwrap();
    assert_eq!(e.sprite, "sParachute");
    assert_eq!(e.pos, Vec2::new(32.0, 24.0));
    g.player.data.insert("parachute_open".into(), 0.0);
    advance(&mut g);
    assert!(
        !g.world
            .entities
            .iter()
            .any(|e| e.alive && e.object == "oParachute")
    );
    assert!(
        g.world
            .entities
            .iter()
            .any(|e| e.alive && e.object == "oParaUsed")
    );
    let used = g
        .world
        .entities
        .iter()
        .find(|e| e.alive && e.object == "oParaUsed")
        .unwrap();
    assert_eq!(used.text.get("type").map(String::as_str), Some(""));
    assert_eq!(used.value("blinkToggle"), 0.0);
}
#[test]
fn naturally_deployed_parachute_is_interrupted_by_yeti_zero_timer_and_timed_stun() {
    let mut level = crate::level::Level::default();
    level.set_tile(20, 2, '@').unwrap();
    for x in 0..40 {
        level.set_tile(x, 28, '1').unwrap();
    }
    let mut g = Game::shell(11, RulesPreset::Classic);
    g.load_custom(&level, "parachute-throw", "");
    let pickup = g.world.spawn(
        "oParaPickup",
        Vec2::new(g.player.pos.x, g.player.pos.y + 4.0),
    );
    g.world
        .entity_mut(pickup)
        .unwrap()
        .data
        .insert("cost".into(), 0.0);
    // Source Player Step1219 starts a whip before airborne Down+Attack
    // pickup. Use a real first attack so the next attack reaches the
    // pickup else-if while whipping, without changing the actor state.
    g.step(&InputFrame {
        attack: true,
        attack_pressed: true,
        ..Default::default()
    });
    assert!(g.player.attack_timer > 0);
    // Release before the next ordinary press; keep the whip in progress.
    g.step(&InputFrame {
        attack_released: true,
        ..Default::default()
    });
    assert!(g.player.attack_timer > 0);
    g.step(&InputFrame {
        down: true,
        attack: true,
        attack_pressed: true,
        ..Default::default()
    });
    assert!(g.player.has("Parachute"));
    for _ in 0..100 {
        g.step(&InputFrame::default());
        if g.world
            .entities
            .iter()
            .any(|e| e.alive && e.object == "oParachute")
        {
            break;
        }
    }
    assert!(!g.player.has("Parachute"));
    assert_eq!(g.player.data["parachute_open"], 1.0);
    assert!(
        g.world
            .entities
            .iter()
            .any(|e| e.alive && e.object == "oParachute")
    );

    let mut timed = g.clone();
    timed.player.stun = 20;
    timed.step(&InputFrame::default());
    assert!(timed.player.is_stunned());
    assert_eq!(timed.player.data["parachute_open"], 0.0);
    assert!(
        !timed
            .world
            .entities
            .iter()
            .any(|e| e.alive && e.object == "oParachute")
    );

    let p = g.player.pos;
    g.world.spawn("oYeti", Vec2::new(p.x - 8.0, p.y - 14.0));
    g.step(&InputFrame::default());
    assert!(g.player.is_stunned());
    assert_eq!(g.player.stun, 0, "source Yeti throw supplies no timer");
    g.step(&InputFrame::default());
    assert_eq!(g.player.data["parachute_open"], 0.0);
    assert!(
        !g.world
            .entities
            .iter()
            .any(|e| e.alive && e.object == "oParachute")
    );
    assert_eq!(
        g.world
            .entities
            .iter()
            .filter(|e| e.alive && e.object == "oParaUsed")
            .count(),
        1
    );
    let mut long_fall = false;
    for _ in 0..60 {
        g.step(&InputFrame::default());
        if g.player.data["fall_timer"] > 16.0 {
            long_fall = true;
            break;
        }
    }
    assert!(
        long_fall,
        "interrupted parachute no longer resets descending ticks"
    );
    assert_eq!(g.player.data["wall_hurt"], 0.0);
}
#[test]
fn moving_item_cuts_parachute_with_source_direction_condition() {
    let mut g = room();
    g.player.data.insert("parachute_open".into(), 1.0);
    let rock = g.world.spawn("oRock", Vec2::new(40.0, 28.0));
    g.world.entity_mut(rock).unwrap().vel.x = 1.0;
    // The rock touches the canopy's engine rectangle but is above the
    // opening frame's actual sprite mask, so it must not cut it.
    advance(&mut g);
    assert!(
        g.world
            .entities
            .iter()
            .any(|e| e.alive && e.object == "oParachute")
    );
    let item = g.world.entity_mut(rock).unwrap();
    item.pos.y = 36.0;
    item.vel.x = -1.0;
    advance(&mut g);
    assert!(
        g.world
            .entities
            .iter()
            .any(|e| e.alive && e.object == "oParachute")
    );
    g.world.entity_mut(rock).unwrap().vel.x = 1.0;
    advance(&mut g);
    assert!(
        !g.world
            .entities
            .iter()
            .any(|e| e.alive && e.object == "oParachute")
    );
    assert_eq!(g.player.data["parachute_open"], 0.0);
}
#[test]
fn integrated_sign_event_uses_player_sprite_mask_at_movement_edge() {
    let mut g = room();
    for x in 0..20 {
        g.world.set_tile(x, 3, "oBrick");
    }
    g.player.grounded = true;
    g.player.state = crate::PlayerState::Standing;
    let sign = g.world.spawn("oMsgSign", Vec2::new(46.0, 32.0));
    g.world
        .entity_mut(sign)
        .unwrap()
        .text
        .insert("message".into(), "SPRITE EDGE".into());
    g.step(&InputFrame::default());
    assert!(
        !g.events
            .contains(&GameEvent::Dialogue(crate::SourceMessage {
                first: "SPRITE EDGE".into(),
                second: "".into(),
                ticks: 200
            })),
        "first Collision uses Create scale +1 before the first Draw"
    );
    assert!(
        !g.player
            .bounds()
            .intersects(g.world.entity(sign).unwrap().sprite_bounds())
    );
    assert!(
        g.player
            .sprite_bounds()
            .intersects(g.world.entity(sign).unwrap().sprite_bounds())
    );
    // The first Draw persisted the right-facing scale. The following
    // Collision can now reach the same sign without moving either actor.
    g.step(&InputFrame::default());
    assert!(
        g.events
            .contains(&GameEvent::Dialogue(crate::SourceMessage {
                first: "SPRITE EDGE".into(),
                second: "".into(),
                ticks: 200
            }))
    );
}
#[test]
fn switching_signs_assigns_both_source_lines_on_every_collision() {
    let mut g = room();
    for (x, text) in [(32.0, "FIRST"), (80.0, "SECOND")] {
        let id = g.world.spawn("oMsgSign", Vec2::new(x, 32.0));
        g.world
            .entity_mut(id)
            .unwrap()
            .text
            .insert("message".into(), text.into());
    }
    advance(&mut g);
    assert_eq!(
        g.events,
        vec![GameEvent::Dialogue(crate::SourceMessage {
            first: "FIRST".into(),
            second: "".into(),
            ticks: 200
        })]
    );
    g.player.pos.x = 88.0;
    advance(&mut g);
    assert_eq!(
        g.events,
        vec![GameEvent::Dialogue(crate::SourceMessage {
            first: "SECOND".into(),
            second: "".into(),
            ticks: 200
        })]
    );
    g.player.pos.x = 40.0;
    advance(&mut g);
    assert_eq!(
        g.events,
        vec![GameEvent::Dialogue(crate::SourceMessage {
            first: "FIRST".into(),
            second: "".into(),
            ticks: 200
        })]
    );
}
#[test]
fn room_clock_quantizes_detritus_without_using_lifetime_tick() {
    let mut g = room();
    g.tick = 101;
    let id = g.world.spawn("oBone", Vec2::new(80.0, 80.0));
    let e = g.world.entity_mut(id).unwrap();
    e.data.insert("world_effect_initialized".into(), 1.0);
    e.data.insert("life".into(), 60.0);
    e.data.insert("gravity".into(), 0.0);
    // Non-tie reciprocal 1/.3 rounds to period 3, isolating room-clock phase.
    // The separate ties-even regressions cover .4, whose period is 2.
    e.vel = Vec2::new(0.3, 0.0);
    advance(&mut g); // source time 2, lifetime tick 102: no displacement
    assert_eq!(g.world.entity(id).unwrap().pos.x, 80.0);
    advance(&mut g); // source time 3, lifetime tick 103: one pixel
    assert_eq!(g.world.entity(id).unwrap().pos.x, 81.0);
    g.level_tick = 0;
    advance(&mut g); // another room restarts the phase at source time 2
    assert_eq!(g.world.entity(id).unwrap().pos.x, 81.0);
    advance(&mut g); // restarted source time 3, not unreset time 5
    assert_eq!(g.world.entity(id).unwrap().pos.x, 82.0);
}
#[test]
fn detritus_cap_preserves_oldest_instances_and_rejects_newest() {
    let mut g = room();
    let ids: Vec<_> = (0..33)
        .map(|_| g.spawn("oBone", Vec2::new(80.0, 80.0)))
        .collect();
    advance(&mut g);
    assert!(ids[..32].iter().all(|id| g.world.entity(*id).is_some()));
    assert!(g.world.entity(ids[32]).is_none());
}
#[test]
fn source_point_collision_sees_moving_solid_support_but_not_room_boundary() {
    let mut g = room();
    let support = g.world.spawn("oPushBlock", Vec2::new(80.0, 48.0));
    let ice = g.world.spawn("oIceBottom", Vec2::new(80.0, 64.0));
    advance(&mut g);
    assert!(g.world.entity(ice).is_some());
    g.world.entity_mut(support).unwrap().alive = false;
    advance(&mut g);
    assert!(g.world.entity(ice).is_none());
    let edge = g.world.spawn("oIceBottom", Vec2::new(80.0, 0.0));
    advance(&mut g);
    assert!(g.world.entity(edge).is_none());
}
#[test]
fn adjacent_frozen_metadata_does_not_suppress_explicit_occupant_release() {
    let mut g = room();
    let metadata = g.world.spawn("oTerrainMetadata", Vec2::new(72.0, 72.0));
    g.world
        .entity_mut(metadata)
        .unwrap()
        .data
        .insert("frozen_caveman".into(), 1.0);
    g.world.spawn("oFrozenCaveman", Vec2::new(80.0, 64.0));
    advance(&mut g);
    assert_eq!(
        g.world
            .entities
            .iter()
            .filter(|e| e.alive && e.object == "oCaveman")
            .count(),
        1
    );
}
#[test]
fn phase_effect_step_does_not_advance_or_expire_animation() {
    let mut g = room();
    let id = spawn_effect(&mut g, "oBurn", Vec2::new(80.0, 80.0));
    g.world.entity_mut(id).unwrap().animation = 8.8;
    step_instance(&mut g, id);
    let e = g.world.entity(id).unwrap();
    assert_eq!(e.animation, 8.8);
    assert!((e.pos.y - 79.9).abs() < 1e-9);
    animation_end(&mut g, id);
    assert!(g.world.entity(id).is_none());
}

#[test]
fn collect_expiry_belongs_to_alarm_not_age_or_animation_end() {
    let mut g = room();
    let id = g.world.spawn("oItemsGet", Vec2::new(80.0, 80.0));
    let e = g.world.entity_mut(id).unwrap();
    e.age = 500;
    e.animation = 1.9;
    step_instance(&mut g, id);
    animation_end(&mut g, id);
    assert!(g.world.entity(id).is_some());
    alarm(&mut g, id, 0);
    assert!(g.world.entity(id).is_none());
}

#[test]
fn source_backdrop_and_foreground_create_depths_are_applied_on_spawn() {
    let mut g = Game::shell(1, RulesPreset::Classic);
    let backdrop = g.spawn("oBackdrop", Vec2::new(80.0, 80.0));
    let foreground = g.spawn("oForeground", Vec2::new(96.0, 80.0));
    assert_eq!(
        g.world.entity(backdrop).unwrap().value("depth"),
        1_000_000_000.0
    );
    assert_eq!(g.world.entity(foreground).unwrap().value("depth"), 1.0);

    g.step(&crate::InputFrame::default());
    assert_eq!(
        g.world.entity(backdrop).unwrap().value("depth"),
        1_000_000_000.0
    );
    assert_eq!(g.world.entity(foreground).unwrap().value("depth"), 1.0);
}

#[test]
fn random_effect_create_precedes_overrides_and_does_not_repeat_in_step() {
    let mut g = room();
    let mut expected = g.rng.clone();
    expected.range(3);
    let id = spawn_effect(&mut g, "oBloodSpark", Vec2::new(80.0, 80.0));
    g.world.entity_mut(id).unwrap().vel.y = 2.0;
    step_instance(&mut g, id);
    assert_eq!(g.world.entity(id).unwrap().pos.y, 82.0);
    assert_eq!(g.rng.next_u64(), expected.next_u64());
}

#[test]
fn fixed_create_is_idempotent_after_caller_overrides() {
    let mut g = room();
    let id = g.world.spawn("oFlareSpark", Vec2::new(80.0, 80.0));
    let e = g.world.entity_mut(id).unwrap();
    e.vel.y = 3.0;
    e.set_image_speed(0.0);
    e.alarms[0] = 7;
    init_entity(e);
    assert_eq!(e.vel.y, 3.0);
    assert_eq!(e.image_speed(), 0.0);
    assert_eq!(e.alarms[0], 7);
}

#[test]
fn blood_alarm_flags_replace_age_approximations() {
    let mut g = room();
    let id = spawn_detritus(&mut g, "oBlood", Vec2::new(80.0, 80.0));
    assert_eq!(g.world.entity(id).unwrap().value("bounce"), 0.0);
    assert_eq!(g.world.entity(id).unwrap().value("collectible"), 0.0);
    alarm(&mut g, id, 1);
    assert_eq!(g.world.entity(id).unwrap().value("bounce"), 1.0);
    assert_eq!(g.world.entity(id).unwrap().value("invincible"), 0.0);
    alarm(&mut g, id, 2);
    assert_eq!(g.world.entity(id).unwrap().value("collectible"), 1.0);
    g.flags.insert("low_graphics".into());
    g.world.entity_mut(id).unwrap().alarms[0] = 0;
    alarm(&mut g, id, 0);
    assert_eq!(g.world.entity(id).unwrap().alarms[0], 0);
    assert!(!g.world.entities.iter().any(|e| e.object == "oBloodTrail"));
}

#[test]
fn graphics_setting_controls_classic_blood_trail_alarm_and_can_change_live() {
    for graphics_high in [true, false] {
        let mut g = room();
        g.set_graphics_high(graphics_high);
        let id = spawn_detritus(&mut g, "oBlood", Vec2::new(80.0, 80.0));
        g.world.entity_mut(id).unwrap().alarms[0] = 0;
        alarm(&mut g, id, 0);
        assert_eq!(
            g.world.entity(id).unwrap().alarms[0],
            if graphics_high { 4 } else { 0 }
        );
        assert_eq!(
            g.world
                .entities
                .iter()
                .filter(|e| e.object == "oBloodTrail")
                .count(),
            usize::from(graphics_high)
        );
    }
}
#[test]
fn fluid_with_reloads_live_parent_array_after_activation_rebuild() {
    use crate::dispatcher::Instance;
    for activate_neighbor in [false, true] {
        let mut g = room();
        g.flags.insert("custom".into());
        for x in [5, 10] {
            g.world.set_tile(x - 1, 5, "oBrick");
            g.world.set_tile(x + 1, 5, "oBrick");
            g.world.set_tile(x, 6, "oBrick");
        }
        let lava = g.world.spawn("oLava", Vec2::new(80.0, 80.0));
        let water = g.world.spawn("oWaterSwim", Vec2::new(160.0, 80.0));
        let actor = g.world.spawn("oHintHand", Vec2::new(88.0, 88.0));
        g.world.entity_mut(actor).unwrap().engine_active = !activate_neighbor;
        // Creation registered Lava then Water. A prior Draw sorted the
        // global list by depth, leaving the descendant array unchanged.
        g.dispatcher.active_order = vec![
            Instance::Entity(water),
            Instance::Entity(lava),
            Instance::Player,
        ];
        g.dispatcher.active_order.extend(
            g.world
                .tiles
                .iter()
                .enumerate()
                .filter(|(_, tile)| !tile.object.is_empty())
                .map(|(i, _)| Instance::Terrain(i)),
        );
        g.dispatcher.registration_order = vec![Instance::Entity(lava), Instance::Entity(water)];
        if activate_neighbor {
            g.dispatcher.inactive_order.push(Instance::Entity(actor));
        } else {
            g.dispatcher.active_order.push(Instance::Entity(actor));
        }
        g.world.fluid_dirty = true;
        fluid_tick(&mut g);
        assert_eq!(g.world.entity(lava).unwrap().sprite, "sLavaTop");
        assert_eq!(
            g.world.entity(water).unwrap().sprite,
            if activate_neighbor {
                "sWater"
            } else {
                "sWaterTop"
            }
        );
        assert_eq!(g.data["water_loop_safety"], 2.0);
        assert_eq!(g.data["water_counter"], 0.0);
    }
}

#[test]
fn detritus_move_reciprocal_rounding_uses_gml_nearest_even_vectors() {
    // Expected values come from independent binary64 calculations, not a
    // call to another production movement helper.
    for (velocity, tick, expected) in [
        (0.4_f64, 2_u64, 1),
        (0.4, 3, 0),
        (-0.4, 2, -1),
        (-0.4, 3, 0),
        (2.0 / 9.0, 4, 1),
        (2.0 / 9.0, 5, 0),
        (-2.0 / 9.0, 4, -1),
        (2.0 / 7.0, 4, 1),
        (2.0 / 11.0, 6, 1),
        (1.4, 2, 1),
        (1.4, 3, 2),
        (2.4, 2, 2),
        (2.4, 3, 3),
        (1.5, 2, 2),
        (0.0, 2, 0),
    ] {
        assert_eq!(
            displacement(velocity, tick),
            expected,
            "velocity={velocity:?}, tick={tick}",
        );
    }
}

#[test]
fn source_born_lava_flame_reaches_even_period_without_motion_overrides() {
    // scrSetupWalls enables top-lava spurts. Start at a legitimate elapsed
    // spurt timer, then let lava Step/Create and every particle Step run.
    // Canonical seed 10's six source-ordered raw draws are 1347758131,
    // 1409029376, 1187014913, 3891171590, 1117777183, 609983900.
    // rand(1,8) chooses Flame, then Create consumes three random calls;
    // grav=rand(1,6)*.1=.2 and the producer launch=-rand(1,4)=-1.
    // No particle velocity, gravity, timer or state is written by the test.
    for rules in [RulesPreset::Classic, RulesPreset::Assisted] {
        let mut game = room();
        game.rules = rules;
        game.rng = crate::Rng::new(10);
        let lava = configured_lava(&mut game, Vec2::new(80.0, 96.0), false);
        game.world
            .entity_mut(lava)
            .unwrap()
            .data
            .insert("spurt_counter".into(), 0.0);
        game.step(&InputFrame::default());
        let flame = game
            .world
            .entities
            .iter()
            .find(|e| e.object == "oFlame")
            .unwrap();
        let id = flame.id;
        assert_eq!(flame.pos, Vec2::new(88.0, 92.0));
        assert_eq!(flame.vel.y, -1.0);
        assert_eq!(flame.value("gravity"), 0.2);
        assert_eq!(flame.value("life"), 60.0);
        for y in [91.0, 90.0, 90.0, 89.0, 89.0, 89.0, 89.0] {
            game.step(&InputFrame::default());
            assert_eq!(game.world.entity(id).unwrap().pos.y, y);
        }
        let flame = game.world.entity(id).unwrap();
        assert_eq!(flame.vel.y.to_bits(), 0x3fd9_9999_9999_9999);
        assert_eq!(1.0 / flame.vel.y, 2.5);
        game.step(&InputFrame::default());
        assert_eq!(game.engine_time(), 10);
        assert_eq!(game.world.entity(id).unwrap().pos.y, 90.0);
        assert_eq!(game.world.entity(id).unwrap().value("life"), 52.0);
        assert_eq!(game.player.health, 4.0);
    }
}

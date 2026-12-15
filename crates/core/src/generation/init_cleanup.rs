//! scrInitLevel's post-SetupWalls treasure cleanup, before water propagation.
use crate::{Entity, GenerationRevision, TILE_SIZE, World, catalog};

pub(super) fn cleanup(world: &mut World, revision: GenerationRevision) {
    if revision != GenerationRevision::SourceClassicV2 {
        return;
    }
    let doomed: Vec<_> = world
        .active_family_entities("oTreasure", None)
        .filter(|treasure| world.point_family_active(treasure.pos, "oSolid"))
        .filter(|treasure| first_solid_is_invincible(world, treasure))
        .map(|treasure| treasure.id)
        .collect();
    // No oTreasure descendant or ancestor defines a Destroy callback.
    for id in doomed {
        world.entity_mut(id).unwrap().alive = false;
    }
}

// Classic's instance_place uses the first overlapping mask in birth order.
// Stored terrain wins creation-serial ties with dynamic instances.
fn first_solid_is_invincible(world: &World, treasure: &Entity) -> bool {
    let mask = treasure.collision_mask();
    let tiles = world.tiles.iter().enumerate().filter_map(|(index, tile)| {
        if !tile.engine_active
            || !catalog::is_a(&tile.object, "oSolid")
            || !mask.intersects_mask(&world.tile_mask_at_index(index))
        {
            return None;
        }
        let x = (index % world.width) as i32;
        let y = (index / world.width) as i32;
        let invincible = world.live_named("oTerrainMetadata").any(|metadata| {
            (metadata.pos.x / TILE_SIZE).floor() as i32 == x
                && (metadata.pos.y / TILE_SIZE).floor() as i32 == y
                && metadata.value("invincible") != 0.0
        });
        Some((tile.creation_serial, invincible))
    });
    let actors = world
        .active_family_entities("oSolid", None)
        .filter(|solid| mask.intersects_mask(&solid.collision_mask()))
        .map(|solid| (solid.creation_serial, solid.value("invincible") != 0.0));
    tiles
        .chain(actors)
        .min_by_key(|&(serial, _)| serial)
        .is_some_and(|(_, invincible)| invincible)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Area, Rng, Vec2};

    #[test]
    fn exit_support_create_gem_is_removed_only_for_source_classic() {
        let mut witnessed = 0;
        for seed in 0..512 {
            let mut world = World::new(14, 12, Area::Jungle, 5);
            let mut rng = Rng::new(seed);
            // Actual room '9' producer creates the exit's invincible support.
            super::super::tiles::stamp_historical_at(&mut world, &mut rng, "9", 3, 3, false, "");
            super::super::terrain::create_generated_with_context(
                &mut world,
                &mut rng,
                super::super::GenerationContext::default(),
            );
            let ids: Vec<_> = world
                .entities
                .iter()
                .filter(|e| {
                    e.alive
                        && crate::catalog::is_a(&e.object, "oTreasure")
                        && e.pos == Vec2::new(56., 72.)
                })
                .map(|e| e.id)
                .collect();
            if ids.is_empty() {
                continue;
            }
            witnessed += ids.len();
            let mut historical = world.clone();
            cleanup(&mut historical, GenerationRevision::HistoricalV1);
            assert!(ids.iter().all(|id| historical.entity(*id).unwrap().alive));
            let state = rng.state_bits();
            cleanup(&mut world, GenerationRevision::SourceClassicV2);
            assert!(
                ids.iter()
                    .all(|id| !world.stored_entity(*id).unwrap().alive)
            );
            assert_eq!(rng.state_bits(), state);
        }
        assert!(
            witnessed > 0,
            "fixed actual producer sweep must birth a gem"
        );
    }

    #[test]
    fn first_solid_controls_invincibility_and_entities_keep_birth_order() {
        for first_invincible in [false, true] {
            let mut world = World::new(8, 8, Area::Jungle, 5);
            let first = world.spawn("oLush", Vec2::new(32., 32.));
            world
                .entity_mut(first)
                .unwrap()
                .data
                .insert("invincible".into(), if first_invincible { 1. } else { 0. });
            let second = world.spawn("oLush", Vec2::new(32., 32.));
            world
                .entity_mut(second)
                .unwrap()
                .data
                .insert("invincible".into(), if !first_invincible { 1. } else { 0. });
            let treasure = world.spawn("oRubyBig", Vec2::new(40., 40.));
            world.entities.reverse();
            cleanup(&mut world, GenerationRevision::SourceClassicV2);
            assert_eq!(
                world.stored_entity(treasure).unwrap().alive,
                !first_invincible
            );
        }
    }

    #[test]
    fn cleanup_collision_queries_ignore_inactive_treasure_and_solid_members() {
        for dynamic in [false, true] {
            for active in [false, true] {
                let mut world = World::new(8, 8, Area::Jungle, 5);
                if dynamic {
                    let solid = world.spawn("oLush", Vec2::new(32., 32.));
                    let entity = world.entity_mut(solid).unwrap();
                    entity.engine_active = active;
                    entity.data.insert("invincible".into(), 1.);
                } else {
                    world.set_tile(2, 2, "oBlock");
                    world.tiles[2 * world.width + 2].engine_active = active;
                    let metadata = world.spawn("oTerrainMetadata", Vec2::new(40., 40.));
                    world
                        .entity_mut(metadata)
                        .unwrap()
                        .data
                        .insert("invincible".into(), 1.);
                }
                let treasure = world.spawn("oRubyBig", Vec2::new(32., 32.));

                cleanup(&mut world, GenerationRevision::SourceClassicV2);

                assert_eq!(
                    world
                        .stored_entity(treasure)
                        .is_some_and(|entity| entity.alive),
                    !active,
                    "dynamic={dynamic}, solid active={active}"
                );
            }
        }

        let mut world = World::new(8, 8, Area::Jungle, 5);
        let solid = world.spawn("oLush", Vec2::new(32., 32.));
        world
            .entity_mut(solid)
            .unwrap()
            .data
            .insert("invincible".into(), 1.);
        let treasure = world.spawn("oRubyBig", Vec2::new(32., 32.));
        world.entity_mut(treasure).unwrap().engine_active = false;

        cleanup(&mut world, GenerationRevision::SourceClassicV2);

        assert!(world.stored_entity(treasure).unwrap().alive);
    }

    #[test]
    fn cleanup_requires_origin_point_and_treasure_family() {
        let mut world = World::new(8, 8, Area::Jungle, 5);
        let solid = world.spawn("oLush", Vec2::new(32., 32.));
        world
            .entity_mut(solid)
            .unwrap()
            .data
            .insert("invincible".into(), 1.);
        let overlapping = world.spawn("oRubyBig", Vec2::new(30., 40.));
        let item = world.spawn("oBombBag", Vec2::new(40., 40.));
        let outside = world.spawn("oRubyBig", Vec2::new(80., 80.));
        assert!(
            world
                .entity(overlapping)
                .unwrap()
                .event_intersects(world.entity(solid).unwrap())
        );
        cleanup(&mut world, GenerationRevision::SourceClassicV2);
        for id in [overlapping, item, outside] {
            assert!(world.entity(id).unwrap().alive);
        }
    }
}

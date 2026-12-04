//! Water-family surface updates and lava Create and Step.
use crate::{Entity, Game, Rect, Vec2, catalog, dispatcher};

use super::{initialize_detritus, point_family, spawn_runtime_object};

#[derive(Clone, Copy)]
struct FluidCell {
    entity_id: Option<u64>,
    origin: Vec2,
}

impl FluidCell {
    fn capture(game: &Game, instance: dispatcher::Instance) -> Self {
        let entity_id = match instance {
            dispatcher::Instance::Entity(id) => Some(id),
            _ => None,
        };
        Self {
            entity_id,
            origin: instance.position(game),
        }
    }

    fn tile_coordinates(self) -> (i32, i32) {
        ((self.origin.x / 16.0) as i32, (self.origin.y / 16.0) as i32)
    }

    fn bounds(self, game: &Game) -> Rect {
        self.entity_id
            .and_then(|id| game.world.entity(id).map(Entity::sprite_bounds))
            .unwrap_or_else(|| {
                let (x, y) = self.tile_coordinates();
                game.world.tile_bounds(x, y)
            })
    }

    fn overlapping_surface(self, game: &Game, probe: Rect) -> Option<bool> {
        if let Some(id) = self.entity_id {
            let neighbor = game.world.entity(id)?;
            return neighbor
                .sprite_bounds()
                .intersects(probe)
                .then(|| is_surface_sprite(&neighbor.sprite));
        }

        let (x, y) = self.tile_coordinates();
        if !game
            .world
            .tile(x, y)
            .is_some_and(|tile| catalog::is_a(&tile.object, "oWater"))
            || !game.world.tile_bounds(x, y).intersects(probe)
        {
            return None;
        }
        let sprite = terrain_metadata(game, f64::from(x), f64::from(y))
            .and_then(|entity| entity.text.get("terrain_sprite"));
        Some(sprite.is_some_and(|sprite| is_surface_sprite(sprite)))
    }

    fn show_surface(self, game: &mut Game, lava: bool) {
        let sprite = if lava { "sLavaTop" } else { "sWaterTop" };
        if let Some(id) = self.entity_id {
            game.world.entity_mut(id).unwrap().sprite = sprite.into();
            return;
        }

        let origin = self.origin;
        let metadata = terrain_metadata(game, origin.x / 16.0, origin.y / 16.0)
            .map(|entity| entity.id)
            .unwrap_or_else(|| {
                let id = game.world.spawn(
                    "oTerrainMetadata",
                    Vec2::new(origin.x + 8.0, origin.y + 8.0),
                );
                game.world.entity_mut(id).unwrap().sprite.clear();
                id
            });
        game.world
            .entity_mut(metadata)
            .unwrap()
            .text
            .insert("terrain_sprite".into(), sprite.into());
    }

    fn drain(self, game: &mut Game, lava: bool) {
        let origin = self.origin;
        if let Some(id) = self.entity_id {
            game.world.entity_mut(id).unwrap().alive = false;
        } else {
            game.world
                .set_tile((origin.x / 16.0) as usize, (origin.y / 16.0) as usize, "");
        }
        let drip = if lava { "oLavaDrip" } else { "oDrip" };
        for _ in 0..3 {
            let position = Vec2::new(
                origin.x + f64::from(game.rng.range(17)),
                origin.y + f64::from(game.rng.range(17)),
            );
            spawn_runtime_object(game, drip, position);
        }
        if lava && game.rng.chance(1, 6) {
            let id =
                spawn_runtime_object(game, "oFlame", Vec2::new(origin.x + 8.0, origin.y + 8.0));
            let mut flame = game.world.entity(id).unwrap().clone();
            initialize_detritus(game, &mut flame);
            flame.vel.y = 4.0;
            let index = game
                .world
                .entities
                .iter()
                .position(|entity| entity.id == id)
                .unwrap();
            game.world.entities[index] = flame;
        }
    }
}

fn terrain_metadata(game: &Game, x: f64, y: f64) -> Option<&Entity> {
    game.world.entities.iter().find(|entity| {
        entity.alive
            && entity.object == "oTerrainMetadata"
            && (entity.pos.x / 16.0).floor() == x
            && (entity.pos.y / 16.0).floor() == y
    })
}

fn is_surface_sprite(sprite: &str) -> bool {
    matches!(sprite, "sWaterTop" | "sLavaTop")
}

fn is_fluid_gap(game: &Game, point: Vec2) -> bool {
    !point_family(game, point, "oSolid") && !point_family(game, point, "oWater")
}

fn active_cells(game: &Game) -> Vec<FluidCell> {
    dispatcher::descendant_instances(game, "oWater")
        .into_iter()
        .filter(|instance| dispatcher::is_active(game, *instance))
        // instance_destroy removes a cell from later source instance_place
        // queries immediately, even though storage is retired at step end.
        .filter(|instance| match instance {
            dispatcher::Instance::Entity(id) => {
                game.world.entity(*id).is_some_and(|entity| entity.alive)
            }
            _ => true,
        })
        .map(|instance| FluidCell::capture(game, instance))
        .collect()
}

fn surface_and_drain(game: &mut Game, cell: FluidCell, lava: bool) -> bool {
    let origin = cell.origin;
    dispatcher::activate_region(
        game,
        Rect::new(origin.x - 16.0, origin.y - 16.0, 48.0, 48.0),
    );
    let neighbors = active_cells(game);
    if is_fluid_gap(game, Vec2::new(origin.x, origin.y - 16.0)) {
        cell.show_surface(game, lava);
    }
    for dx in [-16.0, 16.0] {
        let mask = cell.bounds(game);
        let probe = Rect::new(mask.x + dx, mask.y, mask.w, mask.h);
        // instance_place returns the first overlap, even when a later cell
        // has a surface sprite and the first one does not.
        let has_surface = neighbors
            .iter()
            .find_map(|neighbor| neighbor.overlapping_surface(game, probe))
            .unwrap_or(false);
        if has_surface {
            cell.show_surface(game, lava);
        }
    }

    let drains = [
        Vec2::new(origin.x - 16.0, origin.y),
        Vec2::new(origin.x + 16.0, origin.y),
        Vec2::new(origin.x, origin.y + 16.0),
    ]
    .into_iter()
    .any(|point| is_fluid_gap(game, point));
    if drains {
        cell.drain(game, lava);
    }
    drains
}

/// oGame318 fluid pass runs before Player319 and Level553 activation.
/// Destroying a solid requests this pass; a quiet contained pool stays intact.
pub(crate) fn fluid_tick(game: &mut Game) {
    if !game.world.fluid_dirty {
        game.data.insert("water_loop_safety".into(), 0.0);
        return;
    }
    if game.world.area == crate::Area::Boss && !game.flags.contains("custom") {
        game.world.fluid_dirty = false;
        game.data.insert("water_counter".into(), 0.0);
        return;
    }
    // Canonical with(object) snapshots its count, but rereads the live
    // descendant array at each index. Region activation can rebuild that array.
    let count = dispatcher::descendant_instances(game, "oWater").len();
    let mut drained = 0;
    for cursor in 0..count {
        let Some(instance) = dispatcher::descendant_instances(game, "oWater")
            .get(cursor)
            .copied()
        else {
            continue;
        };
        if !dispatcher::is_active(game, instance) {
            continue;
        }
        let object = instance.object(game);
        if !catalog::is_a(object, "oWater") {
            continue;
        }
        let lava = object == "oLava";
        let cell = FluidCell::capture(game, instance);
        if (!game.is_load_level() && cell.origin.y >= 512.0)
            || cell
                .entity_id
                .is_some_and(|id| game.world.entity(id).is_none())
        {
            continue;
        }

        drained += i32::from(surface_and_drain(game, cell, lava));
        let safety = game.data.entry("water_loop_safety".into()).or_default();
        *safety += 1.0;
        if *safety > 100_000.0 {
            game.world.fluid_dirty = false;
        }
    }
    game.data.insert("water_counter".into(), f64::from(drained));
    if drained == 0 {
        game.world.fluid_dirty = false;
    }
}

pub(super) fn initialize_lava(game: &mut Game, e: &mut Entity) {
    if e.value("lava_initialized") == 0.0 {
        let time = e
            .data
            .get("spurt_time")
            .copied()
            .unwrap_or_else(|| f64::from(100 + game.rng.range(201)));
        e.data.entry("spurt_time".into()).or_insert(time);
        e.data.entry("spurt_counter".into()).or_insert(time);
        e.data.entry("spurt".into()).or_insert(0.0);
        if game.generation_revision == crate::GenerationRevision::SourceClassicV2 {
            e.text.insert("type".into(), "Lava".into());
            // rand.gml stores the requested range width on its receiver.
            e.data.insert("randNum".into(), 201.0);
            e.set_image_speed(0.4);
        }
        e.data.insert("lava_initialized".into(), 1.0);
    }
}

/// Authored cinematic rooms bypass ordinary instance creation. Preserve the
/// source `oLava.Create` fields and shared RNG draw for those room instances.
pub(crate) fn initialize_source_lava_create(game: &mut Game, id: u64) {
    if game.generation_revision != crate::GenerationRevision::SourceClassicV2 {
        return;
    }
    let Some(index) = game
        .world
        .entities
        .iter()
        .position(|entity| entity.id == id && entity.object == "oLava")
    else {
        return;
    };
    let mut lava = game.world.entities[index].clone();
    initialize_lava(game, &mut lava);
    game.world.entities[index] = lava;
}

pub(super) fn lava(game: &mut Game, e: &mut Entity, terrain: bool) {
    initialize_lava(game, e);
    let origin = if terrain {
        Vec2::new(e.pos.x - 8.0, e.pos.y - 8.0)
    } else {
        e.pos
    };
    let dist = if game.is_level() {
        (origin.x - game.player.pos.x).hypot(origin.y - game.player.pos.y)
    } else {
        0.0
    };
    if e.value("spurt") == 0.0 || dist >= 240.0 {
        return;
    }
    if e.value("spurt_counter") > 0.0 {
        let counter = e.value("spurt_counter") - 1.0;
        e.data.insert("spurt_counter".into(), counter);
        return;
    }
    e.data.insert("spurt_counter".into(), e.value("spurt_time"));
    let object = if game.rng.chance(1, 8) {
        "oMagma"
    } else {
        "oFlame"
    };
    let id = game
        .world
        .spawn(object, Vec2::new(origin.x + 8.0, origin.y - 4.0));
    let mut particle = game.world.entity(id).unwrap().clone();
    // Source Create runs before the caller overrides yVel. Initialize here so
    // the first particle tick cannot replace the lava's deliberate launch.
    initialize_detritus(game, &mut particle);
    if object == "oMagma" {
        crate::enemies::init_entity(&mut particle);
        particle.data.insert("started".into(), 1.0);
        for (key, value) in [
            ("collision_left", -8.0),
            ("collision_top", -8.0),
            ("collision_right", 8.0),
            ("collision_bottom", 8.0),
        ] {
            particle.data.insert(key.into(), value);
        }
    }
    particle.vel.y = -f64::from(1 + game.rng.range(4));
    let index = game
        .world
        .entities
        .iter()
        .position(|entity| entity.id == id)
        .unwrap();
    game.world.entities[index] = particle;
}

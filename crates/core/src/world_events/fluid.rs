//! Water-family surface updates and lava Create and Step.
use crate::{Entity, Game, GenerationRevision, Rect, Rng, Vec2, catalog, dispatcher};

use super::{initialize_detritus, point_family, spawn_runtime_object};

#[derive(Clone, Copy)]
struct FluidCell {
    entity_id: Option<u64>,
    origin: Vec2,
}

impl FluidCell {
    fn active(game: &Game, instance: dispatcher::Instance) -> Option<Self> {
        if !dispatcher::is_active(game, instance) {
            return None;
        }
        // Destroyed actors leave instance_place immediately, even when their
        // storage survives until the end of the step.
        let entity_id = match instance {
            dispatcher::Instance::Entity(id) => Some(game.world.entity(id)?.id),
            _ => None,
        };
        Some(Self {
            entity_id,
            origin: instance.position(game),
        })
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
        let existing =
            terrain_metadata(game, origin.x / 16.0, origin.y / 16.0).map(|entity| entity.id);
        let metadata = match existing {
            Some(id) => game.world.entity_mut(id).unwrap(),
            None => game
                .world
                .spawn_hidden_terrain_metadata(Vec2::new(origin.x + 8.0, origin.y + 8.0)),
        };
        metadata.text.insert("terrain_sprite".into(), sprite.into());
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
            game.world.replace_stored_entity(id, flame);
        }
    }
}

fn terrain_metadata(game: &Game, x: f64, y: f64) -> Option<&Entity> {
    game.world
        .live_named("oTerrainMetadata")
        .find(|entity| (entity.pos.x / 16.0).floor() == x && (entity.pos.y / 16.0).floor() == y)
}

fn is_surface_sprite(sprite: &str) -> bool {
    matches!(sprite, "sWaterTop" | "sLavaTop")
}

fn is_fluid_gap(game: &Game, point: Vec2) -> bool {
    !point_family(game, point, "oSolid") && !point_family(game, point, "oWater")
}

fn surface_and_drain(game: &mut Game, cell: FluidCell, lava: bool) -> bool {
    let origin = cell.origin;
    dispatcher::activate_region(
        game,
        Rect::new(origin.x - 16.0, origin.y - 16.0, 48.0, 48.0),
    );
    let neighbors: Vec<_> = dispatcher::descendant_instances(game, "oWater")
        .into_iter()
        .filter_map(|instance| FluidCell::active(game, instance))
        .collect();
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
        let Some(&instance) = dispatcher::descendant_instances(game, "oWater").get(cursor) else {
            continue;
        };
        let Some(cell) = FluidCell::active(game, instance) else {
            continue;
        };
        let object = instance.object(game);
        if !catalog::is_a(object, "oWater") || (!game.is_load_level() && cell.origin.y >= 512.0) {
            continue;
        }
        let lava = object == "oLava";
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

pub(super) fn initialize_lava(e: &mut Entity, rng: &mut Rng, revision: GenerationRevision) {
    if e.value("lava_initialized") != 0.0 {
        return;
    }
    let time = *e
        .data
        .entry("spurt_time".into())
        .or_insert_with(|| f64::from(100 + rng.range(201)));
    e.data.entry("spurt_counter".into()).or_insert(time);
    e.data.entry("spurt".into()).or_insert(0.0);
    if revision == GenerationRevision::SourceClassicV2 {
        e.text.insert("type".into(), "Lava".into());
        // rand.gml stores the requested range width on its receiver.
        e.data.insert("randNum".into(), 201.0);
        e.set_image_speed(0.4);
    }
    e.data.insert("lava_initialized".into(), 1.0);
}

/// Authored cinematic rooms bypass ordinary instance creation. Preserve the
/// source `oLava.Create` fields and shared RNG draw for those room instances.
pub(crate) fn initialize_source_lava_create(game: &mut Game, id: u64) {
    if game.generation_revision == GenerationRevision::SourceClassicV2
        && let Some(lava) = game
            .world
            .entities
            .iter_mut()
            .find(|entity| entity.id == id && entity.object == "oLava")
    {
        initialize_lava(lava, &mut game.rng, game.generation_revision);
    }
}

pub(super) fn lava(game: &mut Game, e: &mut Entity) {
    initialize_lava(e, &mut game.rng, game.generation_revision);
    let origin = super::terrain_origin(e);
    let dist = if game.is_level() {
        origin.distance(game.player.pos)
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
        particle.set_movement_bounds([-8.0, -8.0, 8.0, 8.0]);
    }
    particle.vel.y = -f64::from(1 + game.rng.range(4));
    game.world.replace_stored_entity(id, particle);
}

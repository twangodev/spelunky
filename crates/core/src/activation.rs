//! Room-controller activation from Classic's `oLevel` Step event.
//!
//! Deactivated instances do not participate in alarms, steps, or collision
//! queries. Temporarily removing them enforces that rule across every system.
use crate::{Area, Entity, Game, Rect, Tile, Vec2, World, catalog};
use rustc_hash::FxHashMap;

pub(crate) const ALWAYS_ACTIVE: [&str; 11] = [
    "oCharacter",
    "oRope",
    "oRopeThrow",
    "oRopeTop",
    "oGame",
    "oGlobals",
    "oScreen",
    "oGamepad",
    "oExplosion",
    "oGhost",
    "oFinalBoss",
];

pub(crate) const ACTOR_REGIONS: [(&str, Rect); 2] = [
    ("oBoulder", Rect::new(-32.0, -32.0, 64.0, 64.0)),
    ("oOlmec", Rect::new(-16.0, -16.0, 96.0, 96.0)),
];

pub(crate) fn view_region(game: &Game) -> Rect {
    let view = game.simulation_view_rect();
    Rect::new(view.x - 96.0, view.y - 96.0, view.w + 192.0, view.h + 192.0)
}

pub(crate) fn player_region(position: Vec2) -> Rect {
    // Classic passes x+16 and y+16 as width and height.
    let Vec2 { x, y } = position;
    Rect::new(x - 16.0, y - 16.0, x + 16.0, y + 16.0)
}

pub(crate) fn actor_region(game: &Game, object: &str, area: Rect) -> Option<Rect> {
    let actor = game
        .world
        .entities
        .iter()
        .find(|e| e.alive && catalog::is_a(&e.object, object))?;
    Some(Rect::new(
        actor.pos.x + area.x,
        actor.pos.y + area.y,
        area.w,
        area.h,
    ))
}

/// Activation regions for the current source room controller. Authored hub
/// rooms have no oLevel, so their instances remain active.
#[derive(Debug, Clone)]
pub struct Regions {
    enabled: bool,
    rectangles: Vec<Rect>,
    stash_id: Option<u64>,
}

impl Regions {
    pub fn for_game(game: &Game) -> Self {
        let mut rectangles = vec![view_region(game), player_region(game.player.pos)];
        rectangles.extend(
            ACTOR_REGIONS
                .into_iter()
                .filter_map(|(object, area)| actor_region(game, object, area)),
        );
        Self {
            enabled: !game.flags.contains("hub"),
            rectangles,
            stash_id: game
                .player
                .data
                .get("stash_id")
                .copied()
                .filter(|id| id.is_finite() && *id > 0.0)
                .map(|id| id as u64),
        }
    }

    pub fn bounds_active(&self, bounds: Rect) -> bool {
        !self.enabled
            || self
                .rectangles
                .iter()
                .any(|region| source_region_overlaps_bbox(*region, bounds))
    }

    /// Sprite-less instances use their origin as a point bbox. The GM8 region
    /// functions include both endpoints of the region rectangle.
    pub fn point_active(&self, point: Vec2) -> bool {
        !self.enabled
            || self
                .rectangles
                .iter()
                .any(|&region| region.is_valid() && region_contains_point(region, point))
    }

    fn instance_active(&self, bounds: Rect, origin: Vec2) -> bool {
        if bounds.is_valid() {
            self.bounds_active(bounds)
        } else {
            self.point_active(origin)
        }
    }

    pub fn entity_active(&self, entity: &Entity) -> bool {
        // Inventory cycling represents Classic's pickupItemType value with a
        // hidden, held entity. Keep only the currently referenced bookkeeping
        // instance available to restore/carry logic; its held state and hidden
        // position already exclude it from physics, rendering and interactions.
        (self.stash_id == Some(entity.id) && entity.held && entity.value("stashed") > 0.0)
            || catalog::is_any_a(&entity.object, &ALWAYS_ACTIVE)
            || ACTOR_REGIONS
                .iter()
                .any(|(object, _)| catalog::is_a(&entity.object, object))
            || self.instance_active(entity.collision_point_bounds(), entity.pos)
    }
}

pub(crate) fn region_contains_point(region: Rect, point: Vec2) -> bool {
    point.x >= region.x
        && point.x <= region.x + region.w
        && point.y >= region.y
        && point.y <= region.y + region.h
}

/// GM8's instance region helpers compare integer cached bbox coordinates to
/// `left`, `top`, `left + width`, and `top + height`, treating equality as an
/// overlap. `Rect` stores a cached pixel bbox as a half-open extent, so convert
/// its far edge back to the source's inclusive bbox coordinate before testing.
pub(crate) fn source_region_overlaps_bbox(region: Rect, bounds: Rect) -> bool {
    if !region.is_valid() || !bounds.is_valid() {
        return false;
    }
    let region_right = region.x + region.w;
    let region_bottom = region.y + region.h;
    let bounds_right = bounds.x + bounds.w - 1.0;
    let bounds_bottom = bounds.y + bounds.h - 1.0;
    bounds.x <= region_right
        && bounds_right >= region.x
        && bounds.y <= region_bottom
        && bounds_bottom >= region.y
}

/// Instances withheld during one authoritative step. Pass this token to
/// [`finish`] before rendering or serializing the world.
#[must_use = "inactive instances must be restored with activation::finish"]
pub struct FrozenEntities {
    entities: Vec<Entity>,
    tiles: Vec<(usize, Tile)>,
    original_order: Vec<u64>,
    level_tick: u64,
    room: (String, usize, usize, Area, u32),
}

fn metadata_tile(entity: &Entity, width: usize, height: usize) -> Option<usize> {
    if entity.object != "oTerrainMetadata" || !entity.pos.x.is_finite() || !entity.pos.y.is_finite()
    {
        return None;
    }
    let x = (entity.pos.x / 16.0).floor();
    let y = (entity.pos.y / 16.0).floor();
    (x >= 0.0 && y >= 0.0 && x < width as f64 && y < height as f64)
        .then(|| y as usize * width + x as usize)
}

pub(crate) fn terrain_bounds(
    world: &World,
    cell: impl Fn(&Entity) -> Option<usize>,
) -> impl Iterator<Item = (&Tile, Rect, Vec2)> {
    let mut overrides = vec![None; world.tiles.len()];
    for entity in &world.entities {
        if entity.alive
            && let Some(index) = cell(entity)
            && let Some(sprite) = entity.text.get("terrain_sprite")
            && overrides[index].is_none()
        {
            overrides[index] = Some((sprite.as_str(), entity.animation));
        }
    }
    world.tiles.iter().enumerate().map(move |(index, tile)| {
        let origin = world.tile_origin(index);
        let (sprite, frame) = match overrides[index] {
            Some(pair) => pair,
            None if tile.object.is_empty() => {
                return (tile, Rect::new(origin.x, origin.y, 0.0, 0.0), origin);
            }
            None => (catalog::sprite(&tile.object).unwrap_or(""), 0.0),
        };
        let unit = Vec2::new(1.0, 1.0);
        let bounds =
            catalog::unit_unrotated_point_bounds(&tile.object, sprite, origin, frame, unit)
                .unwrap_or_else(|| {
                    catalog::instance_mask(&tile.object, sprite, origin, frame, unit, 0.0)
                        .point_bounds()
                });
        (tile, bounds, origin)
    })
}

/// Called before instance initialization, age, alarms and all simulation phases.
pub fn begin(game: &mut Game) -> FrozenEntities {
    let regions = Regions::for_game(game);
    let mut frozen = FrozenEntities {
        entities: Vec::new(),
        tiles: Vec::new(),
        original_order: game.world.entities.iter().map(|entity| entity.id).collect(),
        level_tick: game.level_tick,
        room: (
            game.world.name.clone(),
            game.world.width,
            game.world.height,
            game.world.area,
            game.world.level,
        ),
    };
    if !regions.enabled {
        return frozen;
    }

    let world = &mut game.world;
    let cell = |e: &Entity| metadata_tile(e, world.width, world.height);
    let terrain_active: Vec<_> = terrain_bounds(world, cell)
        .map(|(tile, bounds, origin)| {
            (!tile.object.is_empty()).then(|| regions.instance_active(bounds, origin))
        })
        .collect();
    for (index, &active) in terrain_active.iter().enumerate() {
        if active == Some(false) {
            frozen
                .tiles
                .push((index, std::mem::take(&mut world.tiles[index])));
        }
    }
    frozen
        .entities
        .extend(world.entities.extract_if(.., |entity| {
            // Terrain metadata follows the tile's mask across the activation boundary.
            !cell(entity)
                .and_then(|index| terrain_active[index])
                .unwrap_or_else(|| regions.entity_active(entity))
        }));
    frozen
}

#[cfg(test)]
mod source_activation_bbox_tests {
    use super::*;
    use crate::RulesPreset;

    #[test]
    fn rounded_cached_mask_touching_region_edge_remains_active() {
        let mut game = Game::shell(42, RulesPreset::Classic);
        game.camera = Vec2::new(0.0, 17.0);
        game.player.pos = Vec2::new(128.0, 128.0);
        let id = game.world.spawn("oPushBlock", Vec2::new(160.0, 352.55));
        let block = game.world.entity(id).unwrap();

        assert_eq!(block.sprite_bounds().y, 352.55);
        assert_eq!(block.collision_mask().point_bounds().y, 353.0);
        assert!(Regions::for_game(&game).entity_active(block));

        let frozen = begin(&mut game);
        assert!(game.world.entity(id).is_some());
        assert!(!frozen.entities.iter().any(|entity| entity.id == id));
    }

    #[test]
    fn sprite_less_origin_region_edges_are_inclusive() {
        let mut game = Game::shell(42, RulesPreset::Classic);
        game.camera = Vec2::new(0.0, 0.0);
        game.player.pos = Vec2::new(128.0, 128.0);
        let regions = Regions::for_game(&game);

        assert!(regions.point_active(Vec2::new(416.0, 336.0)));
        assert!(!regions.point_active(Vec2::new(417.0, 336.0)));
        assert!(!regions.point_active(Vec2::new(416.0, 337.0)));
        assert!(!regions.point_active(Vec2::new(-97.0, 0.0)));
        assert!(regions.point_active(Vec2::new(-96.0, 0.0)));
    }
}

/// Restore inactive instances without advancing any of their state. Surviving
/// original instances retain creation order, followed by this frame's spawns.
/// A room transition resets level_tick and discards the old room's token.
pub fn finish(game: &mut Game, frozen: FrozenEntities) {
    let world = &mut game.world;
    let (name, width, height, area, level) = frozen.room;
    if game.level_tick != frozen.level_tick.wrapping_add(1)
        || world.name != name
        || world.width != width
        || world.height != height
        || world.area != area
        || world.level != level
    {
        return;
    }
    for (index, tile) in frozen.tiles {
        world.tiles[index] = tile;
    }
    world.entities.extend(frozen.entities);
    restore_entity_order(&mut world.entities, &frozen.original_order);
}

pub(crate) fn restore_entity_order(entities: &mut [Entity], order: &[u64]) {
    let mut ranks = FxHashMap::with_capacity_and_hasher(order.len(), Default::default());
    for (rank, &id) in order.iter().enumerate() {
        ranks.insert(id, rank);
    }
    entities.sort_by_key(|entity| ranks.get(&entity.id).copied().unwrap_or(usize::MAX));
}

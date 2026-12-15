//! Geometry and Create callbacks for exported Classic rooms.

use super::{HubKind, scores};
use crate::dispatcher::{Instance, run_create_callbacks};
use crate::generation::GroundSurface;
use crate::progression::CAMPAIGN_TUNNELS;
pub(crate) use crate::room_data::AuthoredInstance;
use crate::room_data::{Room, RoomTile};
use crate::{Area, Entity, Game, GeneratedGraphicTileSpec, Tile, Vec2, World, catalog};
use rustc_hash::{FxHashMap, FxHashSet};
use std::borrow::Cow;
use std::collections::{BTreeSet, VecDeque};
use std::hash::Hash;

impl AuthoredInstance {
    pub(crate) fn position(&self) -> Vec2 {
        Vec2::new(self.x, self.y)
    }
}

include!(concat!(env!("OUT_DIR"), "/rooms.rs"));

pub(crate) fn authored_instance_objects(name: &str) -> impl Iterator<Item = &'static str> {
    authored_room(name)
        .instances
        .iter()
        .map(|instance| instance.object)
}

pub(crate) fn authored_world(name: &str) -> World {
    let room = authored_room(name);
    let mut world = World::new(
        room.width.div_ceil(16),
        room.height.div_ceil(16),
        Area::Mines,
        0,
    );
    world.name = name.into();
    world.entrance = Vec2::new(600., 184.);
    let challenge = matches!(name, "rSun" | "rMoon" | "rStars");
    for instance in room.instances {
        let pos = instance.position();
        if instance.object == "oPlayer1" {
            world.entrance = pos;
            continue;
        }
        add_instance(&mut world, instance.object, pos, challenge);
    }
    for tile in room.tiles {
        world
            .add_generated_graphic_tile(GeneratedGraphicTileSpec {
                background: tile.background.into(),
                source: [
                    tile.background_x,
                    tile.background_y,
                    tile.width,
                    tile.height,
                ],
                position: Vec2::new(tile.x, tile.y),
                depth: tile.depth,
                scale: Vec2::new(1.0, 1.0),
                color: 0x00ff_ffff,
                alpha: 1.0,
                visible: true,
            })
            .expect("authored room graphic tile handle is available");
    }
    world
}

const FIRST_TIME_BRICKS: [(f64, f64); 3] = [(320.0, 160.0), (336.0, 160.0), (336.0, 176.0)];
const LADDER_BRICKS: [(f64, f64); 2] = [(320.0, 96.0), (336.0, 96.0)];

/// Build authored geometry without consuming gameplay randomness.
pub fn world(kind: HubKind, unlocks: &BTreeSet<String>) -> World {
    let mut world = authored_world(kind.room());
    if kind == HubKind::Title {
        let title_start = kind.start_slot(unlocks);
        // Start zero has no source Flare/player until the introduction alarms.
        if title_start != 0 {
            world.spawn("oFlare", Vec2::new(600.0, 188.0));
        }
        // Fresh storage alone enables the source onboarding hand and barriers.
        if unlocks.contains("first_time") {
            if matches!(title_start, 1..=3) {
                world.spawn("oHintHand", Vec2::new(384.0, 144.0));
            }
            for (x, y) in FIRST_TIME_BRICKS {
                add_instance(&mut world, "oBrick", Vec2::new(x, y), false);
            }
        }
        if let Some(level) = furthest_shortcut(unlocks) {
            for y in (96..=176).step_by(16) {
                let object = if y == 112 {
                    "oLadderTop"
                } else {
                    "oLadderOrange"
                };
                add_instance(&mut world, object, Vec2::new(352.0, f64::from(y)), false);
            }
            if level >= 9 {
                world.spawn("oLevel9Sign", Vec2::new(128.0, 112.0));
                world.spawn("oXShortcut9", Vec2::new(144.0, 128.0));
            }
            if level >= 13 {
                world.spawn("oLevel13Sign", Vec2::new(192.0, 112.0));
                world.spawn("oXShortcut13", Vec2::new(208.0, 128.0));
            }
        } else {
            for (x, y) in LADDER_BRICKS {
                add_instance(&mut world, "oBrick", Vec2::new(x, y), false);
            }
        }
        if unlocks.contains("unlock_tunnel_man") || scores::all_gold(unlocks) {
            world.spawn("oMultiTrophy", Vec2::new(32.0, 112.0));
            world.spawn("oXChange2", Vec2::new(32.0, 128.0));
        } else {
            let guide = world.spawn_mut("oTunnelMan", Vec2::new(40.0, 136.0));
            guide.set_sprite("sTunnelManRight");
        }
    }
    if kind == HubKind::Scores {
        scores::add_record_displays(&mut world, unlocks);
    }
    setup_wall_sprites(&mut world);
    world
}

// A completed tunnel implies every earlier shortcut, even after a balance reset.
pub(super) fn furthest_shortcut(flags: &BTreeSet<String>) -> Option<u32> {
    CAMPAIGN_TUNNELS
        .into_iter()
        .zip(["tunnel1_complete", "tunnel2_complete", "tunnel3_complete"])
        .rfind(|(tunnel, legacy)| flags.contains(tunnel.shortcut_flag) || flags.contains(*legacy))
        .map(|(tunnel, _)| tunnel.destination())
}

pub(crate) fn add_instance(world: &mut World, object: &str, pos: Vec2, challenge: bool) {
    let solid = catalog::is_solid(object);
    let static_solid = solid && !catalog::is_any_a(object, &["oMovingSolid", "oMoveableSolid"]);
    let on_grid = |coordinate: f64| coordinate >= 0.0 && coordinate % 16.0 == 0.0;
    let static_tile = static_solid || catalog::is_a(object, "oLadder");
    let aligned = on_grid(pos.x) && on_grid(pos.y);
    let x = pos.x as usize / 16;
    let y = pos.y as usize / 16;
    // Some authored rooms layer rope and masonry at the same origin.
    if !static_tile
        || !aligned
        || (!solid && world.tile(x as i32, y as i32).is_some_and(Tile::is_solid))
    {
        world.spawn(object, pos);
        return;
    }
    world.set_tile(x, y, object);
    if solid {
        let metadata = world.spawn_mut("oTerrainMetadata", pos.offset(8.0, 8.0));
        let border = pos.x <= 16.0 || pos.x >= 288.0 || pos.y <= 16.0 || pos.y >= 208.0;
        if matches!(object, "oHardBlock" | "oLavaSolid")
            || challenge && object == "oBrick" && border
        {
            metadata.set_value("invincible", 1.0);
        }
    }
}

pub(crate) fn setup_wall_sprites(world: &mut World) {
    let mut overrides = FxHashMap::default();
    for (index, tile) in world.tiles.iter().enumerate() {
        if tile.object != "oBrick" {
            continue;
        }
        let x = (index % world.width) as i32;
        let y = (index / world.width) as i32;
        let brick = |dy| {
            world
                .tile(x, y + dy)
                .is_some_and(|t| matches!(t.object.as_str(), "oBrick" | "oHardBlock"))
        };
        let sprite = match (y == 0 || brick(-1), y * 16 >= 224 || brick(1)) {
            (false, false) => "sCaveUp2",
            (false, true) => "sCaveUp",
            (true, false) => "sBrickDown",
            _ => "sBrick",
        };
        let center = origin_key(f64::from(x) * 16.0 + 8.0, f64::from(y) * 16.0 + 8.0);
        overrides.insert(center, sprite);
    }
    // Only the first provider at a shared origin receives the override.
    for meta in &mut world.entities {
        if meta.object == "oTerrainMetadata"
            && let Some(sprite) = overrides.remove(&origin_key(meta.pos.x, meta.pos.y))
        {
            meta.text.insert("terrain_sprite".into(), sprite.into());
        }
    }
}

// scrSetupWalls replaces the default brick sprite on exposed edges, removing gold.
fn brick_sprite_overridden(metadata: &Entity) -> bool {
    metadata
        .text
        .get("terrain_sprite")
        .is_some_and(|sprite| sprite != "sBrick")
}

fn tile_object_at(world: &World, pos: Vec2) -> Option<&str> {
    world
        .tile((pos.x / 16.0) as i32, (pos.y / 16.0) as i32)
        .map(|tile| tile.object.as_str())
}

pub(crate) fn initialize_brick_variants(game: &mut Game) {
    let ids = game.world.snapshot_entity_ids(|e| {
        e.object == "oTerrainMetadata" && tile_object_at(&game.world, e.pos) == Some("oBrick")
    });
    for id in ids {
        let (_, surface) = GroundSurface::roll(&mut game.rng, "oBrick", false);
        let metadata = game.world.entity_mut(id).unwrap();
        if !brick_sprite_overridden(metadata) {
            // Hub Create runs outside isLevel(), so no embedded items are generated.
            surface.apply(metadata, "oBrick");
        }
    }
}

type Origin = (u64, u64);

fn origin_key(x: f64, y: f64) -> Origin {
    (x.to_bits(), y.to_bits())
}

// An authored position can have multiple instances. Assign each Create to
// its earliest unclaimed instance, then initialize appended instances by birth.
#[derive(Default)]
struct CreationQueue<Key> {
    by_origin: FxHashMap<Key, VecDeque<u64>>,
    birth_order: Vec<u64>,
    initialized: FxHashSet<u64>,
}

impl<Key: Eq + Hash> CreationQueue<Key> {
    fn push(&mut self, key: Key, id: u64) {
        self.by_origin.entry(key).or_default().push_back(id);
        self.birth_order.push(id);
    }

    fn take(&mut self, key: Key) -> Option<u64> {
        self.by_origin.get_mut(&key)?.pop_front()
    }

    fn remaining(self) -> impl Iterator<Item = u64> {
        self.birth_order
            .into_iter()
            .filter(move |id| !self.initialized.contains(id))
    }
}

/// Run room-instance Create callbacks in the order stored by the authored
/// room before SetupWalls and the first Step. `authored_world` represents
/// static instances with terrain tiles plus metadata entities, so the source
/// room list pairs those proxies back to each original room instance.
pub(super) fn initialize_authored_room_creates(game: &mut Game, kind: HubKind) -> bool {
    let room = authored_room(kind.room());
    let mut births: Vec<_> = game.world.entities.iter().filter(|e| e.alive).collect();
    births.sort_unstable_by_key(|e| (e.creation_serial, e.id));
    let mut entities = CreationQueue::default();
    let mut metadata = CreationQueue::default();
    for entity in births {
        let Vec2 { x, y } = entity.pos;
        if entity.object == "oTerrainMetadata" {
            metadata.push(origin_key(x - 8.0, y - 8.0), entity.id);
        } else {
            let key = (Cow::Owned(entity.object.clone()), origin_key(x, y));
            entities.push(key, entity.id);
        }
    }

    let mut authored_walls = false;
    for instance in room.instances {
        if instance.object == "oPlayer1" {
            continue;
        }
        let Vec2 { x, y } = instance.position();
        let origin = origin_key(x, y);
        if let Some(id) = entities.take((Cow::Borrowed(instance.object), origin)) {
            run_create_callbacks(game, id);
            entities.initialized.insert(id);
            match instance.object {
                "oTitle" if kind == HubKind::Title => {
                    initialize_title_created_bricks(game, &mut metadata)
                }
                "oBricks" => authored_walls = game.setup_authored_walls(Default::default()),
                "oSunRoom" => {
                    let delay = 200 + game.rng.range(101);
                    game.set_value("hub_alarm0", f64::from(delay));
                }
                _ => {}
            }
            continue;
        }

        if let Some(metadata_id) = metadata.take(origin) {
            initialize_authored_tile_create(game, instance.object, metadata_id);
            metadata.initialized.insert(metadata_id);
        }
        let x = (x / 16.0) as usize;
        let y = (y / 16.0) as usize;
        if x < game.world.width
            && y < game.world.height
            && let Some(tile) = game.world.tile(x as i32, y as i32)
            && tile.object == instance.object
        {
            crate::traps::create(game, Instance::Terrain(y * game.world.width + x));
        }
    }

    // Runtime unlocks and first-time title additions are appended after the
    // authored room's Create sequence. They still need their own Create state.
    for id in metadata.remaining() {
        if let Some(entity) = game.world.entity(id)
            && let Some(object) = tile_object_at(&game.world, entity.pos.offset(-8.0, -8.0))
        {
            let object = object.to_owned();
            initialize_authored_tile_create(game, &object, id);
        }
    }
    for id in entities.remaining() {
        run_create_callbacks(game, id);
    }
    authored_walls
}

/// `oTitle.Create` creates these barrier bricks synchronously before the
/// authored `oBricks` instance runs SetupWalls. They are represented as
/// appended tile metadata in `hub::world`, so initialize them at the title
/// controller's source-order slot rather than after the room loop.
fn initialize_title_created_bricks(game: &mut Game, metadata: &mut CreationQueue<Origin>) {
    // The controller creates the ladder barrier before the onboarding barrier.
    let ladder = furthest_shortcut(&game.flags).is_some();
    let first_time = game.flags.contains("first_time");
    let blocked = LADDER_BRICKS.into_iter().filter(|_| !ladder);
    let onboarding = FIRST_TIME_BRICKS.into_iter().filter(|_| first_time);
    for (x, y) in blocked.chain(onboarding) {
        // A replaced brick consumes its slot but stays eligible for the appended pass.
        if let Some(id) = metadata.take(origin_key(x, y))
            && tile_object_at(&game.world, Vec2::new(x, y)) == Some("oBrick")
        {
            initialize_authored_tile_create(game, "oBrick", id);
            metadata.initialized.insert(id);
        }
    }
}

pub(super) fn initialize_authored_tile_create(game: &mut Game, object: &str, metadata_id: u64) {
    match object {
        "oBrick" | "oDark" => {
            let (roll, surface) = GroundSurface::roll(&mut game.rng, object, false);
            let in_intro = game.world.name == "rIntro";
            if let Some(metadata) = game.world.entity_mut(metadata_id) {
                metadata.set_value("n", f64::from(roll));
                let preserve = match object {
                    "oBrick" => brick_sprite_overridden(metadata),
                    _ => in_intro,
                };
                if !preserve && surface != GroundSurface::Plain {
                    surface.apply(metadata, object);
                }
            }
        }
        "oLava" => {
            let lava = game
                .world
                .entity_mut(metadata_id)
                .expect("authored Lava Create receiver");
            crate::generation::create_source_room_lava(lava, &mut game.rng);
        }
        _ => {}
    }
}

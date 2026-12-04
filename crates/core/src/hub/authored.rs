//! Geometry and Create callbacks for exported Classic rooms.

use super::{HubKind, scores, start_flag};
use crate::{Area, Entity, Game, GeneratedGraphicTileSpec, GenerationRevision, Vec2, World};
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet, VecDeque};
use std::{hash::Hash, sync::OnceLock};

#[derive(Deserialize)]
pub(crate) struct AuthoredInstance {
    pub(crate) object: String,
    pub(super) x: f64,
    pub(super) y: f64,
}

impl AuthoredInstance {
    pub(crate) fn position(&self) -> Vec2 {
        Vec2::new(self.x, self.y)
    }
}

#[derive(Deserialize)]
struct RoomTile {
    background: String,
    background_x: f64,
    background_y: f64,
    depth: f64,
    height: f64,
    width: f64,
    x: f64,
    y: f64,
}
#[derive(Deserialize)]
pub(super) struct Room {
    width: usize,
    height: usize,
    pub(super) instances: Vec<AuthoredInstance>,
    #[serde(default)]
    tiles: Vec<RoomTile>,
}
#[derive(Deserialize)]
pub(super) struct Rooms {
    pub(super) rooms: BTreeMap<String, Room>,
}
pub(super) fn rooms() -> &'static Rooms {
    static ROOMS: OnceLock<Rooms> = OnceLock::new();
    ROOMS.get_or_init(|| {
        serde_json::from_str(include_str!("../../../../assets/hub.json"))
            .expect("authored hub room data")
    })
}

pub(crate) fn authored_instance_objects(name: &str) -> impl Iterator<Item = &'static str> {
    rooms().rooms[name]
        .instances
        .iter()
        .map(|instance| instance.object.as_str())
}

pub(crate) fn authored_world(name: &str) -> World {
    let room = &rooms().rooms[name];
    let mut world = World::new(
        room.width.div_ceil(16),
        room.height.div_ceil(16),
        Area::Mines,
        0,
    );
    world.name = name.into();
    world.entrance = Vec2::new(600., 184.);
    for instance in &room.instances {
        let pos = instance.position();
        if instance.object == "oPlayer1" {
            world.entrance = pos;
            continue;
        }
        add_instance(
            &mut world,
            &instance.object,
            pos,
            matches!(name, "rSun" | "rMoon" | "rStars"),
        );
    }
    for tile in &room.tiles {
        world
            .add_generated_graphic_tile(GeneratedGraphicTileSpec {
                background: tile.background.clone(),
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

/// Build authored geometry without consuming gameplay randomness.
pub fn world(kind: HubKind, unlocks: &BTreeSet<String>) -> World {
    let mut world = authored_world(kind.room());
    if kind == HubKind::Title {
        let title_start = start_flag(unlocks, "title_start:").unwrap_or(2);
        // Start zero has no source Flare/player until the introduction alarms.
        if title_start != 0 {
            world.spawn("oFlare", Vec2::new(600.0, 188.0));
        }
        // Fresh storage alone enables the source onboarding hand and barriers.
        if unlocks.contains("first_time") {
            if matches!(title_start, 1..=3) {
                let hand = world.spawn("oHintHand", Vec2::new(384.0, 144.0));
                world
                    .entity_mut(hand)
                    .unwrap()
                    .data
                    .insert("animation_speed".into(), 0.5);
            }
            for (x, y) in [(320.0, 160.0), (336.0, 160.0), (336.0, 176.0)] {
                add_instance(&mut world, "oBrick", Vec2::new(x, y), false);
            }
        }
        let shortcuts = ShortcutUnlocks::from_flags(unlocks);
        if shortcuts.ladder {
            for (object, y) in [
                ("oLadderOrange", 96.0),
                ("oLadderTop", 112.0),
                ("oLadderOrange", 128.0),
                ("oLadderOrange", 144.0),
                ("oLadderOrange", 160.0),
                ("oLadderOrange", 176.0),
            ] {
                add_instance(&mut world, object, Vec2::new(352.0, y), false);
            }
            if shortcuts.level_nine {
                world.spawn("oLevel9Sign", Vec2::new(128.0, 112.0));
                world.spawn("oXShortcut9", Vec2::new(144.0, 128.0));
                if shortcuts.level_thirteen {
                    world.spawn("oLevel13Sign", Vec2::new(192.0, 112.0));
                    world.spawn("oXShortcut13", Vec2::new(208.0, 128.0));
                }
            }
        } else {
            for x in [320.0, 336.0] {
                add_instance(&mut world, "oBrick", Vec2::new(x, 96.0), false);
            }
        }
        if unlocks.contains("unlock_tunnel_man") || scores::all_gold(unlocks) {
            world.spawn("oMultiTrophy", Vec2::new(32.0, 112.0));
            world.spawn("oXChange2", Vec2::new(32.0, 128.0));
        } else {
            let id = world.spawn("oTunnelMan", Vec2::new(40.0, 136.0));
            world.entity_mut(id).unwrap().set_sprite("sTunnelManRight");
        }
    }
    if kind == HubKind::Scores {
        scores::add_record_displays(&mut world, unlocks);
    }
    setup_wall_sprites(&mut world);
    world
}
pub(super) struct ShortcutUnlocks {
    pub(super) ladder: bool,
    pub(super) level_nine: bool,
    pub(super) level_thirteen: bool,
}

impl ShortcutUnlocks {
    pub(super) fn from_flags(flags: &BTreeSet<String>) -> Self {
        // Source tunnel globals hold remaining donation balances. Monotonic
        // flags record the completed stages, including stage two's reset of
        // the first balance.
        let level_thirteen = flags.contains("shortcut_13") || flags.contains("tunnel3_complete");
        let level_nine =
            level_thirteen || flags.contains("shortcut_9") || flags.contains("tunnel2_complete");
        let ladder =
            level_nine || flags.contains("shortcut_5") || flags.contains("tunnel1_complete");
        Self {
            ladder,
            level_nine,
            level_thirteen,
        }
    }
}

pub(crate) fn add_instance(world: &mut World, object: &str, pos: Vec2, challenge: bool) {
    let static_tile = (crate::catalog::is_solid(object)
        && !crate::catalog::is_a(object, "oMovingSolid")
        && !crate::catalog::is_a(object, "oMoveableSolid"))
        || crate::catalog::is_a(object, "oLadder");
    if static_tile && pos.x >= 0.0 && pos.y >= 0.0 && pos.x % 16.0 == 0.0 && pos.y % 16.0 == 0.0 {
        let x = pos.x as usize / 16;
        let y = pos.y as usize / 16;
        // Some authored rooms layer rope and masonry at the same origin.
        if world.tile(x as i32, y as i32).is_some_and(|t| t.is_solid())
            && !crate::catalog::is_solid(object)
        {
            world.spawn(object, pos);
            return;
        }
        world.set_tile(x, y, object);
        if crate::catalog::is_solid(object) {
            let id = world.spawn("oTerrainMetadata", Vec2::new(pos.x + 8.0, pos.y + 8.0));
            let meta = world.entity_mut(id).unwrap();
            if matches!(object, "oHardBlock" | "oLavaSolid")
                || challenge
                    && object == "oBrick"
                    && (pos.x <= 16.0 || pos.x >= 288.0 || pos.y <= 16.0 || pos.y >= 208.0)
            {
                meta.data.insert("invincible".into(), 1.0);
            }
        }
    } else {
        world.spawn(object, pos);
    }
}
pub(crate) fn setup_wall_sprites(world: &mut World) {
    let overrides: Vec<_> = world
        .tiles
        .iter()
        .enumerate()
        .filter(|(_, t)| t.object == "oBrick")
        .map(|(i, _)| {
            let x = (i % world.width) as i32;
            let y = (i / world.width) as i32;
            let brick = |dy| {
                world
                    .tile(x, y + dy)
                    .is_some_and(|t| matches!(t.object.as_str(), "oBrick" | "oHardBlock"))
            };
            let up = y == 0 || brick(-1);
            let down = y * 16 >= 224 || brick(1);
            (
                Vec2::new(x as f64 * 16.0 + 8.0, y as f64 * 16.0 + 8.0),
                match (up, down) {
                    (false, false) => "sCaveUp2",
                    (false, true) => "sCaveUp",
                    (true, false) => "sBrickDown",
                    _ => "sBrick",
                },
            )
        })
        .collect();
    for (pos, sprite) in overrides {
        if let Some(meta) = world
            .entities
            .iter_mut()
            .find(|e| e.object == "oTerrainMetadata" && e.pos == pos)
        {
            meta.text.insert("terrain_sprite".into(), sprite.into());
        }
    }
}

pub(crate) fn initialize_brick_variants(game: &mut Game) {
    let ids: Vec<_> = game
        .world
        .entities
        .iter()
        .filter(|e| {
            e.object == "oTerrainMetadata"
                && game
                    .world
                    .tile((e.pos.x / 16.0) as i32, (e.pos.y / 16.0) as i32)
                    .is_some_and(|t| t.object == "oBrick")
        })
        .map(|e| e.id)
        .collect();
    for id in ids {
        let chipped = game.rng.range(10) == 0;
        let gold = game.rng.range(100) + 1;
        let metadata = game.world.entity_mut(id).unwrap();
        // scrSetupWalls overwrites the sprite of exposed edges, removing gold.
        if metadata
            .text
            .get("terrain_sprite")
            .is_some_and(|s| s != "sBrick")
        {
            continue;
        }
        let (sprite, grade) = if gold < 20 {
            ("sBrickGold", 1)
        } else if gold < 30 {
            ("sBrickGoldBig", 2)
        } else if chipped {
            ("sBrick2", 0)
        } else {
            ("sBrick", 0)
        };
        metadata.text.insert("terrain_sprite".into(), sprite.into());
        if grade > 0 {
            metadata.data.insert("gold_chunks".into(), 3.0);
            metadata
                .data
                .insert("gold_nuggets".into(), if grade == 2 { 1.0 } else { 0.0 });
        }
        // isLevel() is false in every hub and challenge room; no embedded gems
        // or underground items are generated by these original Create events.
    }
}

type Origin = (u64, u64);

fn origin_key(x: f64, y: f64) -> Origin {
    (x.to_bits(), y.to_bits())
}

// An authored position can have multiple instances. Assign each Create to
// its earliest unclaimed instance, then initialize appended instances by birth.
struct CreationQueue<Key> {
    by_origin: HashMap<Key, VecDeque<u64>>,
    birth_order: Vec<u64>,
    initialized: HashSet<u64>,
}

impl<Key: Eq + Hash> CreationQueue<Key> {
    fn new<'a>(entities: impl Iterator<Item = &'a Entity>, key: impl Fn(&Entity) -> Key) -> Self {
        let mut entities: Vec<_> = entities.collect();
        entities.sort_unstable_by_key(|entity| (entity.creation_serial, entity.id));
        let mut by_origin: HashMap<Key, VecDeque<u64>> = HashMap::new();
        for entity in &entities {
            by_origin
                .entry(key(entity))
                .or_default()
                .push_back(entity.id);
        }
        Self {
            by_origin,
            birth_order: entities.into_iter().map(|entity| entity.id).collect(),
            initialized: HashSet::new(),
        }
    }

    fn take(&mut self, key: &Key) -> Option<u64> {
        self.by_origin.get_mut(key).and_then(VecDeque::pop_front)
    }

    fn mark_initialized(&mut self, id: u64) {
        self.initialized.insert(id);
    }

    fn remaining(self) -> impl Iterator<Item = u64> {
        let Self {
            birth_order,
            initialized,
            ..
        } = self;
        birth_order
            .into_iter()
            .filter(move |id| !initialized.contains(id))
    }
}

/// Run room-instance Create callbacks in the order stored by the authored
/// room before SetupWalls and the first Step. `authored_world` represents
/// static instances with terrain tiles plus metadata entities, so the source
/// room list pairs those proxies back to each original room instance.
pub(super) fn initialize_authored_room_creates(game: &mut Game, kind: HubKind) -> bool {
    let room = &rooms().rooms[kind.room()];
    let live_entities = || game.world.entities.iter().filter(|entity| entity.alive);
    let mut entities = CreationQueue::new(
        live_entities().filter(|entity| entity.object != "oTerrainMetadata"),
        |entity| {
            (
                entity.object.clone(),
                origin_key(entity.pos.x, entity.pos.y),
            )
        },
    );
    let mut metadata = CreationQueue::new(
        live_entities().filter(|entity| entity.object == "oTerrainMetadata"),
        |entity| origin_key(entity.pos.x - 8.0, entity.pos.y - 8.0),
    );

    let mut authored_walls = false;
    for instance in &room.instances {
        if instance.object == "oPlayer1" {
            continue;
        }
        let Vec2 { x, y } = instance.position();
        let origin = origin_key(x, y);
        if let Some(id) = entities.take(&(instance.object.clone(), origin)) {
            initialize_authored_entity_create(game, id);
            entities.mark_initialized(id);
            if instance.object == "oTitle"
                && kind == HubKind::Title
                && game.generation_revision == GenerationRevision::SourceClassicV2
            {
                initialize_title_created_bricks(game, &mut metadata);
            }
            if instance.object == "oBricks"
                && game.generation_revision == GenerationRevision::SourceClassicV2
            {
                authored_walls = crate::generation::initialize_authored_setup_walls(
                    &mut game.world,
                    &mut game.rng,
                    game.generation_revision,
                    !game.flags.contains("low_graphics"),
                    false,
                    false,
                );
            }
            if instance.object == "oSunRoom"
                && game.generation_revision == GenerationRevision::SourceClassicV2
            {
                game.data
                    .insert("hub_alarm0".into(), f64::from(200 + game.rng.range(101)));
            }
            continue;
        }

        if let Some(metadata_id) = metadata.take(&origin) {
            initialize_authored_tile_create(game, &instance.object, metadata_id);
            metadata.mark_initialized(metadata_id);
        }
        let x = (x / 16.0) as usize;
        let y = (y / 16.0) as usize;
        if x < game.world.width
            && y < game.world.height
            && game
                .world
                .tile(x as i32, y as i32)
                .is_some_and(|tile| tile.object == instance.object)
        {
            crate::traps::create(
                game,
                crate::dispatcher::Instance::Terrain(y * game.world.width + x),
            );
        }
    }

    // Runtime unlocks and first-time title additions are appended after the
    // authored room's Create sequence. They still need their own Create state.
    for id in metadata.remaining() {
        let Some(entity) = game.world.entity(id) else {
            continue;
        };
        let x = ((entity.pos.x - 8.0) / 16.0) as i32;
        let y = ((entity.pos.y - 8.0) / 16.0) as i32;
        if let Some(object) = game.world.tile(x, y).map(|tile| tile.object.clone()) {
            initialize_authored_tile_create(game, &object, id);
        }
    }
    for id in entities.remaining() {
        initialize_authored_entity_create(game, id);
    }
    authored_walls
}

/// `oTitle.Create` creates these barrier bricks synchronously before the
/// authored `oBricks` instance runs SetupWalls. They are represented as
/// appended tile metadata in `hub::world`, so initialize them at the title
/// controller's source-order slot rather than after the room loop.
fn initialize_title_created_bricks(game: &mut Game, metadata: &mut CreationQueue<Origin>) {
    let mut origins: Vec<(f64, f64)> = Vec::new();
    if !ShortcutUnlocks::from_flags(&game.flags).ladder {
        origins.extend([(320.0, 96.0), (336.0, 96.0)]);
    }
    if game.flags.contains("first_time") {
        origins.extend([(320.0, 160.0), (336.0, 160.0), (336.0, 176.0)]);
    }
    for (x, y) in origins {
        let Some(metadata_id) = metadata.take(&origin_key(x, y)) else {
            continue;
        };
        if !game
            .world
            .tile((x / 16.0) as i32, (y / 16.0) as i32)
            .is_some_and(|tile| tile.object == "oBrick")
        {
            continue;
        }
        initialize_authored_tile_create(game, "oBrick", metadata_id);
        metadata.mark_initialized(metadata_id);
    }
}

pub(super) fn initialize_authored_entity_create(game: &mut Game, id: u64) {
    crate::enemies::create_instance(game, id);
    crate::items::create_instance(game, id);
    crate::world_events::create_instance(game, id);
    crate::traps::create(game, crate::dispatcher::Instance::Entity(id));
}

pub(super) fn initialize_authored_tile_create(game: &mut Game, object: &str, metadata_id: u64) {
    match object {
        "oBrick" => {
            let chipped = game.rng.range(10) == 0;
            let roll = 1 + game.rng.range(100);
            if let Some(metadata) = game.world.entity_mut(metadata_id) {
                metadata.data.insert("n".into(), f64::from(roll));
                if metadata
                    .text
                    .get("terrain_sprite")
                    .is_some_and(|sprite| sprite != "sBrick")
                {
                    return;
                }
                let (sprite, grade) = if roll < 20 {
                    (Some("sBrickGold"), 1)
                } else if roll < 30 {
                    (Some("sBrickGoldBig"), 2)
                } else if chipped {
                    (Some("sBrick2"), 0)
                } else {
                    (None, 0)
                };
                if let Some(sprite) = sprite {
                    metadata.text.insert("terrain_sprite".into(), sprite.into());
                }
                if grade > 0 {
                    metadata.data.insert("gold_chunks".into(), 3.0);
                    metadata
                        .data
                        .insert("gold_nuggets".into(), if grade == 2 { 1.0 } else { 0.0 });
                }
            }
        }
        "oDark" => {
            let roll = 1 + game.rng.range(100);
            let in_intro = game.world.name == "rIntro";
            if let Some(metadata) = game.world.entity_mut(metadata_id) {
                metadata.data.insert("n".into(), f64::from(roll));
                if in_intro {
                    return;
                }
                let (sprite, grade) = if roll < 20 {
                    (Some("sDarkGold"), 1)
                } else if roll < 30 {
                    (Some("sDarkGoldBig"), 2)
                } else {
                    (None, 0)
                };
                if let Some(sprite) = sprite {
                    metadata.text.insert("terrain_sprite".into(), sprite.into());
                }
                if grade > 0 {
                    metadata.data.insert("gold_chunks".into(), 3.0);
                    metadata
                        .data
                        .insert("gold_nuggets".into(), if grade == 2 { 1.0 } else { 0.0 });
                }
            }
        }
        "oLava" => crate::generation::initialize_authored_lava_create(
            &mut game.world,
            &mut game.rng,
            metadata_id,
        ),
        _ => {}
    }
}

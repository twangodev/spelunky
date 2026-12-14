//! Original terrain Create-event treasure rolls and scrSetupWalls silhouettes.
//!
//! Tile instances are represented by invisible, centered metadata entities.
//! Custom destructible terrain Create children are live during loading;
//! generated legacy descriptors retain deferred adapters where the source does.
use super::receivers::{self, Activity, Instance, Selection};
use super::source_point_family;
use crate::GenerationRevision;
use crate::model::{Entity, Rng, Vec2, World};
use rustc_hash::FxHashMap;

// scrGenerateItem(x, y, 2) selects these items in source switch order.
const UNDERGROUND: [(&str, f64, f64); 19] = [
    ("oJetpack", 0.0, -2.0),
    ("oCapePickup", 0.0, 0.0),
    ("oShotgun", 0.0, 0.0),
    ("oMattock", 0.0, 0.0),
    ("oTeleporter", 0.0, 3.0),
    ("oGloves", 0.0, -1.0),
    ("oSpectacles", 0.0, 0.0),
    ("oWebCannon", -2.0, 0.0),
    ("oPistol", 0.0, 0.0),
    ("oMitt", 0.0, -1.0),
    ("oPaste", 0.0, 0.0),
    ("oSpringShoes", 0.0, 0.0),
    ("oSpikeShoes", 0.0, 0.0),
    ("oMachete", 0.0, 0.0),
    ("oBombBox", 0.0, -2.0),
    ("oBow", 0.0, 0.0),
    ("oCompass", 0.0, 0.0),
    ("oParaPickup", 0.0, 0.0),
    ("oRopePile", 0.0, 0.0),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum BuriedTreasure {
    SapphireBig,
    EmeraldBig,
    RubyBig,
    Underground(u8),
}

impl BuriedTreasure {
    pub(crate) fn roll(rng: &mut Rng, terrain: &str) -> Option<Self> {
        let denominators = match terrain {
            "oBrick" => [100, 120, 140],
            "oLush" => [80, 100, 120],
            "oDark" => [40, 60, 80],
            _ => [60, 80, 100],
        };
        for (gem, denominator) in [Self::SapphireBig, Self::EmeraldBig, Self::RubyBig]
            .into_iter()
            .zip(denominators)
        {
            if rng.chance(1, denominator) {
                return Some(gem);
            }
        }
        if rng.chance(1, 1200) {
            return Some(Self::Underground(rng.range(UNDERGROUND.len() as u32) as u8));
        }
        None
    }

    fn spawn(
        self,
        world: &mut World,
        rng: &mut Rng,
        origin: Vec2,
        has_spectacles: bool,
        parent_serial: Option<u64>,
    ) {
        let (object, dx, dy) = self.spawn_spec();
        let position = Vec2::new(origin.x + 8.0 + dx, origin.y + 8.0 + dy);
        let id = crate::creation::spawn_generated_terrain_child(
            world,
            rng,
            object,
            position,
            has_spectacles,
        );
        if let Some(serial) = parent_serial {
            // The custom loader collected its birth list before nested Creates ran.
            insert_birth_after(world, id, serial);
        }
        if matches!(self, Self::Underground(_)) {
            // scrGenerateItem(...,2) applies these producer overrides after Create.
            let child = world.entity_mut(id).unwrap();
            child.data.insert("cost".into(), 0.0);
            child.data.insert("forSale".into(), 0.0);
        }
    }

    pub(crate) fn spawn_spec(self) -> (&'static str, f64, f64) {
        match self {
            Self::SapphireBig => ("oSapphireBig", 0.0, 0.0),
            Self::EmeraldBig => ("oEmeraldBig", 0.0, 0.0),
            Self::RubyBig => ("oRubyBig", 0.0, 0.0),
            Self::Underground(index) => UNDERGROUND[usize::from(index)],
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum GroundSurface {
    Plain,
    Chipped,
    Gold,
    BigGold,
    City,
}

impl GroundSurface {
    fn from_roll(roll: u32, chipped: bool, city_temple: bool) -> Self {
        match roll {
            _ if city_temple => Self::City,
            0..=19 => Self::Gold,
            20..=29 => Self::BigGold,
            _ if chipped => Self::Chipped,
            _ => Self::Plain,
        }
    }

    pub(crate) fn roll(rng: &mut Rng, object: &str, city: bool) -> (u32, Self) {
        let chipped = object == "oBrick" && rng.range(10) == 0;
        // Even City of Gold Temple Create consumes this draw.
        let roll = 1 + rng.range(100);
        (
            roll,
            Self::from_roll(roll, chipped, city && object == "oTemple"),
        )
    }

    fn has_gold(self) -> bool {
        matches!(self, Self::Gold | Self::BigGold | Self::City)
    }

    fn sprite(self, object: &str) -> String {
        match self {
            Self::Plain => format!("s{}", &object[1..]),
            Self::Chipped => "sBrick2".into(),
            Self::Gold => format!("s{}Gold", &object[1..]),
            Self::BigGold => format!("s{}GoldBig", &object[1..]),
            Self::City => "sGTemple".into(),
        }
    }

    fn record_gold(self, e: &mut Entity) {
        if self.has_gold() {
            e.data.insert("gold_chunks".into(), 3.0);
            e.data
                .insert("gold_nuggets".into(), f64::from(self != Self::Gold));
        }
    }

    pub(crate) fn apply(self, e: &mut Entity, object: &str) {
        e.text.insert("terrain_sprite".into(), self.sprite(object));
        self.record_gold(e);
    }
}

const WALL_FAMILIES: [&str; 5] = ["oBrick", "oLush", "oDark", "oIce", "oTemple"];

fn wall_family(object: &str) -> Option<&'static str> {
    WALL_FAMILIES.into_iter().find(|&family| family == object)
}

fn initialize_solid(entity: &mut Entity) {
    for name in ["blinkToggle", "invincible", "shopWall", "cleanDeath"] {
        entity.data.insert(name.into(), 0.);
    }
    entity.text.insert("type".into(), "None".into());
    entity.text.insert("treasure".into(), String::new());
}

pub(super) fn metadata(world: &mut World, x: usize, y: usize) -> u64 {
    let p = Vec2::new(x as f64 * 16.0 + 8.0, y as f64 * 16.0 + 8.0);
    if let Some(index) = world.terrain_metadata_index_in_cell(x, y) {
        let id = world.entities[index].id;
        let entity = world.entity_mut(id).unwrap();
        entity.place_at(p);
        return id;
    }
    world.spawn_hidden_terrain_metadata(p).id
}

/// Apply one of rOlmec's authored Temple Create outcomes at its source birth
/// phase. Its random result was captured before oGame.Create, so this applies
/// the recorded sprite/content without drawing again.
pub(super) fn create_authored_boss_temple(
    world: &mut World,
    rng: &mut Rng,
    x: usize,
    y: usize,
    create: super::special::BossTempleCreate,
    city_of_gold: bool,
    has_spectacles: bool,
) {
    world.set_tile(x, y, "oTemple");
    let id = metadata(world, x, y);
    let entity = world.entity_mut(id).unwrap();
    entity.data.insert("terrain_initialized".into(), 1.0);
    entity.data.insert("n".into(), f64::from(create.roll));
    GroundSurface::from_roll(u32::from(create.roll), false, city_of_gold).apply(entity, "oTemple");

    if let Some(treasure) = create.treasure {
        let origin = Vec2::new(x as f64 * 16.0, y as f64 * 16.0);
        treasure.spawn(world, rng, origin, has_spectacles, None);
    }
}

fn inside_room_boundary(world: &World, origin: Vec2) -> bool {
    origin.x > 1.0
        && origin.x < (world.width - 1) as f64 * 16.0
        && origin.y > 1.0
        && origin.y < (world.height - 1) as f64 * 16.0
}

/// Complete the closed scrInitLevel boundary constructor at its actual birth.
/// Tile storage remains the port's ordinary Solid representation; exterior
/// source instances remain concrete entities, without changing room bounds.
/// Interior terrain Create/stamp interleaving is a separate source-order debt.
pub(super) fn create_source_boundary(
    world: &mut World,
    rng: &mut Rng,
    x: usize,
    y: usize,
    object: &str,
    city: bool,
    invincible_override: bool,
) {
    create_source_boundary_with_storage(world, rng, x, y, object, city, invincible_override, false);
}

/// Tutorial room boundaries are additional room instances layered over the
/// authored room's existing solids. Preserve that solid and represent the
/// controller-created boundary as a second live instance.
pub(super) fn create_source_boundary_instance(
    world: &mut World,
    rng: &mut Rng,
    x: usize,
    y: usize,
    object: &str,
    city: bool,
    invincible_override: bool,
) {
    create_source_boundary_with_storage(world, rng, x, y, object, city, invincible_override, true);
}

fn create_source_boundary_with_storage(
    world: &mut World,
    rng: &mut Rng,
    x: usize,
    y: usize,
    object: &str,
    city: bool,
    invincible_override: bool,
    force_instance: bool,
) {
    let origin = Vec2::new(x as f64 * 16.0, y as f64 * 16.0);
    // The source condition is strict and uses room dimensions, not storage
    // existence. Every boundary and y=640 floor origin fails it. Refuse to
    // use this closed constructor for an interior parent that can birth loot.
    assert!(!inside_room_boundary(world, origin));
    let stored = !force_instance && x < world.width && y < world.height;
    let id = if stored {
        assert!(world.tile(x as i32, y as i32).unwrap().object.is_empty());
        world.set_tile(x, y, object);
        metadata(world, x, y)
    } else {
        world.spawn(object, origin)
    };
    let entity = world.entity_mut(id).unwrap();
    // oDrawnSprite Create, then oSolid Create, before own Create.
    initialize_solid(entity);
    #[cfg(test)]
    let rng_before = rng.state_bits();
    let (roll, mut surface) = GroundSurface::roll(rng, object, city);
    #[cfg(test)]
    super::source_boundary_tests::observe_create(
        id,
        origin,
        object,
        &surface.sprite(object),
        rng_before,
        rng.state_bits(),
    );
    // Caller assignments occur after own Create. The ordinary Ice floor has
    // neither assignment and retains its real constructor variant.
    if invincible_override && surface != GroundSurface::City {
        surface = GroundSurface::Plain;
    }
    let entity = world.entity_mut(id).unwrap();
    entity.data.insert("n".into(), f64::from(roll));
    entity.data.insert("terrain_initialized".into(), 1.0);
    entity.data.insert("source_boundary_birth".into(), 1.0);
    if invincible_override {
        entity.data.insert("invincible".into(), 1.0);
        entity.data.insert("source_boundary".into(), 1.0);
    }
    // Destroy reads the final sprite, not the overwritten Create variant.
    entity.data.remove("gold_chunks");
    entity.data.remove("gold_nuggets");
    if stored {
        entity.sprite.clear();
        surface.apply(entity, object);
    } else {
        entity.sprite = surface.sprite(object);
        surface.record_gold(entity);
    }
}

/// oLava owns Create (no inherited action): its rand must finish before
/// the room-script caller proceeds to the next cell/condition/selector.
/// Fresh SourceClassic room births have no caller overrides at this point.
pub(super) fn create_source_room_lava(world: &mut World, rng: &mut Rng, id: u64) {
    let parent = world.entity_mut(id).expect("fresh Lava room birth");
    let time = f64::from(100 + rng.range(201));
    initialize_source_lava_create(parent, time);
}

/// Finish the authored `oLava.Create` using its timer result. Boss-room Lava
/// instances are created from the room resource before procedural generation;
/// their source RNG results are taped first, then attached at their birth.
pub(super) fn initialize_source_lava_create(entity: &mut Entity, time: f64) {
    assert_eq!(entity.object, "oLava");
    assert_eq!(entity.value("lava_initialized"), 0.);
    entity.text.insert("type".into(), "Lava".into());
    entity.data.insert("spurt".into(), 0.);
    // rand.gml writes its requested range width to the current receiver.
    entity.data.insert("randNum".into(), 201.);
    entity.data.insert("spurt_time".into(), time);
    entity.data.insert("spurt_counter".into(), time);
    // Separate following DND variable action in oLava's own Create.
    entity.set_image_speed(0.4);
    entity.data.insert("lava_initialized".into(), 1.);
    entity.animation = 0.;
}

fn source_is_level(world: &World) -> bool {
    if world.name.starts_with('r') {
        matches!(
            world.name.as_str(),
            "rTutorial" | "rLoadLevel" | "rLevel" | "rLevel2" | "rLevel3" | "rOlmec"
        )
    } else {
        (1..=16).contains(&world.level) || world.name == "Tutorial Cave"
    }
}

pub(super) fn create_source_room_terrain(
    world: &mut World,
    rng: &mut Rng,
    x: usize,
    y: usize,
    context: super::GenerationContext,
) {
    let object = world.tiles[y * world.width + x].object.clone();
    create_source_room_terrain_for_object(world, rng, x, y, &object, context);
}

/// Run room-script terrain Create and any child Create before returning.
pub(super) fn create_source_room_terrain_for_object(
    world: &mut World,
    rng: &mut Rng,
    x: usize,
    y: usize,
    object: &str,
    context: super::GenerationContext,
) {
    assert!(object == "oBlock" || wall_family(object).is_some());
    // A stale metadata proxy must not carry initialization into this birth.
    for old in &mut world.entities {
        if old.is_live_terrain_metadata_in_cell(x, y) {
            old.alive = false;
        }
    }
    let id = metadata(world, x, y);
    initialize_solid(world.entity_mut(id).unwrap());
    let is_lush = object == "oLush";
    #[cfg(test)]
    let trace = if is_lush {
        None
    } else {
        synchronous_room_terrain_tests::observe_before(world, rng, id)
    };
    #[cfg(test)]
    let contents_trace = create_contents_tests::observe_before(world, rng, x, y, id, false);
    let city = world.name == "City of Gold" || context.has_city_of_gold;
    let mut surface = GroundSurface::Plain;
    let mut selected = None;
    let mut frozen = false;
    if object == "oIce" {
        frozen = rng.range(80) == 0;
    } else if object != "oBlock" {
        let (n, rolled) = GroundSurface::roll(rng, object, city);
        world
            .entity_mut(id)
            .unwrap()
            .data
            .insert("n".into(), f64::from(n));
        if object != "oDark" || world.name != "rIntro" {
            surface = rolled;
            if !surface.has_gold()
                && source_is_level(world)
                && x > 0
                && y > 0
                && x + 1 < world.width
                && y + 1 < world.height
            {
                selected = BuriedTreasure::roll(rng, object);
            }
        }
    }
    let parent = world.entity_mut(id).unwrap();
    parent.data.insert("terrain_initialized".into(), 1.);
    let created_flag = if is_lush {
        "source_ground_lush_created"
    } else {
        "source_room_terrain_created"
    };
    parent.data.insert(created_flag.into(), 1.);
    if object == "oBlock" && city {
        parent
            .text
            .insert("terrain_sprite".into(), "sGoldBlock".into());
    } else {
        surface.apply(parent, object);
    }
    let origin = Vec2::new(x as f64 * 16.0, y as f64 * 16.0);
    if let Some(treasure) = selected {
        treasure.spawn(world, rng, origin, context.has_spectacles, None);
    }
    if frozen {
        // Source Ice creates a live child without also storing a deferred caveman.
        crate::creation::spawn_generated_entity(world, rng, "oFrozenCaveman", origin);
    }
    #[cfg(test)]
    create_contents_tests::observe_after(world, rng, contents_trace);
    #[cfg(test)]
    synchronous_room_terrain_tests::observe_after(world, rng, trace);
}

#[derive(Clone, Copy)]
struct WallSides {
    up: bool,
    down: bool,
    left: bool,
    right: bool,
}

fn edge_sprite(object: &str, city: bool, sides: WallSides) -> Option<String> {
    let WallSides {
        up,
        down,
        left,
        right,
    } = sides;
    let name = match object {
        "oBrick" => match (up, down) {
            (false, false) => "sCaveUp2",
            (false, true) => "sCaveUp",
            (true, false) => "sBrickDown",
            _ => return None,
        },
        "oLush" => match (up, down) {
            (false, false) => "sLushUp2",
            (false, true) => "sLushUp",
            (true, false) => "sLushDown",
            _ => return None,
        },
        "oDark" => match (up, down) {
            (false, false) => "sDarkUp2",
            (false, true) => "sDarkUp",
            (true, false) => "sDarkDown",
            _ => return None,
        },
        "oTemple" => {
            let suffix = if !up {
                match (left, right, down) {
                    (false, false, false) => "Up6",
                    (false, false, true) => "Up5",
                    (false, true, false) => "Up7",
                    (false, true, true) => "Up3",
                    (true, false, false) => "Up8",
                    (true, false, true) => "Up4",
                    (true, true, false) => "Up2",
                    (true, true, true) => "Up",
                }
            } else if !down {
                "Down"
            } else {
                return None;
            };
            return Some(format!(
                "{}{}",
                if city { "sGTemple" } else { "sTemple" },
                suffix
            ));
        }
        "oIce" => match (up, down, left, right) {
            (false, false, false, false) => "sIceBlock",
            (false, true, false, false) => "sIceULR",
            (true, false, false, false) => "sIceDLR",
            (true, true, false, false) => "sIceLR",
            (false, false, _, false) => "sIceUDR",
            (false, true, _, false) => "sIceUR",
            (true, false, _, false) => "sIceDR",
            (true, true, _, false) => "sIceRight",
            (false, false, false, true) => "sIceUDL",
            (false, true, false, true) => "sIceUL",
            (true, false, false, true) => "sIceDL",
            (true, true, false, true) => "sIceLeft",
            (false, false, true, true) => "sIceUp2",
            (false, true, true, true) => "sIceUp",
            (true, false, true, true) => "sIceDown",
            _ => return None,
        },
        _ => return None,
    };
    Some(name.into())
}

/// Creation order is stable within this Rust port; it does not reproduce the
/// GameMaker interleaving of room creation and individual Create events.
#[cfg(test)]
pub(super) fn initialize(world: &mut World, rng: &mut Rng) {
    initialize_with_graphics(world, rng, true);
}

pub(super) fn initialize_custom(world: &mut World, rng: &mut Rng) {
    initialize_custom_with_context(world, rng, super::GenerationContext::default());
}

pub(super) fn initialize_custom_with_context(
    world: &mut World,
    rng: &mut Rng,
    context: super::GenerationContext,
) {
    // Classic runs each tile object's Create immediately from
    // scrCreateTileObj. Its RNG work therefore interleaves with neighboring
    // enemy and trap Create events in row-major room order.
    let mut births: Vec<_> = world
        .tiles
        .iter()
        .enumerate()
        .filter(|(_, tile)| tile.object == "oLava" || wall_family(&tile.object).is_some())
        .map(|(index, tile)| (tile.creation_serial, Instance::Tile(index)))
        .chain(
            world
                .entities
                .iter()
                .filter(|entity| entity.alive)
                .map(|entity| (entity.creation_serial, Instance::Entity(entity.id))),
        )
        .collect();
    births.sort_by_key(|(serial, _)| *serial);
    let city = world.name == "City of Gold";
    for (_, birth) in births {
        let creation_serial = match birth {
            Instance::Tile(index) => world.tiles[index].creation_serial,
            Instance::Entity(id) => {
                world
                    .entity(id)
                    .expect("custom Create birth remains live")
                    .creation_serial
            }
        };
        with_custom_create_prefix(world, creation_serial, |world| match birth {
            Instance::Tile(index) => {
                let x = index % world.width;
                let y = index / world.width;
                let object = world.tiles[index].object.as_str();
                if object == "oLava" {
                    let id = metadata(world, x, y);
                    create_lava(world.entity_mut(id).unwrap(), rng);
                } else {
                    create_terrain_tile(world, rng, x, y, context, city, Some(creation_serial));
                }
            }
            Instance::Entity(id) => {
                let Some(entity) = world.entity_mut(id) else {
                    return;
                };
                if entity.object == "oLava" {
                    create_lava(entity, rng);
                } else if let Some(family) = wall_family(&entity.object) {
                    initialize_custom_instance(world, rng, id, family, context);
                } else {
                    let is_item = crate::catalog::is_a(&entity.object, "oItem");
                    crate::creation::initialize_entity_local(world, rng, id);
                    if world.source_create_projection
                        && let Some(entity) = world.entity_mut(id)
                    {
                        crate::world_events::initialize_source_generated_create(entity);
                    }
                    if is_item {
                        crate::items::initialize_inherited_depth(
                            world.entity_mut(id).unwrap(),
                            context.has_spectacles,
                        );
                    }
                }
            }
        });
    }
}

/// Classic creates room instances one at a time. Hide prebuilt later births
/// while a custom-room Create callback probes the active world, then restore
/// their normal activity before the next birth is processed.
fn with_custom_create_prefix(
    world: &mut World,
    creation_serial: u64,
    create: impl FnOnce(&mut World),
) {
    struct FutureEntityActivity {
        restore_active: bool,
        suspended: bool,
    }

    let mut future_entities = FxHashMap::default();
    for entity in &world.entities {
        if entity.creation_serial > creation_serial {
            // The last future slot for an ID determines its restored value.
            future_entities.insert(
                entity.id,
                FutureEntityActivity {
                    restore_active: entity.engine_active,
                    suspended: false,
                },
            );
        }
    }
    // Both passes select the first stored slot for each ID, including dead
    // slots and slots before the cutoff. Create can change the storage order.
    if !future_entities.is_empty() {
        for entity in &mut world.entities {
            if let Some(activity) = future_entities.get_mut(&entity.id)
                && !activity.suspended
            {
                entity.engine_active = false;
                activity.suspended = true;
            }
        }
    }
    let future_tiles: Vec<_> = world
        .tiles
        .iter_mut()
        .enumerate()
        .filter(|(_, tile)| tile.creation_serial > creation_serial)
        .map(|(index, tile)| (index, std::mem::take(&mut tile.engine_active)))
        .collect();

    create(world);

    if !future_entities.is_empty() {
        for entity in &mut world.entities {
            if let Some(activity) = future_entities.remove(&entity.id) {
                entity.engine_active = activity.restore_active;
            }
        }
    }
    for (index, active) in future_tiles {
        world.tiles[index].engine_active = active;
    }
}

#[cfg(test)]
pub(super) fn initialize_with_graphics(world: &mut World, rng: &mut Rng, graphics_high: bool) {
    create_generated(world, rng);
    setup_generated(world, rng, graphics_high);
    finalize_generated(world, crate::GenerationRevision::HistoricalV1);
}

#[cfg(test)]
pub(super) fn create_generated(world: &mut World, rng: &mut Rng) {
    create_generated_with_context(world, rng, super::GenerationContext::default());
}

/// Generated terrain Create runs before scrEntityGen and SetupWalls.
pub(super) fn create_generated_with_context(
    world: &mut World,
    rng: &mut Rng,
    context: super::GenerationContext,
) {
    let city = world.name == "City of Gold";
    for y in 0..world.height {
        for x in 0..world.width {
            create_terrain_tile(world, rng, x, y, context, city, None);
        }
    }
    // oLava Create selects its spurt timer when the instance is created, before
    // population. Surface selection and its extra random roll belong later.
    visit_lava_in_storage_order(world, |world, instance| {
        let id = setup_state_id(world, instance);
        create_lava(world.entity_mut(id).unwrap(), rng);
    });
}

fn visit_lava_in_storage_order(world: &mut World, mut visit: impl FnMut(&mut World, Instance)) {
    for index in 0..world.width * world.height {
        if world.tiles[index].object == "oLava" {
            visit(world, Instance::Tile(index));
        }
    }
    let lava = world.snapshot_entity_ids(|entity| entity.alive && entity.object == "oLava");
    for id in lava {
        visit(world, Instance::Entity(id));
    }
}

fn create_terrain_tile(
    world: &mut World,
    rng: &mut Rng,
    x: usize,
    y: usize,
    context: super::GenerationContext,
    city: bool,
    custom_creation_serial: Option<u64>,
) {
    let Some(object) = wall_family(&world.tiles[y * world.width + x].object) else {
        return;
    };
    let custom = custom_creation_serial.is_some();
    let id = metadata(world, x, y);
    let parent = world.entity(id).unwrap();
    if parent.value("terrain_initialized") != 0.0 {
        return;
    }
    #[cfg(test)]
    let create_trace = create_contents_tests::observe_before(world, rng, x, y, id, custom);
    let origin = world.tile_origin(y * world.width + x);
    let mut explicit_sprite = parent.text.get("terrain_sprite").cloned();
    let source_boundary = parent.value("source_boundary") != 0.0;
    let mut surface = GroundSurface::Plain;
    let mut treasure = None;
    let mut frozen = false;
    if source_boundary {
        // SourceClassicV2 initializes generated boundaries synchronously in
        // `create_source_boundary_with_storage`, including their Create RNG
        // draws. This fallback is for legacy/preinitialized boundary metadata;
        // preserve its historical sprite behavior without replaying Create.
        if object == "oTemple" && city {
            explicit_sprite.get_or_insert_with(|| "sGTemple".into());
        }
    } else if object == "oIce" {
        if rng.chance(1, 80) {
            // FrozenCaveman Destroy releases this live caveman.
            if let Some(parent_serial) = custom_creation_serial {
                release_custom_frozen(world, rng, origin, parent_serial);
            } else {
                frozen = true;
            }
        }
    } else {
        (_, surface) = GroundSurface::roll(rng, object, city);
        if !surface.has_gold() && x > 0 && y > 0 && x + 1 < world.width && y + 1 < world.height {
            treasure = BuriedTreasure::roll(rng, object);
        }
    }
    if explicit_sprite.is_some() && surface != GroundSurface::City {
        surface = GroundSurface::Plain;
    }
    if custom {
        surface = GroundSurface::Plain;
        explicit_sprite = None;
    }
    let parent = world.entity_mut(id).unwrap();
    parent.sprite.clear();
    parent.data.insert("terrain_initialized".into(), 1.0);
    parent.text.insert(
        "terrain_sprite".into(),
        explicit_sprite.unwrap_or_else(|| surface.sprite(object)),
    );
    surface.record_gold(parent);
    if frozen {
        parent.data.insert("frozen_caveman".into(), 1.0);
        embed_treasure(parent, ("oCaveman", -8.0, -8.0), context.has_spectacles);
    } else if let Some(treasure) = treasure {
        if custom || matches!(object, "oLush" | "oTemple") {
            treasure.spawn(
                world,
                rng,
                origin,
                context.has_spectacles,
                custom_creation_serial,
            );
        } else {
            embed_treasure(parent, treasure.spawn_spec(), context.has_spectacles);
        }
    }
    #[cfg(test)]
    create_contents_tests::observe_after(world, rng, create_trace);
}

/// scrSetupWalls runs after population, so its probes see the solids/traps
/// population added or removed. Keep its initialization guard independent of
/// terrain Create to avoid rerolling buried contents while setting up edges.
#[cfg(test)]
pub(super) fn setup_generated(world: &mut World, rng: &mut Rng, graphics_high: bool) {
    setup_generated_with_revision(
        world,
        rng,
        graphics_high,
        crate::GenerationRevision::HistoricalV1,
        false,
    );
}

pub(super) fn setup_state_id(world: &mut World, instance: Instance) -> u64 {
    match instance {
        Instance::Tile(index) => metadata(world, index % world.width, index / world.width),
        Instance::Entity(id) => id,
    }
}

struct WallSetup {
    revision: GenerationRevision,
    city: bool,
    graphics_high: bool,
    bottom: f64,
}

impl WallSetup {
    fn run(&self, world: &mut World, rng: &mut Rng, cemetery: bool) {
        if self.revision == GenerationRevision::HistoricalV1 {
            for index in 0..world.width * world.height {
                if let Some(family) = wall_family(&world.tiles[index].object) {
                    let origin = world.tile_origin(index);
                    self.setup_parent(world, rng, family, Instance::Tile(index), origin);
                }
            }
        } else {
            // Each family has no descendants, and its setup spawns only other families.
            for family in WALL_FAMILIES {
                let selection = Selection::Exact(family);
                for receiver in receivers::collect(world, selection, Activity::Active) {
                    if let Some(origin) = receiver.live_origin(world, selection, Activity::Active) {
                        self.setup_parent(world, rng, family, receiver.instance, origin);
                    }
                }
            }
        }
        setup_fake_temple(world, rng, self.city, self.graphics_high, self.revision);
        super::water::setup_with_revision(world, rng, self.revision);
        setup_lava_surfaces(world, rng, self.revision);

        // Historical layouts skip both canopy phases, even with imported canonical RNG state.
        let source = self.revision == GenerationRevision::SourceClassicV2;
        if source {
            super::canopy::vines(world);
        }
        super::blocks::setup(world, rng, self.revision);
        if source {
            super::canopy::trees_and_branches(world, rng, cemetery);
        }
    }

    fn sides(&self, world: &World, family: &str, instance: Instance, origin: Vec2) -> WallSides {
        let touches = |object: &str, dx: i32, dy: i32| {
            let point = Vec2::new(
                origin.x + f64::from(dx) * 16.0,
                origin.y + f64::from(dy) * 16.0,
            );
            if let (GenerationRevision::HistoricalV1, Instance::Tile(index)) =
                (self.revision, instance)
            {
                let x = (index % world.width) as i32 + dx;
                let y = (index / world.width) as i32 + dy;
                world.tile(x, y).is_some_and(|tile| tile.object == object)
                    || (object == "oTempleFake"
                        && world
                            .live_named(object)
                            .any(|entity| entity.sprite_bounds().contains(point)))
            } else {
                source_point_family(world, point, object)
            }
        };
        let connected = |dx, dy| {
            touches(family, dx, dy)
                || match family {
                    "oBrick" => touches("oHardBlock", dx, dy),
                    // Temple checks Fake below when deciding whether the upper edge joins.
                    "oTemple" => touches("oTempleFake", dx, dy.abs()),
                    _ => false,
                }
        };
        let boundary = family != "oIce";
        WallSides {
            up: (boundary && origin.y == 0.0) || connected(0, -1),
            down: (boundary && origin.y >= self.bottom) || connected(0, 1),
            left: connected(-1, 0),
            right: connected(1, 0),
        }
    }

    fn setup_parent(
        &self,
        world: &mut World,
        rng: &mut Rng,
        family: &str,
        instance: Instance,
        origin: Vec2,
    ) {
        let id = setup_state_id(world, instance);
        if world.entity(id).unwrap().value("terrain_setup_initialized") != 0.0 {
            return;
        }
        let source = self.revision == GenerationRevision::SourceClassicV2;
        let sides = self.sides(world, family, instance, origin);
        let entity = world.entity_mut(id).unwrap();
        if source {
            for (name, value) in [
                ("up", sides.up),
                ("down", sides.down),
                ("left", sides.left),
                ("right", sides.right),
            ] {
                entity.data.insert(name.into(), f64::from(value));
            }
        }
        if let Some(edge) = edge_sprite(family, self.city, sides) {
            match instance {
                Instance::Tile(_) => {
                    entity.text.insert("terrain_sprite".into(), edge);
                }
                // Updating the real sprite also updates the live bbox.
                Instance::Entity(_) => entity.sprite = edge,
            }
            // Destroy reads the current sprite. Exposed edges replace Create's gold.
            if !(family == "oTemple" && self.city) {
                entity.data.remove("gold_chunks");
                entity.data.remove("gold_nuggets");
            }
        }
        entity.data.insert("terrain_setup_initialized".into(), 1.0);
        if self.graphics_high {
            setup_fringe(world, rng, family, origin, sides, self.revision);
        }
        if family == "oIce" && !sides.down && rng.chance(1, 20) {
            let below = Vec2::new(origin.x, origin.y + 16.0);
            if !wall_solid_point(world, below, self.revision) {
                let child = world.spawn("oIceBottom", below);
                let icicle = world.entity_mut(child).unwrap();
                if source {
                    crate::world_events::initialize_source_drawn_sprite_create(icicle);
                }
                icicle
                    .data
                    .insert("drip_alarm".into(), f64::from(20 + rng.range(381)));
            }
        }
    }
}

fn wall_solid_point(world: &World, point: Vec2, revision: GenerationRevision) -> bool {
    match revision {
        GenerationRevision::SourceClassicV2 => source_point_family(world, point, "oSolid"),
        GenerationRevision::HistoricalV1 => world.solid_point_except(point, 0),
    }
}

pub(super) fn setup_generated_with_revision(
    world: &mut World,
    rng: &mut Rng,
    graphics_high: bool,
    revision: GenerationRevision,
    cemetery: bool,
) {
    let city = world.name == "City of Gold";
    let bottom = if world.area == crate::model::Area::Boss {
        864.
    } else if world.name == "Lake" {
        656.
    } else {
        528.
    };
    WallSetup {
        revision,
        city,
        graphics_high,
        bottom,
    }
    .run(world, rng, cemetery);
}

pub(super) enum LoadedSourceRoom {
    Custom,
    Authored { city_of_gold: bool },
}

pub(super) fn setup_loaded_source_walls(
    world: &mut World,
    rng: &mut Rng,
    room: LoadedSourceRoom,
    graphics_high: bool,
    cemetery: bool,
) {
    let (bottom, city) = match room {
        LoadedSourceRoom::Custom => (528.0, false),
        LoadedSourceRoom::Authored { city_of_gold } => (224.0, city_of_gold),
    };
    for receiver in receivers::collect(world, Selection::Exact("oLava"), Activity::All) {
        let id = setup_state_id(world, receiver.instance);
        create_lava(
            world.entity_mut(id).expect("loaded Lava Create receiver"),
            rng,
        );
    }
    WallSetup {
        revision: GenerationRevision::SourceClassicV2,
        city,
        graphics_high,
        bottom,
    }
    .run(world, rng, cemetery);
}

fn setup_lava_surfaces(world: &mut World, rng: &mut Rng, revision: GenerationRevision) {
    if revision == GenerationRevision::SourceClassicV2 {
        let lava = receivers::collect(world, Selection::Family("oLava"), Activity::Active);
        for receiver in lava {
            let id = setup_state_id(world, receiver.instance);
            let (origin, is_metadata) = match receiver.instance {
                Instance::Tile(_) => (receiver.origin, true),
                Instance::Entity(id) => (world.entity(id).unwrap().pos, false),
            };
            let exposed = lava_exposed(world, origin, revision);
            setup_lava(world.entity_mut(id).unwrap(), rng, exposed, is_metadata);
        }
    } else {
        visit_lava_in_storage_order(world, |world, instance| {
            let (origin, is_metadata) = match instance {
                Instance::Tile(index) => (world.tile_origin(index), true),
                Instance::Entity(id) => (world.entity(id).unwrap().pos, false),
            };
            let exposed = lava_exposed(world, origin, revision);
            let id = setup_state_id(world, instance);
            setup_lava(world.entity_mut(id).unwrap(), rng, exposed, is_metadata);
        });
    }
}

/// scrInitLevel propagates surface sprites after background details and
/// post-generation cleanup, rather than as part of scrSetupWalls itself.
pub(super) fn finalize_generated(world: &mut World, revision: GenerationRevision) {
    super::water::propagate_surface(world, revision == GenerationRevision::SourceClassicV2);
}

/// Source tile_add decorations use background pixel rectangles, not sprites.
pub(super) fn decoration(
    world: &mut World,
    background: &str,
    origin: Vec2,
    source_x: f64,
    size: f64,
    depth: f64,
) {
    let id = world.spawn("oGenerationDecoration", origin);
    let entity = world.entity_mut(id).unwrap();
    entity.sprite = background.into();
    for (key, value) in [
        ("decoration", 1.0),
        ("source_x", source_x),
        ("source_y", 0.0),
        ("source_w", size),
        ("source_h", size),
        ("depth", depth),
    ] {
        entity.data.insert(key.into(), value);
    }
}

fn setup_fringe(
    world: &mut World,
    rng: &mut Rng,
    object: &str,
    origin: Vec2,
    sides: WallSides,
    revision: GenerationRevision,
) {
    if !sides.up
        && let Some((background, source_x)) = roll_top_fringe(rng, object)
    {
        let above = Vec2::new(origin.x, origin.y - 16.0);
        decoration(world, background, above, source_x, 16.0, 3.0);
    }
    if object != "oLush" || sides.down {
        return;
    }
    let below = Vec2::new(origin.x, origin.y + 16.0);
    if !wall_solid_point(world, below, revision)
        && let Some(source_x) = [48.0, 64.0].into_iter().find(|_| rng.chance(1, 12))
    {
        decoration(world, "bgCaveTop2", below, source_x, 16.0, 3.0);
    }
}

fn roll_top_fringe(rng: &mut Rng, object: &str) -> Option<(&'static str, f64)> {
    let background = match object {
        "oBrick" => "bgCaveTop",
        "oLush" if rng.chance(1, 8) => return Some(("bgCaveTop2", 32.0)),
        "oLush" => "bgCaveTop2",
        "oDark" => "bgCaveTop3",
        "oTemple" => {
            let source_x = [0.0, 16.0].into_iter().find(|_| rng.chance(1, 4))?;
            return Some(("bgCaveTop4", source_x));
        }
        _ => return None,
    };
    let source_x = if rng.chance(2, 3) { 0.0 } else { 16.0 };
    Some((background, source_x))
}

fn setup_fake_temple(
    world: &mut World,
    rng: &mut Rng,
    city: bool,
    graphics_high: bool,
    revision: GenerationRevision,
) {
    let source = revision == GenerationRevision::SourceClassicV2;
    let ids = world.snapshot_entity_ids(|entity| {
        entity.alive
            && entity.object == "oTempleFake"
            && (!source || entity.engine_active)
            && entity.value("fake_setup_initialized") == 0.0
    });
    for id in ids {
        let origin = world.entity(id).unwrap().pos;
        let connected = |point: Vec2| {
            if source {
                world.point_family_active(point, "oTemple")
                    || world.point_family_active(point, "oTempleFake")
            } else {
                world.tiles_point(point, "oTemple")
                    || world.tiles_point(point, "oTempleFake")
                    || world.entities.iter().any(|entity| {
                        entity.alive
                            && matches!(entity.object.as_str(), "oTemple" | "oTempleFake")
                            && entity.sprite_bounds().contains(point)
                    })
            }
        };
        let sides = WallSides {
            up: origin.y == 0.0 || connected(Vec2::new(origin.x, origin.y - 16.0)),
            down: connected(Vec2::new(origin.x, origin.y + 16.0)),
            left: connected(Vec2::new(origin.x - 16.0, origin.y)),
            right: connected(Vec2::new(origin.x + 16.0, origin.y)),
        };
        if city && graphics_high {
            setup_fringe(world, rng, "oTemple", origin, sides, revision);
        }
        let sprite = edge_sprite("oTemple", city, sides);
        let entity = world.entity_mut(id).unwrap();
        if let Some(sprite) = sprite {
            entity.sprite = sprite;
        }
        entity.data.insert("fake_setup_initialized".into(), 1.0);
    }
}

fn release_custom_frozen(world: &mut World, rng: &mut Rng, origin: Vec2, after_serial: u64) {
    // scrCreateTileObj destroys its freshly created FrozenCaveman. In
    // rLoadLevel cleanSolids is false, so that Destroy event releases a live,
    // stunned caveman; there is no frozen overlay left in the custom room.
    // `instance_create` runs the full child Create chain; custom SourceClassic
    // rooms need that projection even though population cannot dispatch via
    // Game::spawn. Keep HistoricalV1's old raw-spawn behavior unchanged.
    let id = if world.source_create_projection {
        crate::creation::spawn_generated_entity(world, rng, "oCaveman", origin)
    } else {
        world.spawn("oCaveman", origin)
    };
    insert_birth_after(world, id, after_serial);
    let caveman = world.entity_mut(id).unwrap();
    caveman.data.insert("invincible".into(), 20.0);
    caveman.state = 98;
    caveman.timer = caveman.value("stun_time") as u32;
}

/// GameMaker runs the Ice Create and its Destroy-created CaveMan before it
/// creates the next row-major map cell. The custom World already contains all
/// authored cells here, so insert this nested birth into the parent's slot.
fn insert_birth_after(world: &mut World, id: u64, after_serial: u64) {
    let Some(child_serial) = world.entity(id).map(|entity| entity.creation_serial) else {
        return;
    };
    for tile in &mut world.tiles {
        if tile.creation_serial > after_serial && tile.creation_serial < child_serial {
            tile.creation_serial = tile.creation_serial.saturating_add(1);
        }
    }
    for entity in &mut world.entities {
        if entity.id != id
            && entity.creation_serial > after_serial
            && entity.creation_serial < child_serial
        {
            entity.creation_serial = entity.creation_serial.saturating_add(1);
        }
    }
    if let Some(child) = world.entity_mut(id) {
        child.creation_serial = after_serial.saturating_add(1);
    }
}

// Deferred Destroy births keep any treasure already supplied by the room.
fn embed_treasure(parent: &mut Entity, (object, dx, dy): (&str, f64, f64), has_spectacles: bool) {
    if parent.text.contains_key("treasure") {
        return;
    }
    parent.data.insert("embedded_treasure".into(), 1.0);
    parent.data.insert("treasure_dx".into(), dx);
    parent.data.insert("treasure_dy".into(), dy);
    if crate::catalog::is_a(object, "oItem") {
        parent
            .data
            .insert("create_has_spectacles".into(), f64::from(has_spectacles));
    }
    parent.text.insert("treasure".into(), object.into());
}

fn initialize_custom_instance(
    world: &mut World,
    rng: &mut Rng,
    id: u64,
    object: &str,
    context: super::GenerationContext,
) {
    // Custom compound symbols can overlap static terrain with pools or room
    // borders. Those additional terrain instances live outside tile storage
    // but still execute the same source Create events.
    let Some(entity) = world.entity(id) else {
        return;
    };
    if entity.value("terrain_initialized") != 0.0 {
        return;
    }
    let origin = entity.pos;
    let creation_serial = entity.creation_serial;
    if object == "oIce" {
        if rng.chance(1, 80) {
            release_custom_frozen(world, rng, origin, creation_serial);
        }
    } else {
        let (_, surface) = GroundSurface::roll(rng, object, false);
        if !surface.has_gold()
            && inside_room_boundary(world, origin)
            && let Some(treasure) = BuriedTreasure::roll(rng, object)
        {
            treasure.spawn(
                world,
                rng,
                origin,
                context.has_spectacles,
                Some(creation_serial),
            );
        }
    }
    let entity = world.entity_mut(id).unwrap();
    entity.data.insert("terrain_initialized".into(), 1.0);
    entity.sprite = format!("s{}", &object[1..]);
}

fn lava_exposed(world: &World, origin: Vec2, revision: GenerationRevision) -> bool {
    // scrSetupWalls probes the original instance origin, not its tile center.
    // oLava itself inherits oWater, so this also suppresses buried lava layers.
    let above = Vec2::new(origin.x, origin.y - 16.0);
    let solid_above = wall_solid_point(world, above, revision);
    let water_above = if revision == GenerationRevision::SourceClassicV2 {
        world.point_family_active(above, "oWater")
    } else {
        world.tiles_point(above, "oWater")
            || world.entities.iter().any(|entity| {
                entity.alive
                    && crate::catalog::is_a(&entity.object, "oWater")
                    && entity.sprite_bounds().contains(above)
            })
    };
    !solid_above && !water_above
}

fn setup_lava(entity: &mut Entity, rng: &mut Rng, exposed: bool, metadata: bool) {
    if entity.value("lava_setup_initialized") != 0.0 {
        return;
    }
    create_lava(entity, rng);
    let explicit_spurt = entity.value("lava_explicit_spurt") != 0.0;
    if exposed && !explicit_spurt && rng.chance(1, 4) {
        entity.data.insert("spurt".into(), 1.0);
    }
    let sprite = if exposed { "sLavaTop" } else { "sLava" };
    if metadata {
        entity.text.insert("terrain_sprite".into(), sprite.into());
    } else {
        entity.sprite = sprite.into();
    }
    entity.data.insert("lava_setup_initialized".into(), 1.0);
}

fn create_lava(entity: &mut Entity, rng: &mut Rng) {
    if entity.value("lava_initialized") == 0.0 {
        // Preserve authored overrides across the separated Create/setup calls;
        // Create's own default `spurt = false` is not an authored override.
        if entity.data.contains_key("spurt") {
            entity.data.insert("lava_explicit_spurt".into(), 1.0);
        }
        let time = *entity
            .data
            .entry("spurt_time".into())
            .or_insert_with(|| 100.0 + f64::from(rng.range(201)));
        entity.data.entry("spurt_counter".into()).or_insert(time);
        entity.data.entry("spurt".into()).or_insert(0.0);
        entity.data.insert("lava_initialized".into(), 1.0);
        entity.animation = 0.0;
    }
}

/// Authored room Lava runs its concrete source Create synchronously with the
/// other room instances, before the room's `oBricks` SetupWalls callback.
pub(super) fn initialize_authored_lava_create(world: &mut World, rng: &mut Rng, id: u64) {
    let time = 100.0 + f64::from(rng.range(201));
    initialize_source_lava_create(
        world.entity_mut(id).expect("authored Lava Create receiver"),
        time,
    );
}

#[cfg(test)]
#[path = "terrain_setup_order_tests.rs"]
mod setup_order_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Area;

    #[test]
    fn lava_solid_probe_uses_source_family_but_preserves_historical_adapter() {
        let mut world = World::new(8, 8, Area::Mines, 1);
        let crate_id = world.spawn("oPushBlock", Vec2::new(32.0, 32.0));
        world.entity_mut(crate_id).unwrap().held = true;
        let lava_origin = Vec2::new(32.0, 48.0);

        assert!(world.solid_point_active(
            Vec2::new(32.0, 32.0),
            crate::CollisionPrecision::BoundingBox,
            None,
        ));
        assert!(!lava_exposed(
            &world,
            lava_origin,
            crate::GenerationRevision::SourceClassicV2,
        ));
        assert!(lava_exposed(
            &world,
            lava_origin,
            crate::GenerationRevision::HistoricalV1,
        ));
    }

    #[test]
    fn mines_population_before_block_promotion_is_independent_of_graphics_rng() {
        let source = include_str!(
            "../../../../references/classic-1.1/Scripts/Level Generation/scrInitLevel.gml"
        );
        let population = source.find("scrEntityGen();").unwrap();
        let walls = source.find("scrSetupWalls(864)").unwrap();
        let details = source.find("if (global.graphicsHigh)").unwrap();
        let surface = source.find("scrCheckWaterTop();").unwrap();
        assert!(population < walls && walls < details && details < surface);

        let walls_source = include_str!(
            "../../../../references/classic-1.1/Scripts/Level Generation/scrSetupWalls.gml"
        );
        let graphics = walls_source.find("if (global.graphicsHigh)").unwrap();
        let fringe_roll = walls_source[graphics..].find("rand(1,3)").unwrap() + graphics;
        let blocks = walls_source.find("with oBlock").unwrap();
        assert!(graphics < fringe_roll && fringe_roll < blocks);

        let generate_arm = |flags: &std::collections::BTreeSet<String>| {
            use super::super::blocks::TRACE;
            TRACE.with(|trace| *trace.borrow_mut() = Some(Vec::new()));
            let world = crate::generation::generate(&mut Rng::new(42), 1, flags);
            let mut traces = TRACE.with(|trace| trace.borrow_mut().take().unwrap());
            assert_eq!(traces.len(), 1);
            let trace = traces.pop().unwrap();
            super::super::blocks::tests::assert_source_outcome(&world, &trace);
            (world, trace.before)
        };
        let (high, high_before_promotion) = generate_arm(&Default::default());
        let (low, low_before_promotion) =
            generate_arm(&["low_graphics".into()].into_iter().collect());
        let actors = |world: &World| {
            world
                .entities
                .iter()
                .filter(|entity| {
                    !matches!(
                        entity.object.as_str(),
                        "oTerrainMetadata" | "oGenerationDecoration" | "oIceBottom"
                    )
                })
                .map(|entity| {
                    (
                        entity.object.clone(),
                        entity.pos,
                        entity.sprite.clone(),
                        entity.state,
                        entity.timer,
                    )
                })
                .collect::<Vec<_>>()
        };
        assert_eq!(
            actors(&high_before_promotion),
            actors(&low_before_promotion),
            "Mines enemy/treasure population precedes graphics and Block promotion"
        );
        let decorations = |world: &World| world.stored_named("oGenerationDecoration").count();
        assert!(decorations(&high) > decorations(&low));
    }

    #[test]
    fn create_phase_keeps_source_gold_until_setup_without_fringe_draws() {
        let seed = (0..64)
            .find(|&seed| {
                let mut source_rng = Rng::new(seed);
                source_rng.range(10);
                1 + source_rng.range(100) < 20
            })
            .unwrap();
        let mut source_rng = Rng::new(seed);
        source_rng.range(10);
        source_rng.range(100);
        let mut world = World::new(3, 3, Area::Mines, 1);
        world.set_tile(1, 1, "oBrick");
        let mut actual = Rng::new(seed);
        create_generated(&mut world, &mut actual);
        let id = metadata(&mut world, 1, 1);
        let brick = world.entity(id).unwrap();
        assert_eq!(brick.text["terrain_sprite"], "sBrickGold");
        assert_eq!(brick.value("gold_chunks"), 3.0);
        assert_eq!(brick.value("terrain_setup_initialized"), 0.0);
        assert!(!world.has_stored("oGenerationDecoration"));
        assert_eq!(actual.next_u64(), source_rng.next_u64());
        setup_generated(&mut world, &mut actual, false);
        let brick = world.entity(id).unwrap();
        assert_eq!(brick.text["terrain_sprite"], "sCaveUp2");
        assert_eq!(brick.value("gold_chunks"), 0.0);
        assert_eq!(brick.value("terrain_initialized"), 1.0);
        assert_eq!(brick.value("terrain_setup_initialized"), 1.0);
    }

    #[test]
    fn setup_observes_terrain_changes_since_create_and_preserves_metadata() {
        let mut world = World::new(5, 5, Area::Mines, 1);
        for y in 1..=3 {
            world.set_tile(2, y, "oBrick");
        }
        let id = metadata(&mut world, 2, 2);
        let brick = world.entity_mut(id).unwrap();
        brick.data.insert("invincible".into(), 1.0);
        brick.text.insert("treasure".into(), "oRubyBig".into());
        let mut rng = Rng::new(4);
        create_generated(&mut world, &mut rng);
        assert!(!world.entity(id).unwrap().text["terrain_sprite"].starts_with("sCave"));
        // A population operation removes the neighbor before SetupWalls.
        world.set_tile(2, 1, "");
        setup_generated(&mut world, &mut rng, false);
        let brick = world.entity(id).unwrap();
        assert_eq!(brick.text["terrain_sprite"], "sCaveUp");
        assert_eq!(brick.text["treasure"], "oRubyBig");
        assert_eq!(brick.value("invincible"), 1.0);
        assert_eq!(
            world.entities.iter().filter(|e| e.id == id).count(),
            1,
            "phase changes must retain metadata identity"
        );
    }

    #[test]
    fn lava_create_timer_precedes_population_and_surface_setup() {
        let mut world = World::new(5, 5, Area::Temple, 13);
        let id = world.spawn("oLava", Vec2::new(16.0, 32.0));
        let mut actual = Rng::new(42);
        let mut source_rng = Rng::new(42);
        let time = 100.0 + f64::from(source_rng.range(201));
        create_generated(&mut world, &mut actual);
        let lava = world.entity(id).unwrap();
        assert_eq!(lava.sprite, "sLava");
        assert_eq!(lava.value("spurt_time"), time);
        assert_eq!(lava.value("lava_setup_initialized"), 0.0);
        assert_eq!(actual.next_u64(), source_rng.next_u64());
        // A solid created by population covers the lava before SetupWalls.
        world.spawn("oPushBlock", Vec2::new(16.0, 16.0));
        setup_generated(&mut world, &mut actual, false);
        let lava = world.entity(id).unwrap();
        assert_eq!(lava.sprite, "sLava");
        assert_eq!(lava.value("spurt_time"), time);
        assert_eq!(lava.value("spurt"), 0.0);
        assert_eq!(lava.value("lava_setup_initialized"), 1.0);
    }

    #[test]
    fn horizontal_surface_propagation_waits_for_final_phase() {
        let mut world = World::new(12, 12, Area::Jungle, 5);
        let open = world.spawn("oWaterSwim", Vec2::new(64.0, 80.0));
        let covered = world.spawn("oWaterSwim", Vec2::new(80.0, 80.0));
        world.set_tile(5, 4, "oLush");
        let mut rng = Rng::new(1);
        create_generated(&mut world, &mut rng);
        assert_eq!(world.entity(open).unwrap().sprite, "sWater");
        setup_generated(&mut world, &mut rng, false);
        assert_eq!(world.entity(open).unwrap().sprite, "sWaterTop");
        assert_eq!(world.entity(covered).unwrap().sprite, "sWater");
        finalize_generated(&mut world, crate::GenerationRevision::HistoricalV1);
        assert_eq!(world.entity(covered).unwrap().sprite, "sWaterTop");
    }

    #[test]
    fn fake_temple_keeps_source_gold_edge_and_covered_base_sprite_rules() {
        for city in [false, true] {
            for covered in [false, true] {
                let mut world = World::new(5, 5, Area::Temple, 13);
                let id = world.spawn("oTempleFake", Vec2::new(32.0, 32.0));
                if covered {
                    world.set_tile(2, 1, "oTemple");
                    world.set_tile(2, 3, "oTemple");
                }
                let mut actual = Rng::new(42);
                let mut expected = actual.clone();
                setup_fake_temple(
                    &mut world,
                    &mut actual,
                    city,
                    false,
                    crate::GenerationRevision::SourceClassicV2,
                );
                assert_eq!(
                    actual.range(100000),
                    expected.range(100000),
                    "low graphics must consume no fringe RNG"
                );
                let entity = world.entity(id).unwrap();
                assert_eq!(
                    entity.sprite,
                    if covered {
                        "sTemple"
                    } else if city {
                        "sGTempleUp6"
                    } else {
                        "sTempleUp6"
                    }
                );
                assert!(!entity.solid);
            }
        }
        // Normal fake temple never adds fringes, even at high graphics.
        let mut world = World::new(5, 5, Area::Temple, 13);
        world.spawn("oTempleFake", Vec2::new(32.0, 32.0));
        let mut actual = Rng::new(42);
        let mut expected = actual.clone();
        setup_fake_temple(
            &mut world,
            &mut actual,
            false,
            true,
            crate::GenerationRevision::SourceClassicV2,
        );
        assert_eq!(actual.range(100000), expected.range(100000));
        assert!(!world.entities.iter().any(|e| e.sprite == "bgCaveTop4"));
    }

    #[test]
    fn fake_temple_source_setup_skips_inactive_receivers() {
        let mut world = World::new(5, 5, Area::Temple, 13);
        let id = world.spawn("oTempleFake", Vec2::new(32.0, 32.0));
        world.entity_mut(id).unwrap().engine_active = false;
        let sprite = world.entity(id).unwrap().sprite.clone();

        setup_fake_temple(
            &mut world,
            &mut Rng::new(42),
            false,
            true,
            crate::GenerationRevision::SourceClassicV2,
        );

        let fake = world.entity(id).unwrap();
        assert_eq!(fake.sprite, sprite);
        assert_eq!(fake.value("fake_setup_initialized"), 0.0);
    }

    #[test]
    fn lava_setup_uses_source_origins_water_ancestry_and_dynamic_solid_masks() {
        for blocker in ["oBrick", "oWaterSwim", "oPushBlock", "oLava"] {
            let mut world = World::new(4, 4, Area::Temple, 13);
            let lava = world.spawn("oLava", Vec2::new(16.0, 32.0));
            if matches!(blocker, "oBrick" | "oWaterSwim") {
                world.set_tile(1, 1, blocker);
            } else {
                world.spawn(blocker, Vec2::new(16.0, 16.0));
            }
            initialize(&mut world, &mut Rng::new(42));
            let lava = world.entity(lava).unwrap();
            assert_eq!(lava.sprite, "sLava", "blocker {blocker}");
            assert_eq!(lava.value("spurt"), 0.0);
            assert!((100.0..=300.0).contains(&lava.value("spurt_time")));
            assert_eq!(lava.value("spurt_counter"), lava.value("spurt_time"));
        }
    }

    #[test]
    fn exposed_lava_uses_source_spurt_roll_and_preserves_explicit_state() {
        let mut spurts = 0;
        for seed in 0..64 {
            let mut world = World::new(4, 4, Area::Temple, 13);
            let id = world.spawn("oLava", Vec2::new(16.0, 32.0));
            let mut expected = Rng::new(seed);
            let time = 100.0 + f64::from(expected.range(201));
            let spurt = expected.chance(1, 4);
            initialize(&mut world, &mut Rng::new(seed));
            let lava = world.entity(id).unwrap();
            assert_eq!(lava.sprite, "sLavaTop");
            assert_eq!(lava.value("spurt_time"), time);
            assert_eq!(lava.value("spurt"), f64::from(spurt));
            spurts += usize::from(spurt);
            let previous = serde_json::to_string(&world).unwrap();
            initialize(&mut world, &mut Rng::new(999));
            assert_eq!(serde_json::to_string(&world).unwrap(), previous);
        }
        assert!(spurts > 0 && spurts < 64);
        let mut world = World::new(4, 4, Area::Temple, 13);
        world.set_tile(1, 2, "oLava");
        let id = metadata(&mut world, 1, 2);
        let lava = world.entity_mut(id).unwrap();
        lava.data.insert("spurt".into(), 1.0);
        lava.data.insert("spurt_time".into(), 123.0);
        lava.data.insert("spurt_counter".into(), 7.0);
        initialize(&mut world, &mut Rng::new(42));
        let lava = world.entity(id).unwrap();
        assert_eq!(lava.text["terrain_sprite"], "sLavaTop");
        assert_eq!(lava.value("spurt"), 1.0);
        assert_eq!(lava.value("spurt_time"), 123.0);
        assert_eq!(lava.value("spurt_counter"), 7.0);
    }

    #[test]
    fn source_custom_lava_setup_assigns_spurts_in_mixed_birth_order() {
        use crate::{Game, RulesPreset};

        let mut level = crate::level::Level::default();
        for (x, y, symbol) in [(0, 1, '{'), (1, 1, 'l'), (4, 1, 'l')] {
            level.set_tile(x, y, symbol).unwrap();
        }
        let mut game = Game::shell(0, RulesPreset::Classic);
        game.load_custom(&level, "mixed-lava-order", "");

        let entity_lava = game
            .world
            .entities
            .iter()
            .find(|entity| {
                entity.alive && entity.object == "oLava" && entity.pos == Vec2::new(32.0, 32.0)
            })
            .expect("the overlapping Lava remains an instance");
        let tile_index = 2 * game.world.width + 5;
        let tile = &game.world.tiles[tile_index];
        assert_eq!(tile.object, "oLava");
        assert!(entity_lava.creation_serial < tile.creation_serial);
        let tile_lava = game
            .world
            .entities
            .iter()
            .find(|entity| {
                entity.alive
                    && entity.object == "oTerrainMetadata"
                    && entity.pos == Vec2::new(88.0, 40.0)
            })
            .expect("tile Lava metadata");

        // Classic's single `with oLava` SetupWalls traversal follows mixed
        // birth order, so the first exposed instance receives the first roll.
        assert_eq!(entity_lava.sprite, "sLavaTop");
        assert_eq!(tile_lava.text.get("terrain_sprite").unwrap(), "sLavaTop");
        assert_eq!(entity_lava.value("spurt"), 1.0);
        assert_eq!(tile_lava.value("spurt"), 0.0);
        assert_eq!(entity_lava.value("spurt_time"), 100.0);
        assert_eq!(tile_lava.value("spurt_time"), 106.0);
    }

    #[test]
    fn generated_olmec_lava_preserves_source_ordered_surfaces_and_spurts() {
        let world = crate::generation::generate(&mut Rng::new(42), 16, &Default::default());
        let lava: Vec<_> = world.stored_named("oLava").collect();
        assert_eq!(lava.len(), 240);
        assert!(
            lava.iter()
                .filter(|entity| entity.pos.y == 768.0)
                .any(|entity| entity.value("spurt") == 1.0)
        );
        // rOlmec.xml creates (640,768) before (640,784). scrSetupWalls changes
        // the first instance to sLavaTop, whose cached aggregate bbox still
        // contains the collision_point at y=768. The lower lava therefore sees
        // that water-family instance above it and remains covered.
        let at = |x, y| {
            lava.iter()
                .find(|entity| entity.pos == Vec2::new(x, y))
                .unwrap()
        };
        assert_eq!(at(640.0, 784.0).sprite, "sLava");
        assert_eq!(at(640.0, 784.0).value("spurt"), 0.0);
        assert_eq!(at(624.0, 784.0).sprite, "sLava");

        // scrCheckWaterTop later propagates the surface horizontally. It can
        // spread across a row, but does not propagate into this covered row.
        assert_eq!(at(16.0, 784.0).sprite, "sLava");
        for entity in lava {
            assert_eq!(entity.value("lava_initialized"), 1.0);
            if entity.value("spurt") == 1.0 {
                assert_eq!(entity.sprite, "sLavaTop");
            }
        }
    }

    #[test]
    fn city_edges_keep_gold_and_existing_treasure_metadata() {
        let mut w = World::new(3, 3, Area::Temple, 15);
        w.name = "City of Gold".into();
        w.set_tile(1, 1, "oTemple");
        let id = metadata(&mut w, 1, 1);
        w.entity_mut(id)
            .unwrap()
            .text
            .insert("treasure".into(), "oRubyBig".into());
        initialize(&mut w, &mut Rng::new(0));
        let e = w.entity(id).unwrap();
        assert_eq!(e.value("gold_chunks"), 3.0);
        assert_eq!(e.value("gold_nuggets"), 1.0);
        assert_eq!(e.text["treasure"], "oRubyBig");
        assert_eq!(e.text["terrain_sprite"], "sGTempleUp6");
        assert_eq!(
            w.entities
                .iter()
                .filter(|e| e.object == "oTerrainMetadata")
                .count(),
            1
        );
        let previous = serde_json::to_string(&w).unwrap();
        initialize(&mut w, &mut Rng::new(100));
        assert_eq!(serde_json::to_string(&w).unwrap(), previous);
    }
}

#[cfg(test)]
#[path = "terrain_create_contents_tests.rs"]
mod create_contents_tests;

#[cfg(test)]
pub(super) fn observe_init_cleanup(world: &World, after: bool) {
    create_contents_tests::observe_init_cleanup(world, after);
}

#[cfg(test)]
#[path = "synchronous_room_terrain_tests.rs"]
mod synchronous_room_terrain_tests;

#[cfg(test)]
#[path = "lava_source_birth_tests.rs"]
pub(super) mod lava_source_birth_tests;

#[cfg(test)]
mod custom_create_prefix_tests {
    use super::*;
    use crate::Area;

    fn frog_create_with_water_order(water_first: bool) -> bool {
        let mut world = World::new(8, 8, Area::Jungle, 5);
        let pos = Vec2::new(32.0, 32.0);
        let (frog, creation_serial) = if water_first {
            world.spawn("oWaterSwim", pos);
            let frog = world.spawn("oFrog", pos);
            let serial = world.entity(frog).unwrap().creation_serial;
            (frog, serial)
        } else {
            let frog = world.spawn("oFrog", pos);
            let serial = world.entity(frog).unwrap().creation_serial;
            world.spawn("oWaterSwim", pos);
            (frog, serial)
        };
        let mut rng = Rng::new(7);

        with_custom_create_prefix(&mut world, creation_serial, |world| {
            crate::creation::initialize_entity_local(world, &mut rng, frog);
        });

        world.entity(frog).unwrap().value("swimming") != 0.0
    }

    #[test]
    fn custom_dynamic_create_queries_only_prior_water_births() {
        assert!(
            frog_create_with_water_order(true),
            "a water instance created earlier is visible to Frog Create"
        );
        assert!(
            !frog_create_with_water_order(false),
            "a water instance created later is not visible to Frog Create"
        );
    }
}

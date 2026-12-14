//! Classic 1.1 custom levels. Coordinates and spawn offsets follow scrCreateTileObj.
use crate::model::{Area, Vec2, World};
use serde::{Deserialize, Serialize};

pub const LEVEL_WIDTH: usize = 40;
pub const LEVEL_HEIGHT: usize = 32;
const DEFAULT_STARTING_INVENTORY: i32 = 4;
const EMPTY_SOURCE_CELL: char = '\0';

mod codec;

pub use codec::{
    classic_level_lines, decode_classic_level_file_bytes, decode_classic_text_bytes,
    encode_classic_level_bytes, encode_classic_text_bytes, source_real,
};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Level {
    pub tiles: Vec<char>,
    pub author: String,
    pub music: String,
    pub starting_life: i32,
    pub starting_bombs: i32,
    pub starting_ropes: i32,
    pub next_level: String,
    /// Shared by BOTH @ and X cells in row-major order, as in Classic.
    pub exit_targets: Vec<String>,
    pub signs: Vec<String>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum RecordKind {
    Door,
    Sign,
}

impl RecordKind {
    pub(crate) fn for_tile(tile: char) -> Option<Self> {
        RecordTile::for_tile(tile).map(RecordTile::kind)
    }

    pub(crate) fn records(self, level: &Level) -> &[String] {
        match self {
            Self::Door => &level.exit_targets,
            Self::Sign => &level.signs,
        }
    }

    pub(crate) fn records_mut(self, level: &mut Level) -> &mut Vec<String> {
        match self {
            Self::Door => &mut level.exit_targets,
            Self::Sign => &mut level.signs,
        }
    }

    pub(crate) fn text(self, level: &Level, index: usize) -> &str {
        let records = self.records(level);
        records
            .get(index)
            .or_else(|| records.last())
            .map(String::as_str)
            .unwrap_or("")
    }
}

#[derive(Clone, Copy)]
pub(crate) enum RecordTile {
    Entrance,
    Exit,
    Sign,
}

impl RecordTile {
    pub(crate) fn for_tile(tile: char) -> Option<Self> {
        match tile {
            '@' => Some(Self::Entrance),
            'X' => Some(Self::Exit),
            'I' => Some(Self::Sign),
            _ => None,
        }
    }

    pub(crate) fn kind(self) -> RecordKind {
        match self {
            Self::Entrance | Self::Exit => RecordKind::Door,
            Self::Sign => RecordKind::Sign,
        }
    }

    pub(crate) const fn receiver(self) -> &'static str {
        match self {
            Self::Entrance => "oEntrance",
            Self::Exit => "oExit",
            Self::Sign => "oMsgSign",
        }
    }
}

#[derive(Default)]
pub(crate) struct RecordIndices {
    door: usize,
    sign: usize,
}

impl RecordIndices {
    pub(crate) fn next(&mut self, kind: RecordKind) -> usize {
        let index = match kind {
            RecordKind::Door => &mut self.door,
            RecordKind::Sign => &mut self.sign,
        };
        let current = *index;
        *index += 1;
        current
    }
}

impl Default for Level {
    fn default() -> Self {
        Self {
            tiles: vec!['0'; LEVEL_WIDTH * LEVEL_HEIGHT],
            author: "ANONYMOUS".into(),
            music: "CAVE".into(),
            starting_life: DEFAULT_STARTING_INVENTORY,
            starting_bombs: DEFAULT_STARTING_INVENTORY,
            starting_ropes: DEFAULT_STARTING_INVENTORY,
            next_level: "NONE".into(),
            exit_targets: vec![],
            signs: vec![],
        }
    }
}

impl Level {
    pub fn get_tile(&self, x: usize, y: usize) -> Option<char> {
        if x >= LEVEL_WIDTH || y >= LEVEL_HEIGHT {
            None
        } else {
            self.tiles.get(y * LEVEL_WIDTH + x).copied()
        }
    }

    pub fn set_tile(&mut self, x: usize, y: usize, tile: char) -> Result<(), String> {
        if x >= LEVEL_WIDTH || y >= LEVEL_HEIGHT {
            return Err("Tile coordinate is outside the 40x32 map".into());
        }
        if tile.is_control() {
            return Err("Tile cannot be a control character".into());
        }
        let slot = self
            .tiles
            .get_mut(y * LEVEL_WIDTH + x)
            .ok_or("Level has a malformed tile array")?;
        *slot = tile;
        Ok(())
    }

    pub fn exit_target(&self, index: usize) -> &str {
        RecordKind::Door.text(self, index)
    }
    pub fn sign_message(&self, index: usize) -> &str {
        RecordKind::Sign.text(self, index)
    }

    pub fn to_world(&self) -> World {
        self.to_world_from(None)
    }

    /// A linked entrance leading back to the preceding level takes precedence.
    pub fn to_world_from(&self, previous_level: Option<&str>) -> World {
        // rLoadLevel starts at levelType 0. Its music field selects a track
        // in startMusic; it never selects campaign area rules or backgrounds.
        let mut world = World::new(42, 34, Area::Mines, 1);
        world.entrance = Vec2::new(24.0, 24.0);
        world.name = "Custom level".into();
        for y in 0..world.height {
            for x in 0..world.width {
                if x == 0 || y == 0 || x + 1 == world.width || y + 1 == world.height {
                    world.set_tile(x, y, "oHardBlock");
                }
            }
        }
        let mut record_indices = RecordIndices::default();
        let mut first_exit = true;
        for y in 0..LEVEL_HEIGHT {
            for x in 0..LEVEL_WIDTH {
                let symbol = self.get_tile(x, y).unwrap_or('0');
                let record = RecordTile::for_tile(symbol).map(|tile| {
                    let kind = tile.kind();
                    let index = record_indices.next(kind);
                    (tile, index, kind.text(self, index))
                });
                let base = Vec2::new(16.0 + x as f64 * 16.0, 16.0 + y as f64 * 16.0);
                for spawn in tile_spawn_specs(symbol) {
                    let pos = Vec2::new(base.x + spawn.offset.x, base.y + spawn.offset.y);
                    let terrain = is_static_terrain(spawn.object);
                    if terrain {
                        let tx = (pos.x / 16.0) as usize;
                        let ty = (pos.y / 16.0) as usize;
                        // Compound symbols create real overlapping instances:
                        // a Jaws pool must coexist with a later brick, branch,
                        // ladder, or the room's authored hard border. A storage
                        // cell can hold only one instance, so retain subsequent
                        // instances in the entity list instead of replacing or
                        // silently discarding either collision family.
                        if tx > 0
                            && ty > 0
                            && tx + 1 < world.width
                            && ty + 1 < world.height
                            && world
                                .tile(tx as i32, ty as i32)
                                .is_some_and(|t| t.object.is_empty())
                        {
                            world.set_tile(tx, ty, spawn.object);
                            if let Some(sprite) = spawn.sprite {
                                let id = world.spawn("oTerrainMetadata", pos);
                                if let Some(metadata) = world.entity_mut(id) {
                                    metadata.text.insert("terrain_sprite".into(), sprite.into());
                                }
                            }
                            if spawn.object == "oTree" {
                                crate::world_events::initialize_tree(&mut world, tx, ty);
                            }
                            continue;
                        }
                    }
                    // instance_create runs Create events before scrCreateTileObj's
                    // state/sprite/free-item overrides. Use the same initializer path
                    // as generated levels, so the first tick cannot undo those overrides.
                    let id = world.spawn(spawn.object, pos);
                    if spawn.object == "oSkeleton" {
                        // scrLoadLevel creates each tile object before the later
                        // Player birth. Complete Skeleton's closed query body at
                        // this producer point, against only already-born targets.
                        // Other deferred custom Create components remain separate.
                        let player = world
                            .entities
                            .iter()
                            .filter(|entity| {
                                entity.alive
                                    && entity.engine_active
                                    && crate::catalog::is_a(&entity.object, "oPlayer1")
                            })
                            .min_by_key(|entity| entity.creation_serial)
                            .map(|entity| entity.pos);
                        crate::enemies::create_skeleton_player_facing(
                            world.entity_mut(id).unwrap(),
                            player,
                        );
                    }
                    if spawn.object == "oLeaves" {
                        crate::world_events::initialize_leaves(&mut world, id, false);
                    }
                    if matches!(record, Some((RecordTile::Exit, ..))) && first_exit {
                        world.exit = Vec2::new(pos.x + 8.0, pos.y + 8.0);
                        first_exit = false;
                    }
                    let Some(entity) = world.entity_mut(id) else {
                        continue;
                    };
                    if let Some(sprite) = spawn.sprite {
                        entity.sprite = sprite.into();
                    }
                    if symbol == '!' {
                        entity.state = spawn.state;
                    }
                    if spawn.free_item {
                        entity.data.insert("cost".into(), 0.0);
                        entity.data.insert("forSale".into(), 0.0);
                    }
                    if spawn.object == "oPushBlock" {
                        entity.solid = true;
                    }
                    if let Some((tile, index, text)) = record {
                        let (text_field, index_field) = match tile.kind() {
                            RecordKind::Door => ("leadsTo", "link_index"),
                            RecordKind::Sign => ("message", "sign_index"),
                        };
                        entity.text.insert(text_field.into(), text.into());
                        entity.data.insert(index_field.into(), index as f64);
                    }
                }
            }
        }
        world.entrance = previous_level
            .and_then(|previous| linked_entrance(&world, previous))
            .or_else(|| {
                entrances(&world)
                    .map(|entity| (entity.pos.x.hypot(entity.pos.y), entity))
                    .min_by(|(a, _), (b, _)| a.total_cmp(b))
                    .map(|(_, entity)| entrance_position(entity))
            })
            .unwrap_or(world.entrance);
        world
    }
}

fn entrances(world: &World) -> impl Iterator<Item = &crate::Entity> {
    world
        .entities
        .iter()
        .filter(|entity| entity.object == RecordTile::Entrance.receiver())
}

fn entrance_position(entity: &crate::Entity) -> Vec2 {
    Vec2::new(entity.pos.x + 8.0, entity.pos.y + 8.0)
}

pub(crate) fn linked_entrance(world: &World, previous: &str) -> Option<Vec2> {
    entrances(world)
        .find(|entity| {
            entity
                .text
                .get("leadsTo")
                .is_some_and(|target| target == previous)
        })
        .map(entrance_position)
}

fn is_static_terrain(object: &str) -> bool {
    matches!(
        object,
        "oBrick"
            | "oLush"
            | "oWaterSwim"
            | "oDark"
            | "oIce"
            | "oTemple"
            | "oLava"
            | "oLadderOrange"
            | "oLadderTop"
            | "oVine"
            | "oVineTop"
            | "oTree"
    )
}

#[derive(Debug, Clone, PartialEq)]
pub struct TileSpawn {
    pub object: &'static str,
    pub offset: Vec2,
    pub sprite: Option<&'static str>,
    pub state: i32,
    pub free_item: bool,
}

impl TileSpawn {
    const fn new(object: &'static str) -> Self {
        Self {
            object,
            offset: Vec2::new(0.0, 0.0),
            sprite: None,
            state: 0,
            free_item: false,
        }
    }

    const fn at(self, x: f64, y: f64) -> Self {
        Self {
            offset: Vec2::new(x, y),
            ..self
        }
    }

    const fn with_sprite(self, sprite: &'static str) -> Self {
        Self {
            sprite: Some(sprite),
            ..self
        }
    }

    const fn free_pickup(object: &'static str, x: f64, y: f64) -> Self {
        Self {
            free_item: true,
            ..Self::new(object).at(x, y)
        }
    }
}

#[derive(Clone, Copy)]
pub(crate) struct TileSpec {
    pub preview: &'static str,
    pub spawns: &'static [TileSpawn],
}

static TILE_SPECS: [Option<TileSpec>; 128] = {
    const fn spawn(object: &'static str) -> TileSpawn {
        TileSpawn::new(object)
    }
    const fn pickup(object: &'static str, x: f64, y: f64) -> TileSpawn {
        TileSpawn::free_pickup(object, x, y)
    }
    const WATER: TileSpawn = spawn("oWaterSwim");
    const ENTRIES: &[(u8, &str, &[TileSpawn])] = &[
        (b'@', "oEntrance", &[spawn(RecordTile::Entrance.receiver())]),
        (b'X', "oExit", &[spawn(RecordTile::Exit.receiver())]),
        (b'I', "oMsgSign", &[spawn(RecordTile::Sign.receiver())]),
        (b'1', "oBrick", &[spawn("oBrick").with_sprite("sBrick")]),
        (b'2', "oLush", &[spawn("oLush").with_sprite("sLush")]),
        (b'w', "oWaterTile", &[WATER]),
        (b'3', "oDark", &[spawn("oDark").with_sprite("sDark")]),
        (b'i', "oIceTile", &[spawn("oIce")]),
        (b'd', "oDarkFall", &[spawn("oDarkFall")]),
        (b'4', "oTemple", &[spawn("oTemple").with_sprite("sTemple")]),
        (b'l', "oLavaTile", &[spawn("oLava")]),
        (b'L', "oLadderOrange", &[spawn("oLadderOrange")]),
        (b'P', "oLadderTop", &[spawn("oLadderTop")]),
        (b'v', "oVine", &[spawn("oVine")]),
        (b't', "oVineTop", &[spawn("oVineTop")]),
        (b'|', "oTreeTile", &[spawn("oTree")]),
        (b'x', "oTreeTile", &[spawn("oTree").with_sprite("sTreeTop")]),
        (b')', "oLeavesTile", &[spawn("oLeaves")]),
        (b'q', "oTreeBranchTile", &[spawn("oTreeBranch")]),
        (b'B', "oBlock", &[spawn("oPushBlock")]),
        (b'&', "oWebTile", &[spawn("oWeb")]),
        (b'r', "oRockTile", &[spawn("oRock").at(8.0, 12.0)]),
        (b'j', "oJarTile", &[spawn("oJar").at(8.0, 10.0)]),
        (
            b'k',
            "oBonesTile",
            &[spawn("oBones"), spawn("oSkull").at(12.0, 12.0)],
        ),
        (b'b', "oBatTile", &[spawn("oBat")]),
        (b'n', "oSnakeTile", &[spawn("oSnake")]),
        (b's', "oSpiderTile", &[spawn("oSpiderHang")]),
        (b'S', "oGiantSpiderTile", &[spawn("oGiantSpiderHang")]),
        (b'K', "oSkeletonTile", &[spawn("oSkeleton")]),
        (b'h', "oCavemanTile", &[spawn("oCaveman")]),
        (
            b'!',
            "oShopkeeperTile",
            &[TileSpawn {
                state: 4,
                ..spawn("oShopkeeper")
            }],
        ),
        (b'f', "oFrogTile", &[spawn("oFrog")]),
        (b'F', "oFireFrogTile", &[spawn("oFireFrog")]),
        (b'z', "oZombieTile", &[spawn("oZombie")]),
        (b'A', "oVampireTile", &[spawn("oVampire")]),
        (
            b'p',
            "oPiranhaTile",
            &[WATER, spawn("oPiranha").at(4.0, 4.0)],
        ),
        (
            b'{',
            "oMegaMouthTile",
            &[
                WATER,
                WATER.at(16.0, 0.0),
                WATER.at(32.0, 0.0),
                WATER.at(48.0, 0.0),
                WATER.at(0.0, 16.0),
                WATER.at(16.0, 16.0),
                WATER.at(32.0, 16.0),
                WATER.at(48.0, 16.0),
                spawn("oJaws"),
            ],
        ),
        (b'M', "oManTrapTile", &[spawn("oManTrap")]),
        (b'm', "oMonkeyTile", &[spawn("oMonkey")]),
        (b'y', "oYetiTile", &[spawn("oYeti")]),
        (b'Y', "oYetiKingTile", &[spawn("oYetiKing")]),
        (b'a', "oAlienTile", &[spawn("oAlien")]),
        (b'U', "oUFOTile", &[spawn("oUFO")]),
        (b'E', "oAlienBossTile", &[spawn("oAlienBoss")]),
        (b'H', "oHawkmanTile", &[spawn("oHawkman")]),
        (b'T', "oTombLordTile", &[spawn("oTombLord")]),
        (b'^', "oSpikes", &[spawn("oSpikes")]),
        (b'<', "oArrowTrapLeft", &[spawn("oArrowTrapLeft")]),
        (b'>', "oArrowTrapRight", &[spawn("oArrowTrapRight")]),
        (b']', "oSpearTrapTileTop", &[spawn("oSpearTrapTop")]),
        (b'[', "oSpearTrapTileBot", &[spawn("oSpearTrapBottom")]),
        (b'_', "oSpringTrapTile", &[spawn("oSpringTrap")]),
        (b'+', "oSmashTrapTile", &[spawn("oSmashTrap")]),
        (b'$', "oGoldBarTile", &[spawn("oGoldBar").at(8.0, 12.0)]),
        (b'*', "oGoldBarsTile", &[spawn("oGoldBars").at(8.0, 8.0)]),
        (b'#', "oGoldIdolTile", &[spawn("oGoldIdol").at(8.0, 12.0)]),
        (
            b'O',
            "oCrystalSkullTile",
            &[spawn("oCrystalSkull").at(8.0, 12.0)],
        ),
        (
            b'5',
            "oEmeraldBigTile",
            &[spawn("oEmeraldBig").at(8.0, 12.0)],
        ),
        (
            b'6',
            "oSapphireBigTile",
            &[spawn("oSapphireBig").at(8.0, 12.0)],
        ),
        (b'7', "oRubyBigTile", &[spawn("oRubyBig").at(8.0, 12.0)]),
        (b'8', "oDiamondTile", &[spawn("oDiamond").at(8.0, 12.0)]),
        (b'c', "oChestTile", &[spawn("oChest").at(8.0, 8.0)]),
        (b'C', "oCrateTile", &[spawn("oCrate").at(8.0, 8.0)]),
        (b'D', "oDamselTile", &[spawn("oDamsel").at(8.0, 8.0)]),
        (b'.', "oBombBagTile", &[pickup("oBombBag", 8.0, 10.0)]),
        (b':', "oBombBoxTile", &[pickup("oBombBox", 8.0, 8.0)]),
        (b'u', "oBombPasteTile", &[pickup("oPaste", 8.0, 10.0)]),
        (b'R', "oRopePileTile", &[pickup("oRopePile", 8.0, 11.0)]),
        (b'`', "oParachuteTile", &[pickup("oParaPickup", 8.0, 10.0)]),
        (b'o', "oCompassTile", &[pickup("oCompass", 8.0, 10.0)]),
        (b'/', "oMacheteTile", &[pickup("oMachete", 8.0, 12.0)]),
        (
            b'~',
            "oSpringShoesTile",
            &[pickup("oSpringShoes", 8.0, 10.0)],
        ),
        (b'V', "oSpikeShoesTile", &[pickup("oSpikeShoes", 8.0, 10.0)]),
        (b'}', "oBowTile", &[pickup("oBow", 8.0, 12.0)]),
        (b'-', "oPistolTile", &[pickup("oPistol", 8.0, 12.0)]),
        (b'=', "oShotgunTile", &[pickup("oShotgun", 8.0, 12.0)]),
        (b'W', "oWebCannonTile", &[pickup("oWebCannon", 8.0, 12.0)]),
        (b'%', "oSpectaclesTile", &[pickup("oSpectacles", 8.0, 10.0)]),
        (b'G', "oGlovesTile", &[pickup("oGloves", 8.0, 8.0)]),
        (b'g', "oMittTile", &[pickup("oMitt", 8.0, 8.0)]),
        (b'?', "oTeleporterTile", &[pickup("oTeleporter", 8.0, 12.0)]),
        (b'(', "oMattockTile", &[pickup("oMattock", 8.0, 10.0)]),
        (b'\\', "oCapeTile", &[pickup("oCapePickup", 8.0, 10.0)]),
        (b'J', "oJetpackTile", &[pickup("oJetpack", 8.0, 8.0)]),
    ];

    let mut specs = [None; 128];
    let mut index = 0;
    while index < ENTRIES.len() {
        let (tile, preview, spawns) = ENTRIES[index];
        assert!(specs[tile as usize].is_none(), "duplicate tile symbol");
        specs[tile as usize] = Some(TileSpec { preview, spawns });
        index += 1;
    }
    specs
};

pub(crate) fn tile_spec(tile: char) -> Option<TileSpec> {
    TILE_SPECS.get(tile as usize).copied().flatten()
}

/// Direct instance creation and overrides in Classic 1.1 scrCreateTileObj, in spawn order.
pub fn tile_spawn_specs(tile: char) -> &'static [TileSpawn] {
    tile_spec(tile).map(|spec| spec.spawns).unwrap_or_default()
}

/// Owned copy of the authored spawns for a tile.
pub fn tile_spawns(tile: char) -> Vec<TileSpawn> {
    tile_spawn_specs(tile).to_vec()
}

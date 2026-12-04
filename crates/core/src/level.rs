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
        repeated_record(&self.exit_targets, index)
    }
    pub fn sign_message(&self, index: usize) -> &str {
        repeated_record(&self.signs, index)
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
        let mut exit_index = 0;
        let mut sign_index = 0;
        let mut entrances = Vec::new();
        let mut first_exit = true;
        for y in 0..LEVEL_HEIGHT {
            for x in 0..LEVEL_WIDTH {
                let symbol = self.get_tile(x, y).unwrap_or('0');
                let base = Vec2::new(16.0 + x as f64 * 16.0, 16.0 + y as f64 * 16.0);
                for spawn in tile_spawns(symbol) {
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
                    if symbol == 'X' && first_exit {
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
                    if matches!(symbol, '@' | 'X') {
                        entity
                            .text
                            .insert("leadsTo".into(), self.exit_target(exit_index).into());
                        entity.data.insert("link_index".into(), exit_index as f64);
                        if symbol == '@' {
                            entrances.push((
                                Vec2::new(pos.x + 8.0, pos.y + 8.0),
                                self.exit_target(exit_index),
                            ));
                        }
                    }
                    if symbol == 'I' {
                        entity
                            .text
                            .insert("message".into(), self.sign_message(sign_index).into());
                        entity.data.insert("sign_index".into(), sign_index as f64);
                    }
                }
                if matches!(symbol, '@' | 'X') {
                    exit_index += 1;
                }
                if symbol == 'I' {
                    sign_index += 1;
                }
            }
        }
        if let Some((pos, _)) = entrances.iter().min_by(|a, b| {
            (a.0.x - 8.0)
                .hypot(a.0.y - 8.0)
                .total_cmp(&(b.0.x - 8.0).hypot(b.0.y - 8.0))
        }) {
            world.entrance = *pos;
        }
        if let Some(previous) = previous_level {
            if let Some((pos, _)) = entrances.iter().find(|(_, target)| *target == previous) {
                world.entrance = *pos;
            }
        }
        world
    }
}

fn repeated_record(records: &[String], index: usize) -> &str {
    records
        .get(index)
        .or_else(|| records.last())
        .map(String::as_str)
        .unwrap_or("")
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

/// Exact direct instance creation and overrides in Classic 1.1 scrCreateTileObj.
pub fn tile_spawns(tile: char) -> Vec<TileSpawn> {
    match tile {
        '@' => vec![TileSpawn {
            object: "oEntrance",
            offset: Vec2::new(0.0, 0.0),
            sprite: None,
            state: 0,
            free_item: false,
        }],
        'X' => vec![TileSpawn {
            object: "oExit",
            offset: Vec2::new(0.0, 0.0),
            sprite: None,
            state: 0,
            free_item: false,
        }],
        'I' => vec![TileSpawn {
            object: "oMsgSign",
            offset: Vec2::new(0.0, 0.0),
            sprite: None,
            state: 0,
            free_item: false,
        }],
        '1' => vec![TileSpawn {
            object: "oBrick",
            offset: Vec2::new(0.0, 0.0),
            sprite: Some("sBrick"),
            state: 0,
            free_item: false,
        }],
        '2' => vec![TileSpawn {
            object: "oLush",
            offset: Vec2::new(0.0, 0.0),
            sprite: Some("sLush"),
            state: 0,
            free_item: false,
        }],
        'w' => vec![TileSpawn {
            object: "oWaterSwim",
            offset: Vec2::new(0.0, 0.0),
            sprite: None,
            state: 0,
            free_item: false,
        }],
        '3' => vec![TileSpawn {
            object: "oDark",
            offset: Vec2::new(0.0, 0.0),
            sprite: Some("sDark"),
            state: 0,
            free_item: false,
        }],
        'i' => vec![TileSpawn {
            object: "oIce",
            offset: Vec2::new(0.0, 0.0),
            sprite: None,
            state: 0,
            free_item: false,
        }],
        'd' => vec![TileSpawn {
            object: "oDarkFall",
            offset: Vec2::new(0.0, 0.0),
            sprite: None,
            state: 0,
            free_item: false,
        }],
        '4' => vec![TileSpawn {
            object: "oTemple",
            offset: Vec2::new(0.0, 0.0),
            sprite: Some("sTemple"),
            state: 0,
            free_item: false,
        }],
        'l' => vec![TileSpawn {
            object: "oLava",
            offset: Vec2::new(0.0, 0.0),
            sprite: None,
            state: 0,
            free_item: false,
        }],
        'L' => vec![TileSpawn {
            object: "oLadderOrange",
            offset: Vec2::new(0.0, 0.0),
            sprite: None,
            state: 0,
            free_item: false,
        }],
        'P' => vec![TileSpawn {
            object: "oLadderTop",
            offset: Vec2::new(0.0, 0.0),
            sprite: None,
            state: 0,
            free_item: false,
        }],
        'v' => vec![TileSpawn {
            object: "oVine",
            offset: Vec2::new(0.0, 0.0),
            sprite: None,
            state: 0,
            free_item: false,
        }],
        't' => vec![TileSpawn {
            object: "oVineTop",
            offset: Vec2::new(0.0, 0.0),
            sprite: None,
            state: 0,
            free_item: false,
        }],
        '|' => vec![TileSpawn {
            object: "oTree",
            offset: Vec2::new(0.0, 0.0),
            sprite: None,
            state: 0,
            free_item: false,
        }],
        'x' => vec![TileSpawn {
            object: "oTree",
            offset: Vec2::new(0.0, 0.0),
            sprite: Some("sTreeTop"),
            state: 0,
            free_item: false,
        }],
        ')' => vec![TileSpawn {
            object: "oLeaves",
            offset: Vec2::new(0.0, 0.0),
            sprite: None,
            state: 0,
            free_item: false,
        }],
        'q' => vec![TileSpawn {
            object: "oTreeBranch",
            offset: Vec2::new(0.0, 0.0),
            sprite: None,
            state: 0,
            free_item: false,
        }],
        'B' => vec![TileSpawn {
            object: "oPushBlock",
            offset: Vec2::new(0.0, 0.0),
            sprite: None,
            state: 0,
            free_item: false,
        }],
        '&' => vec![TileSpawn {
            object: "oWeb",
            offset: Vec2::new(0.0, 0.0),
            sprite: None,
            state: 0,
            free_item: false,
        }],
        'r' => vec![TileSpawn {
            object: "oRock",
            offset: Vec2::new(8.0, 12.0),
            sprite: None,
            state: 0,
            free_item: false,
        }],
        'j' => vec![TileSpawn {
            object: "oJar",
            offset: Vec2::new(8.0, 10.0),
            sprite: None,
            state: 0,
            free_item: false,
        }],
        'k' => vec![
            TileSpawn {
                object: "oBones",
                offset: Vec2::new(0.0, 0.0),
                sprite: None,
                state: 0,
                free_item: false,
            },
            TileSpawn {
                object: "oSkull",
                offset: Vec2::new(12.0, 12.0),
                sprite: None,
                state: 0,
                free_item: false,
            },
        ],
        'b' => vec![TileSpawn {
            object: "oBat",
            offset: Vec2::new(0.0, 0.0),
            sprite: None,
            state: 0,
            free_item: false,
        }],
        'n' => vec![TileSpawn {
            object: "oSnake",
            offset: Vec2::new(0.0, 0.0),
            sprite: None,
            state: 0,
            free_item: false,
        }],
        's' => vec![TileSpawn {
            object: "oSpiderHang",
            offset: Vec2::new(0.0, 0.0),
            sprite: None,
            state: 0,
            free_item: false,
        }],
        'S' => vec![TileSpawn {
            object: "oGiantSpiderHang",
            offset: Vec2::new(0.0, 0.0),
            sprite: None,
            state: 0,
            free_item: false,
        }],
        'K' => vec![TileSpawn {
            object: "oSkeleton",
            offset: Vec2::new(0.0, 0.0),
            sprite: None,
            state: 0,
            free_item: false,
        }],
        'h' => vec![TileSpawn {
            object: "oCaveman",
            offset: Vec2::new(0.0, 0.0),
            sprite: None,
            state: 0,
            free_item: false,
        }],
        '!' => vec![TileSpawn {
            object: "oShopkeeper",
            offset: Vec2::new(0.0, 0.0),
            sprite: None,
            state: 4,
            free_item: false,
        }],
        'f' => vec![TileSpawn {
            object: "oFrog",
            offset: Vec2::new(0.0, 0.0),
            sprite: None,
            state: 0,
            free_item: false,
        }],
        'F' => vec![TileSpawn {
            object: "oFireFrog",
            offset: Vec2::new(0.0, 0.0),
            sprite: None,
            state: 0,
            free_item: false,
        }],
        'z' => vec![TileSpawn {
            object: "oZombie",
            offset: Vec2::new(0.0, 0.0),
            sprite: None,
            state: 0,
            free_item: false,
        }],
        'A' => vec![TileSpawn {
            object: "oVampire",
            offset: Vec2::new(0.0, 0.0),
            sprite: None,
            state: 0,
            free_item: false,
        }],
        'p' => vec![
            TileSpawn {
                object: "oWaterSwim",
                offset: Vec2::new(0.0, 0.0),
                sprite: None,
                state: 0,
                free_item: false,
            },
            TileSpawn {
                object: "oPiranha",
                offset: Vec2::new(4.0, 4.0),
                sprite: None,
                state: 0,
                free_item: false,
            },
        ],
        '{' => vec![
            TileSpawn {
                object: "oWaterSwim",
                offset: Vec2::new(0.0, 0.0),
                sprite: None,
                state: 0,
                free_item: false,
            },
            TileSpawn {
                object: "oWaterSwim",
                offset: Vec2::new(16.0, 0.0),
                sprite: None,
                state: 0,
                free_item: false,
            },
            TileSpawn {
                object: "oWaterSwim",
                offset: Vec2::new(32.0, 0.0),
                sprite: None,
                state: 0,
                free_item: false,
            },
            TileSpawn {
                object: "oWaterSwim",
                offset: Vec2::new(48.0, 0.0),
                sprite: None,
                state: 0,
                free_item: false,
            },
            TileSpawn {
                object: "oWaterSwim",
                offset: Vec2::new(0.0, 16.0),
                sprite: None,
                state: 0,
                free_item: false,
            },
            TileSpawn {
                object: "oWaterSwim",
                offset: Vec2::new(16.0, 16.0),
                sprite: None,
                state: 0,
                free_item: false,
            },
            TileSpawn {
                object: "oWaterSwim",
                offset: Vec2::new(32.0, 16.0),
                sprite: None,
                state: 0,
                free_item: false,
            },
            TileSpawn {
                object: "oWaterSwim",
                offset: Vec2::new(48.0, 16.0),
                sprite: None,
                state: 0,
                free_item: false,
            },
            TileSpawn {
                object: "oJaws",
                offset: Vec2::new(0.0, 0.0),
                sprite: None,
                state: 0,
                free_item: false,
            },
        ],
        'M' => vec![TileSpawn {
            object: "oManTrap",
            offset: Vec2::new(0.0, 0.0),
            sprite: None,
            state: 0,
            free_item: false,
        }],
        'm' => vec![TileSpawn {
            object: "oMonkey",
            offset: Vec2::new(0.0, 0.0),
            sprite: None,
            state: 0,
            free_item: false,
        }],
        'y' => vec![TileSpawn {
            object: "oYeti",
            offset: Vec2::new(0.0, 0.0),
            sprite: None,
            state: 0,
            free_item: false,
        }],
        'Y' => vec![TileSpawn {
            object: "oYetiKing",
            offset: Vec2::new(0.0, 0.0),
            sprite: None,
            state: 0,
            free_item: false,
        }],
        'a' => vec![TileSpawn {
            object: "oAlien",
            offset: Vec2::new(0.0, 0.0),
            sprite: None,
            state: 0,
            free_item: false,
        }],
        'U' => vec![TileSpawn {
            object: "oUFO",
            offset: Vec2::new(0.0, 0.0),
            sprite: None,
            state: 0,
            free_item: false,
        }],
        'E' => vec![TileSpawn {
            object: "oAlienBoss",
            offset: Vec2::new(0.0, 0.0),
            sprite: None,
            state: 0,
            free_item: false,
        }],
        'H' => vec![TileSpawn {
            object: "oHawkman",
            offset: Vec2::new(0.0, 0.0),
            sprite: None,
            state: 0,
            free_item: false,
        }],
        'T' => vec![TileSpawn {
            object: "oTombLord",
            offset: Vec2::new(0.0, 0.0),
            sprite: None,
            state: 0,
            free_item: false,
        }],
        '^' => vec![TileSpawn {
            object: "oSpikes",
            offset: Vec2::new(0.0, 0.0),
            sprite: None,
            state: 0,
            free_item: false,
        }],
        '<' => vec![TileSpawn {
            object: "oArrowTrapLeft",
            offset: Vec2::new(0.0, 0.0),
            sprite: None,
            state: 0,
            free_item: false,
        }],
        '>' => vec![TileSpawn {
            object: "oArrowTrapRight",
            offset: Vec2::new(0.0, 0.0),
            sprite: None,
            state: 0,
            free_item: false,
        }],
        ']' => vec![TileSpawn {
            object: "oSpearTrapTop",
            offset: Vec2::new(0.0, 0.0),
            sprite: None,
            state: 0,
            free_item: false,
        }],
        '[' => vec![TileSpawn {
            object: "oSpearTrapBottom",
            offset: Vec2::new(0.0, 0.0),
            sprite: None,
            state: 0,
            free_item: false,
        }],
        '_' => vec![TileSpawn {
            object: "oSpringTrap",
            offset: Vec2::new(0.0, 0.0),
            sprite: None,
            state: 0,
            free_item: false,
        }],
        '+' => vec![TileSpawn {
            object: "oSmashTrap",
            offset: Vec2::new(0.0, 0.0),
            sprite: None,
            state: 0,
            free_item: false,
        }],
        '$' => vec![TileSpawn {
            object: "oGoldBar",
            offset: Vec2::new(8.0, 12.0),
            sprite: None,
            state: 0,
            free_item: false,
        }],
        '*' => vec![TileSpawn {
            object: "oGoldBars",
            offset: Vec2::new(8.0, 8.0),
            sprite: None,
            state: 0,
            free_item: false,
        }],
        '#' => vec![TileSpawn {
            object: "oGoldIdol",
            offset: Vec2::new(8.0, 12.0),
            sprite: None,
            state: 0,
            free_item: false,
        }],
        'O' => vec![TileSpawn {
            object: "oCrystalSkull",
            offset: Vec2::new(8.0, 12.0),
            sprite: None,
            state: 0,
            free_item: false,
        }],
        '5' => vec![TileSpawn {
            object: "oEmeraldBig",
            offset: Vec2::new(8.0, 12.0),
            sprite: None,
            state: 0,
            free_item: false,
        }],
        '6' => vec![TileSpawn {
            object: "oSapphireBig",
            offset: Vec2::new(8.0, 12.0),
            sprite: None,
            state: 0,
            free_item: false,
        }],
        '7' => vec![TileSpawn {
            object: "oRubyBig",
            offset: Vec2::new(8.0, 12.0),
            sprite: None,
            state: 0,
            free_item: false,
        }],
        '8' => vec![TileSpawn {
            object: "oDiamond",
            offset: Vec2::new(8.0, 12.0),
            sprite: None,
            state: 0,
            free_item: false,
        }],
        'c' => vec![TileSpawn {
            object: "oChest",
            offset: Vec2::new(8.0, 8.0),
            sprite: None,
            state: 0,
            free_item: false,
        }],
        'C' => vec![TileSpawn {
            object: "oCrate",
            offset: Vec2::new(8.0, 8.0),
            sprite: None,
            state: 0,
            free_item: false,
        }],
        'D' => vec![TileSpawn {
            object: "oDamsel",
            offset: Vec2::new(8.0, 8.0),
            sprite: None,
            state: 0,
            free_item: false,
        }],
        '.' => vec![TileSpawn {
            object: "oBombBag",
            offset: Vec2::new(8.0, 10.0),
            sprite: None,
            state: 0,
            free_item: true,
        }],
        ':' => vec![TileSpawn {
            object: "oBombBox",
            offset: Vec2::new(8.0, 8.0),
            sprite: None,
            state: 0,
            free_item: true,
        }],
        'u' => vec![TileSpawn {
            object: "oPaste",
            offset: Vec2::new(8.0, 10.0),
            sprite: None,
            state: 0,
            free_item: true,
        }],
        'R' => vec![TileSpawn {
            object: "oRopePile",
            offset: Vec2::new(8.0, 11.0),
            sprite: None,
            state: 0,
            free_item: true,
        }],
        '`' => vec![TileSpawn {
            object: "oParaPickup",
            offset: Vec2::new(8.0, 10.0),
            sprite: None,
            state: 0,
            free_item: true,
        }],
        'o' => vec![TileSpawn {
            object: "oCompass",
            offset: Vec2::new(8.0, 10.0),
            sprite: None,
            state: 0,
            free_item: true,
        }],
        '/' => vec![TileSpawn {
            object: "oMachete",
            offset: Vec2::new(8.0, 12.0),
            sprite: None,
            state: 0,
            free_item: true,
        }],
        '~' => vec![TileSpawn {
            object: "oSpringShoes",
            offset: Vec2::new(8.0, 10.0),
            sprite: None,
            state: 0,
            free_item: true,
        }],
        'V' => vec![TileSpawn {
            object: "oSpikeShoes",
            offset: Vec2::new(8.0, 10.0),
            sprite: None,
            state: 0,
            free_item: true,
        }],
        '}' => vec![TileSpawn {
            object: "oBow",
            offset: Vec2::new(8.0, 12.0),
            sprite: None,
            state: 0,
            free_item: true,
        }],
        '-' => vec![TileSpawn {
            object: "oPistol",
            offset: Vec2::new(8.0, 12.0),
            sprite: None,
            state: 0,
            free_item: true,
        }],
        '=' => vec![TileSpawn {
            object: "oShotgun",
            offset: Vec2::new(8.0, 12.0),
            sprite: None,
            state: 0,
            free_item: true,
        }],
        'W' => vec![TileSpawn {
            object: "oWebCannon",
            offset: Vec2::new(8.0, 12.0),
            sprite: None,
            state: 0,
            free_item: true,
        }],
        '%' => vec![TileSpawn {
            object: "oSpectacles",
            offset: Vec2::new(8.0, 10.0),
            sprite: None,
            state: 0,
            free_item: true,
        }],
        'G' => vec![TileSpawn {
            object: "oGloves",
            offset: Vec2::new(8.0, 8.0),
            sprite: None,
            state: 0,
            free_item: true,
        }],
        'g' => vec![TileSpawn {
            object: "oMitt",
            offset: Vec2::new(8.0, 8.0),
            sprite: None,
            state: 0,
            free_item: true,
        }],
        '?' => vec![TileSpawn {
            object: "oTeleporter",
            offset: Vec2::new(8.0, 12.0),
            sprite: None,
            state: 0,
            free_item: true,
        }],
        '(' => vec![TileSpawn {
            object: "oMattock",
            offset: Vec2::new(8.0, 10.0),
            sprite: None,
            state: 0,
            free_item: true,
        }],
        '\\' => vec![TileSpawn {
            object: "oCapePickup",
            offset: Vec2::new(8.0, 10.0),
            sprite: None,
            state: 0,
            free_item: true,
        }],
        'J' => vec![TileSpawn {
            object: "oJetpack",
            offset: Vec2::new(8.0, 8.0),
            sprite: None,
            state: 0,
            free_item: true,
        }],
        _ => vec![],
    }
}

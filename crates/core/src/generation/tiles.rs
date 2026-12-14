//! Tile decoding from Classic's scrRoomGen*, preserving area-dependent alphabets.
use super::GenerationContext;
use crate::economy::{classic_pickup_price, classic_shop_price, high_end_prize};
use crate::model::{Area, Entity, Rng, Vec2, World};

pub(super) struct StampOptions<'a> {
    pub origin: (usize, usize),
    pub is_start: bool,
    pub shop_type: &'a str,
    pub source: Option<SourceClassicStamp>,
}

#[derive(Clone, Copy)]
pub(super) struct SourceClassicStamp {
    pub damsel: bool,
    pub context: GenerationContext,
}

/// Fixed-origin Source Classic decoder fixtures.
#[cfg(test)]
pub(super) fn stamp_source_classic_at(
    world: &mut World,
    rng: &mut Rng,
    template: &str,
    origin_x: usize,
    origin_y: usize,
    is_start: bool,
    shop_type: &str,
    damsel: bool,
    context: GenerationContext,
) {
    stamp(
        world,
        rng,
        template,
        StampOptions {
            origin: (origin_x, origin_y),
            is_start,
            shop_type,
            source: Some(SourceClassicStamp { damsel, context }),
        },
    );
}

/// Fixed-origin historical decoder fixtures.
#[cfg(test)]
pub(super) fn stamp_historical_at(
    world: &mut World,
    rng: &mut Rng,
    template: &str,
    origin_x: usize,
    origin_y: usize,
    is_start: bool,
    shop_type: &str,
) {
    stamp(
        world,
        rng,
        template,
        StampOptions {
            origin: (origin_x, origin_y),
            is_start,
            shop_type,
            source: None,
        },
    );
}

#[derive(Clone, Copy)]
struct TemplateTile {
    symbol: u8,
    x: usize,
    y: usize,
}

impl TemplateTile {
    fn origin(self) -> Vec2 {
        Vec2::new(self.x as f64 * 16.0, self.y as f64 * 16.0)
    }

    fn mark_shop_wall(self, world: &mut World, sprite: Option<&str>) {
        let id = terrain_property(world, self.x, self.y, "shopWall", 1.0);
        if let Some(sprite) = sprite {
            let wall = world.entity_mut(id).unwrap();
            wall.text.insert("terrain_sprite".into(), sprite.into());
        }
    }

    fn below(self, rows: usize) -> Self {
        Self {
            y: self.y + rows,
            ..self
        }
    }
}

struct RoomStamp<'a> {
    options: StampOptions<'a>,
    yeti: bool,
    market: bool,
    dialect: TileDialect,
}

pub(super) fn stamp(world: &mut World, rng: &mut Rng, template: &str, options: StampOptions<'_>) {
    let (origin_x, origin_y) = options.origin;
    let name = world.name.to_ascii_lowercase();
    let yeti = name.contains("yeti");
    let market = name.contains("market");
    let dialect = tile_dialect(world.area, yeti, market);
    let room = RoomStamp {
        options,
        yeti,
        market,
        dialect,
    };
    for (index, symbol) in template.bytes().take(80).enumerate() {
        let x = origin_x + index % 10;
        let y = origin_y + index / 10;
        if x >= world.width || y >= world.height {
            continue;
        }
        let tile = TemplateTile { symbol, x, y };
        if room.options.source.is_none() {
            let occupied = solid_point(world, tile.origin());
            if passes_tile_roll(rng, dialect, symbol) {
                stamp_tile_body(world, rng, &room, tile, occupied);
            }
            continue;
        }

        // Each Classic chain sees the previous chain's placements and rolls even on mismatches.
        for group in source_statement_groups(dialect) {
            let occupied = source_solid_point(world, tile.origin());
            for &candidate in *group {
                let pass = passes_tile_roll(rng, dialect, candidate);
                if candidate == symbol
                    && pass
                    && !(occupied && requires_clear_cell(dialect, candidate))
                {
                    stamp_tile_body(world, rng, &room, tile, occupied);
                    break;
                }
            }
        }
    }
}

fn stamp_tile_body(
    world: &mut World,
    rng: &mut Rng,
    room: &RoomStamp<'_>,
    tile: TemplateTile,
    occupied: bool,
) {
    let StampOptions {
        is_start,
        shop_type,
        source,
        ..
    } = room.options;
    let RoomStamp {
        yeti,
        market,
        dialect,
        ..
    } = *room;
    let TemplateTile {
        symbol,
        x: tx,
        y: ty,
    } = tile;
    let p = tile.origin();
    let source_context = source.map(|source| source.context);
    match symbol {
        b'1' | b'2' if !occupied => {
            let object = ground(world.area, yeti, symbol == b'1', rng);
            room_terrain(world, rng, tx, ty, object, source_context);
        }
        b'9' => {
            let floor = super::base_room_material(world.area);
            // scrRoomGen5 uniquely births the door BEFORE its support.
            let door_first = source_context.is_some() && world.area == Area::Boss;
            if !door_first {
                room_terrain(world, rng, tx, ty + 1, floor, source_context);
            }
            let id = spawn(world, rng, if is_start { "oEntrance" } else { "oExit" }, p);
            if is_start {
                world.entrance = offset(p, 8.0, 8.0);
            } else {
                world.exit = offset(p, 8.0, 8.0);
            }
            world
                .entity_mut(id)
                .unwrap()
                .data
                .insert("level_exit".into(), if is_start { 0.0 } else { 1.0 });
            if door_first {
                room_terrain(world, rng, tx, ty + 1, floor, source_context);
            }
            if !is_start || world.area == Area::Boss {
                terrain_property(world, tx, ty + 1, "invincible", 1.0);
            }
        }
        b'L' | b'P' => {
            let object = match (world.area, yeti, symbol) {
                (Area::Jungle, _, b'L') | (Area::Ice, false, _) | (Area::Boss, _, b'L') => "oVine",
                (Area::Jungle, _, _) | (Area::Boss, _, _) => "oVineTop",
                (_, _, b'L') => "oLadderOrange",
                _ => "oLadderTop",
            };
            climbable(world, rng, tx, ty, object, p);
        }
        b'7' => place(world, rng, "oSpikes", p),
        b'4' => place(world, rng, "oPushBlock", p),
        b'x' if world.area != Area::Boss => altar(world, rng, p, true),
        b'I' => {
            let dy = if world.area == Area::Boss {
                rng.range(1);
                0.0
            } else if yeti || market {
                8.0
            } else {
                12.0
            };
            spawn(world, rng, "oGoldIdol", offset(p, 16.0, dy));
        }
        b'.' if world.area != Area::Boss && !occupied => {
            let object = if world.area == Area::Mines && rng.chance(1, 10) {
                "oBlock"
            } else {
                super::base_room_material(world.area)
            };
            room_terrain(world, rng, tx, ty, object, source_context);
            tile.mark_shop_wall(world, None);
        }
        b'+' if world.area != Area::Boss => {
            world.set_tile(tx, ty, "oSolid");
            tile.mark_shop_wall(world, Some("sIceBlock"));
        }
        b'K' if world.area != Area::Boss => {
            let keeper = spawn_mut(world, rng, "oShopkeeper", p);
            keeper.text.insert("style".into(), shop_type.into());
        }
        b'k' if world.area != Area::Boss => {
            spawn_mut(world, rng, "oSign", p).sprite = format!("sSign{shop_type}");
        }
        b'l' if world.area != Area::Boss => {
            let damsel = source.map_or(shop_type == "Kissing", |source| source.damsel);
            let red = damsel && world.area != Area::Temple && !market;
            spawn(world, rng, if red { "oLampRed" } else { "oLamp" }, p);
        }
        b'Q' if shop_type == "Craps" && world.area != Area::Boss => {
            decoration(world, rng, "bgDiceSign", p);
        }
        // The coordinator applies run crime/character globals after room
        // stamping, retaining this exact template-authored position.
        b'W' => {
            let poster = decoration(world, rng, "bgWanted", p);
            poster.data.insert("wanted_marker".into(), 1.0);
        }
        b'q' if world.area != Area::Boss => {
            rng.range(6); // Source's unused dice roll still consumes a draw.
            let object = high_end_prize(rng);
            let prize = spawn_mut(world, rng, object, offset(p, 8.0, 8.0));
            prize.data.insert("inDiceHouse".into(), 1.0);
        }
        b'i' if world.area != Area::Ice && world.area != Area::Boss => {
            shop_item(world, rng, p, shop_type)
        }
        b'$' if world.area == Area::Ice => shop_item(world, rng, p, shop_type),
        b'd' | b'u' | b'z'
            if match symbol {
                b'd' => world.area == Area::Mines || yeti,
                b'u' => !yeti && matches!(world.area, Area::Jungle | Area::Ice | Area::Temple),
                _ => market,
            } =>
        {
            let dice = spawn_mut(world, rng, "oDice", offset(p, 8.0, 8.0));
            crate::items::initialize_dice(rng, dice);
        }
        b'D' if world.area == Area::Mines || yeti || world.area == Area::Jungle && !market => {
            sale_damsel(world, rng, p)
        }
        b'!' if world.area == Area::Ice && !yeti => sale_damsel(world, rng, p),
        b'A' if world.area == Area::Temple => sale_damsel(world, rng, p),
        b'b' if world.area != Area::Boss && (world.area != Area::Ice || yeti) => {
            // scrRoomGen4 keeps the sprite chosen by Temple Create, including City of Gold.
            let (wall, sprite) = match world.area {
                Area::Jungle => ("oBrickSmooth", Some("sLushSmooth")),
                Area::Ice => ("oBrickSmooth", Some("sDarkSmooth")),
                Area::Temple => ("oTemple", source.is_none().then_some("sTemple")),
                _ => ("oBrickSmooth", Some("sCaveSmooth")),
            };
            room_terrain(world, rng, tx, ty, wall, source_context);
            tile.mark_shop_wall(world, sprite);
        }
        b':' if world.area == Area::Ice && !yeti => {
            world.set_tile(tx, ty, "oBrickSmooth");
            tile.mark_shop_wall(world, Some("sDarkSmooth"));
        }
        _ => stamp_biome(world, rng, dialect, tile, occupied, source_context),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TileDialect {
    Mines,
    Jungle,
    Ice,
    Temple,
    Boss,
    Market,
    Yeti,
}

fn tile_dialect(area: Area, yeti: bool, market: bool) -> TileDialect {
    match area {
        Area::Mines => TileDialect::Mines,
        Area::Jungle if market => TileDialect::Market,
        Area::Jungle => TileDialect::Jungle,
        Area::Ice if yeti => TileDialect::Yeti,
        Area::Ice => TileDialect::Ice,
        Area::Temple => TileDialect::Temple,
        Area::Boss => TileDialect::Boss,
    }
}
fn source_statement_groups(dialect: TileDialect) -> &'static [&'static [u8]] {
    match dialect {
        TileDialect::Mines => &[b"12LP749AxaIBQq+W.blKkidDsSTM"],
        TileDialect::Jungle => &[b"12", b"t", b"r3LP7s49cdwv,JIC.Qq+WblKkiuDBxpT"],
        TileDialect::Ice => &[b"12LP749aI.Qq+W:lKk$u!YABbCDEGXxTtcMmijfw"],
        TileDialect::Temple => &[b"123RLP749actxXI;BCDA?.Qq+WblpKkiwudeT"],
        TileDialect::Boss => &[b"12LP749aTtICDw"],
        TileDialect::Market => &[b"12", b"t3LPGH7s49cdwI.+qQWblKkiAzBpT"],
        TileDialect::Yeti => &[b"1", b"2", b"tLP749AaIB.Qq+WblKk$dDsSTijYy"],
    }
}
fn passes_tile_roll(rng: &mut Rng, dialect: TileDialect, symbol: u8) -> bool {
    use TileDialect::*;
    match symbol {
        b'2' => rng.chance(1, 2),
        b'7' if dialect != Ice => rng.chance(1, 3),
        b'4' if !matches!(dialect, Jungle | Market) => rng.chance(1, 4),
        b'j' if matches!(dialect, Ice | Yeti) => rng.chance(1, 2),
        _ => true,
    }
}

fn requires_clear_cell(dialect: TileDialect, symbol: u8) -> bool {
    use TileDialect::*;
    matches!(
        (dialect, symbol),
        (_, b'1' | b'2' | b'.')
            | (Jungle | Market | Yeti, b't')
            | (Jungle, b'r')
            | (Jungle | Market | Temple, b'3')
            | (Temple, b'R')
            | (Ice, b'M' | b'm')
    )
}

#[cfg(test)]
#[path = "source_tile_predicate_tests.rs"]
mod source_tile_predicate_tests;

/// Complete represented source room-terrain Create before returning to its
/// literal caller. Historical decoding retains its deferred constructor tape.
fn room_terrain(
    world: &mut World,
    rng: &mut Rng,
    x: usize,
    y: usize,
    object: &str,
    source_context: Option<super::GenerationContext>,
) {
    world.set_tile(x, y, object);
    if let Some(context) = source_context
        && matches!(
            object,
            "oBrick" | "oLush" | "oDark" | "oTemple" | "oIce" | "oBlock"
        )
        && x < world.width
        && y < world.height
    {
        super::terrain::create_source_room_terrain_for_object(world, rng, x, y, object, context);
    }
}

/// Both literal Temple Lava births finish own Create before the room caller
/// proceeds. The random `3` predicate remains outside this helper, so its
/// rand(1,2) precedes the selected newborn's rand(100,300).
fn room_lava(
    world: &mut World,
    rng: &mut Rng,
    pos: Vec2,
    source_context: Option<super::GenerationContext>,
) {
    #[cfg(test)]
    let trace = super::terrain::lava_source_birth_tests::before_birth(
        world,
        rng,
        pos,
        source_context.is_some(),
    );
    let id = spawn(world, rng, "oLava", pos);
    if source_context.is_some() {
        super::terrain::create_source_room_lava(world, rng, id);
    }
    #[cfg(test)]
    super::terrain::lava_source_birth_tests::after_birth(world, rng, trace, id);
}

fn ground(area: Area, yeti: bool, certain: bool, rng: &mut Rng) -> &'static str {
    let (rare, common, denominator) = match area {
        Area::Jungle => return "oLush",
        Area::Ice if yeti => ("oDark", "oIce", 6),
        Area::Ice => ("oIce", "oDark", 10),
        Area::Temple if certain && rng.chance(1, 100) => return "oLush",
        _ => ("oBlock", super::base_room_material(area), 10),
    };
    if rng.chance(1, denominator) {
        rare
    } else {
        common
    }
}

fn roll_object(rng: &mut Rng, choices: &[(u32, &'static str)]) -> Option<&'static str> {
    choices
        .iter()
        .find_map(|&(denominator, object)| rng.chance(1, denominator).then_some(object))
}

fn place_treasure(world: &mut World, rng: &mut Rng, object: &str, origin: Vec2) {
    let dy = match object {
        "oRubyBig" | "oSapphireBig" | "oEmeraldBig" => 12.0,
        _ => 8.0,
    };
    spawn(world, rng, object, offset(origin, 8.0, dy));
}

fn place(world: &mut World, rng: &mut Rng, object: &str, origin: Vec2) {
    spawn(world, rng, object, origin);
}

fn stamp_biome(
    world: &mut World,
    rng: &mut Rng,
    dialect: TileDialect,
    tile: TemplateTile,
    occupied: bool,
    source_context: Option<GenerationContext>,
) {
    use TileDialect::*;
    let TemplateTile { symbol, x, y } = tile;
    if occupied && requires_clear_cell(dialect, symbol) {
        return;
    }
    let origin = tile.origin();
    let center = offset(origin, 8.0, 8.0);
    match (dialect, symbol) {
        (Mines | Yeti, b'A') => altar(world, rng, origin, false),
        (Mines | Yeti, b'a') | (Jungle | Market, b'c') => place(world, rng, "oChest", origin),
        (Ice | Boss, b'a') => {
            rng.range(1);
            place(
                world,
                rng,
                "oChest",
                if dialect == Ice { origin } else { center },
            );
        }
        (Mines | Yeti, b'S') => place(world, rng, "oSnake", origin),
        (Mines | Yeti, b'T') => place(world, rng, "oRubyBig", center),
        (Jungle | Market | Yeti, b's') => place(world, rng, "oSpikes", origin),
        (Jungle | Market | Ice | Boss, b'w') => place(world, rng, "oWaterSwim", origin),
        (Temple | Boss, b'C') => place(world, rng, "oCeilingTrap", origin),
        // Only scrRoomGen5 creates both fakes before the door.
        (Temple | Boss, b'D') => fake_door(
            world,
            rng,
            origin,
            dialect == Temple || source_context.is_none(),
        ),
        (Ice | Yeti, b'i' | b'j') => room_terrain(world, rng, x, y, "oIce", source_context),
        (Mines, b'B') => tiki(world, rng, origin),
        (Mines, b's') => {
            if rng.chance(1, 10) {
                spawn(world, rng, "oSnake", origin);
            } else if rng.chance(1, 2) {
                room_terrain(world, rng, x, y, "oBrick", source_context);
            }
        }
        (Mines, b'M') => {
            room_terrain(world, rng, x, y, "oBrick", source_context);
            free_item(world, rng, "oMattock", center);
        }
        (Jungle | Market, b't') => room_terrain(world, rng, x, y, "oTemple", source_context),
        (Jungle, b'r') => {
            let object = if rng.chance(1, 2) { "oTemple" } else { "oLush" };
            room_terrain(world, rng, x, y, object, source_context);
        }
        (Jungle | Market, b'3') => {
            if rng.chance(1, 2) {
                spawn(world, rng, "oWaterSwim", origin);
            } else {
                room_terrain(world, rng, x, y, "oLush", source_context);
            }
        }
        (Market, b'G') => climbable(world, rng, x, y, "oLadderOrange", origin),
        (Market, b'H') => climbable(world, rng, x, y, "oLadderTop", origin),
        (Jungle | Market, b'd') => {
            spawn(world, rng, "oWaterSwim", origin);
            spawn(world, rng, "oChest", origin);
        }
        (Jungle, b'v') => {
            spawn(world, rng, "oWaterSwim", origin);
            room_terrain(world, rng, x, y, "oLush", source_context);
        }
        (Jungle, b',') => {
            spawn(world, rng, "oWaterSwim", origin);
            if rng.chance(1, 2) {
                room_terrain(world, rng, x, y, "oLush", source_context);
            }
        }
        (Jungle, b'J') => {
            spawn(world, rng, "oWaterSwim", origin);
            spawn(world, rng, "oJaws", origin);
        }
        (Jungle, b'C') => {
            spawn(world, rng, "oCrystalSkull", offset(origin, 16.0, 12.0));
        }
        (Market, b'A') => {
            let ankh = spawn_mut(world, rng, "oAnkh", center);
            ankh.data.insert("cost".into(), 50000.0);
        }
        (Jungle | Market, b'B') => {
            let id = spawn(world, rng, "oTrapBlock", origin);
            if dialect == Jungle {
                let idol = world
                    .first_stored("oGoldIdol")
                    .map_or(origin.x, |e| e.pos.x);
                world.entity_mut(id).unwrap().data.insert(
                    "deathTimer".into(),
                    (40.0 - (origin.x - (idol - 8.0)).abs()).max(0.0),
                );
            }
        }
        // rand(1,2) is always nonzero in the original condition: jars are unreachable here.
        (Jungle | Market, b'p') => {
            rng.range(2);
            spawn(world, rng, "oFakeBones", origin);
        }
        (Jungle | Market, b'T') => tree(
            world,
            rng,
            x,
            y,
            origin,
            source_context.is_some_and(|context| context.has_cemetery),
        ),
        (Yeti, b't') => place(world, rng, "oThinIce", origin),
        (Yeti, b'B') => place(world, rng, "oGiantTikiHead", offset(origin, 16.0, 12.0)),
        (Yeti, b'Y') => place(world, rng, "oYetiKing", origin),
        (Yeti, b'y') | (Ice, b'Y') => place(world, rng, "oYeti", origin),
        (Ice, b'A') => ship(world, rng, tile, "sAlienTop", 9005.0),
        (Ice, b'B') => ship(world, rng, tile, "sAlienFloor", 9005.0),
        (Ice, b'b') => {
            if rng.chance(1, 2) {
                let obj = ground(Area::Ice, false, true, rng);
                room_terrain(world, rng, x, y, obj, source_context);
            } else {
                ship(world, rng, tile, "sAlienFloor", 9005.0);
            }
        }
        (Ice, b'C') => {
            ship(world, rng, tile, "sAlienFront", 9005.0);
            ship(world, rng, tile.below(1), "sAlienFront", 160.0);
            ship(world, rng, tile.below(2), "sAlienFront2", 160.0);
        }
        (Ice, b'D') => ship(world, rng, tile, "sAlienFront3", 9005.0),
        (Ice, b'E') => {
            let ship = decoration(world, rng, "bgAlienShip", origin);
            ship.data
                .insert("variant".into(), f64::from(rng.chance(1, 3)));
        }
        (Ice, b'G') => {
            decoration(world, rng, "bgAlienShip2", origin);
        }
        (Ice, b'X') => place(world, rng, "oAlienBoss", origin),
        (Ice, b'T') => {
            room_terrain(world, rng, x, y, "oDark", source_context);
            free_item(world, rng, "oJetpack", center);
        }
        (Ice, b't') => place(world, rng, "oBarrierEmitter", origin),
        (Ice, b'c') => place(world, rng, "oThinIce", origin),
        (Ice, b'M') => moai(world, rng, origin),
        (Ice, b'm') => {
            room_terrain(world, rng, x, y, "oDark", source_context);
            terrain_property(world, x, y, "invincible", 1.0);
        }
        (Ice, b'f') => place(world, rng, "oDarkFall", origin),
        (Temple, b'3') => {
            if rng.chance(1, 2) {
                room_lava(world, rng, origin, source_context);
            } else {
                room_terrain(world, rng, x, y, "oTemple", source_context);
            }
        }
        (Temple, b'R') => {
            room_terrain(world, rng, x, y, "oTemple", source_context);
            terrain_treasure(world, x, y, "Big Ruby");
        }
        (Temple, b'a') => place(world, rng, "oChest", center),
        (Temple, b'c') => {
            let object = if rng.chance(1, 2) { "oChest" } else { "oCrate" };
            spawn(world, rng, object, offset(origin, 8.0, 8.0));
        }
        (Temple, b't') => {
            let object = roll_object(
                rng,
                &[(120, "oRubyBig"), (80, "oSapphireBig"), (60, "oEmeraldBig")],
            )
            .unwrap_or("oGoldBars");
            place_treasure(world, rng, object, origin);
        }
        (Temple, b'X') => xoc(world, rng, x, y, origin),
        (Temple, b';') => {
            free_item(world, rng, "oDamsel", offset(origin, 8.0, 8.0));
            spawn(world, rng, "oGoldIdol", offset(origin, 24.0, 12.0));
        }
        (Temple, b'B') => {
            rng.range(1);
            spawn(world, rng, "oTrapBlock", origin);
        }
        (Temple, b'?') => place(world, rng, "oTombLord", origin),
        (Temple, b'p') => place(world, rng, "oLampRed", origin),
        (Temple, b'w') => room_lava(world, rng, origin, source_context),
        (Temple, b'd') => room_terrain(world, rng, x, y, "oLush", source_context),
        (Temple, b'e') if rng.chance(1, 2) => {
            room_terrain(world, rng, x, y, "oLush", source_context)
        }
        (Temple, b'T') => tree(world, rng, x, y, origin, false),
        (Boss, b'T') => {
            let treasure = roll_object(
                rng,
                &[
                    (15, "oChest"),
                    (6, "oGoldBars"),
                    (6, "oEmeraldBig"),
                    (8, "oSapphireBig"),
                    (10, "oRubyBig"),
                    (10, "oCrate"),
                ],
            );
            if let Some(object) = treasure {
                place_treasure(world, rng, object, origin);
            } else {
                let object = ground(Area::Boss, false, true, rng);
                room_terrain(world, rng, x, y, object, source_context);
            }
        }
        (Boss, b't') => place(world, rng, "oThwompTrap", origin),
        _ => {}
    }
}

fn tiki(w: &mut World, r: &mut Rng, p: Vec2) {
    spawn(w, r, "oGiantTikiHead", offset(p, 16.0, 12.0));
    let body = decoration(w, r, "bgTiki", offset(p, 0.0, 32.0));
    body.data.insert("depth".into(), 10001.0);
    for (dx, source_y) in [(32.0, 0.0), (-16.0, 16.0)] {
        let source_x = f64::from(r.range(3)) * 16.0;
        let source = Vec2::new(source_x, source_y);
        decoration_tile(w, r, "bgTikiArms", offset(p, dx, 32.0), source, 10001.0);
    }
}

fn moai(w: &mut World, r: &mut Rng, p: Vec2) {
    for (object, dx, dy) in [
        ("oMoai", 0.0, 0.0),
        ("oMoai2", 16.0, 0.0),
        ("oMoai3", 32.0, 0.0),
        ("oMoaiInside", 16.0, 16.0),
    ] {
        let segment = spawn_mut(w, r, object, offset(p, dx, dy));
        segment.data.insert("invincible".into(), 1.0);
    }
    for dy in [16.0, 32.0] {
        super::terrain::decoration(w, "bgAlienShip3", offset(p, 16.0, dy), 0.0, 16.0, 150.0);
    }
    spawn(w, r, "oThinIce", offset(p, 16.0, 32.0));
    let exit = spawn_mut(w, r, "oExit", offset(p, 16.0, 48.0));
    exit.text.insert("type".into(), "Moai Exit".into());
    free_item(w, r, "oCrown", offset(p, 24.0, 56.0));
}
fn xoc(w: &mut World, r: &mut Rng, x: usize, y: usize, p: Vec2) {
    for dy in 0..6 {
        for dx in 0..5 {
            w.set_tile(x + dx, y + dy, "oXocBlock");
            let treasure = match (dx, dy) {
                (2, 1) => "Diamond",
                (1 | 3, 2) => "Sapphire",
                (0 | 4, 3) => "Emerald",
                (2, 4) => "Ruby",
                _ => "",
            };
            if !treasure.is_empty() {
                terrain_treasure(w, x + dx, y + dy, treasure);
            }
            let source = Vec2::new(dx as f64 * 16.0, dy as f64 * 16.0);
            let origin = offset(p, source.x, source.y);
            decoration_tile(w, r, "bgLadyXoc", origin, source, 99.0);
        }
    }
}

fn offset(p: Vec2, x: f64, y: f64) -> Vec2 {
    Vec2::new(p.x + x, p.y + y)
}
fn spawn(world: &mut World, rng: &mut Rng, object: &str, origin: Vec2) -> u64 {
    spawn_mut(world, rng, object, origin).id
}

fn spawn_mut<'a>(
    world: &'a mut World,
    rng: &mut Rng,
    object: &str,
    origin: Vec2,
) -> &'a mut Entity {
    let id = crate::creation::spawn_generated_entity(world, rng, object, origin);
    let source_keeper = world.source_create_projection && object == "oShopkeeper";
    let level = world.level;
    let entity = world
        .entity_mut(id)
        .expect("generated room instance remains live");
    if source_keeper {
        // oShopkeeper.Create inherits oEnemy's fields, then sets favor=12 and
        // betValue=1000+global.currLevel*500. The shop-symbol producer writes
        // style after this synchronous Create returns.
        let bet_value = 1000.0 + f64::from(level) * 500.0;
        entity.data.insert("favor".into(), 12.0);
        entity.data.insert("betValue".into(), bet_value);
    }
    // Entity::new derives collision membership from the original parent chain.
    // In particular, oTreeBranch is a one-way oPlatform and oTempleFake is
    // decoration while its door remains; neither belongs to the oSolid family.
    if object == "oDarkFall" {
        entity.set_movement_bounds([0.0, 0.0, 16.0, 8.0]);
    }
    entity
}

/// Historical tile-stamping occupancy adapter. SourceClassicV2 uses the
/// explicit active `oSolid` family query below instead.
fn solid_point(world: &World, point: Vec2) -> bool {
    world.solid_point_except(point, 0)
}

fn source_solid_point(world: &World, point: Vec2) -> bool {
    world.solid_point_active(point, crate::CollisionPrecision::BoundingBox, None)
}

fn climbable(world: &mut World, rng: &mut Rng, x: usize, y: usize, object: &str, point: Vec2) {
    // GameMaker can place a ladder atop an already created door support. Keep
    // both collision layers rather than replacing the support with a ladder.
    if world
        .tile(x as i32, y as i32)
        .is_some_and(|tile| tile.is_solid())
    {
        spawn(world, rng, object, point);
    } else {
        world.set_tile(x, y, object);
    }
}
fn free_item(world: &mut World, rng: &mut Rng, object: &str, origin: Vec2) {
    let item = spawn_mut(world, rng, object, origin);
    item.data.insert("cost".into(), 0.0);
    item.data.insert("forSale".into(), 0.0);
}

fn sale_damsel(world: &mut World, rng: &mut Rng, origin: Vec2) {
    let cost = 15000.0 * f64::from(world.level);
    let damsel = spawn_mut(world, rng, "oDamsel", offset(origin, 8.0, 8.0));
    damsel.data.insert("forSale".into(), 1.0);
    damsel.data.insert("status".into(), 5.0);
    damsel.state = 5;
    damsel.data.insert("cost".into(), cost);
}

fn fake_door(w: &mut World, r: &mut Rng, p: Vec2, door_first: bool) {
    if door_first {
        spawn(w, r, "oDoor", p);
    }
    spawn(w, r, "oTempleFake", p);
    spawn(w, r, "oTempleFake", offset(p, 0.0, 16.0));
    if !door_first {
        spawn(w, r, "oDoor", p);
    }
}
fn decoration<'a>(
    world: &'a mut World,
    rng: &mut Rng,
    background: &str,
    origin: Vec2,
) -> &'a mut Entity {
    let tile = spawn_mut(world, rng, "oGenerationDecoration", origin);
    tile.sprite = background.into();
    tile.data.insert("decoration".into(), 1.0);
    tile
}

fn decoration_tile(
    world: &mut World,
    rng: &mut Rng,
    background: &str,
    origin: Vec2,
    source: Vec2,
    depth: f64,
) {
    let tile = decoration(world, rng, background, origin);
    for (key, value) in [
        ("source_x", source.x),
        ("source_y", source.y),
        ("source_w", 16.0),
        ("source_h", 16.0),
        ("depth", depth),
    ] {
        tile.data.insert(key.into(), value);
    }
}

fn altar(w: &mut World, r: &mut Rng, p: Vec2, sacrifice: bool) {
    let (left, right) = if sacrifice {
        ("oSacAltarLeft", "oSacAltarRight")
    } else {
        ("oAltarLeft", "oAltarRight")
    };
    for (object, dx) in [(left, 0.0), (right, 16.0)] {
        let q = offset(p, dx, 0.0);
        w.set_tile((q.x / 16.0) as usize, (q.y / 16.0) as usize, object);
    }
    if sacrifice {
        decoration(w, r, "bgKaliBody", offset(p, -16.0, -48.0));
        let head = spawn(w, r, "oKaliHead", offset(p, 16.0, -64.0));
        crate::traps::initialize_kali_head(w, r, head);
    }
}

// World tiles currently carry names only. Invisible overlays preserve source per-instance properties.
pub(super) fn terrain_property(w: &mut World, x: usize, y: usize, key: &str, value: f64) -> u64 {
    let p = Vec2::new(x as f64 * 16.0 + 8.0, y as f64 * 16.0 + 8.0);
    let existing = w.terrain_metadata_at_center(p).map(|e| e.id);
    let metadata = match existing {
        Some(id) => w.entity_mut(id).unwrap(),
        None => w.spawn_hidden_terrain_metadata(p),
    };
    metadata.data.insert(key.into(), value);
    metadata.id
}
fn terrain_treasure(w: &mut World, x: usize, y: usize, treasure: &str) {
    let id = terrain_property(w, x, y, "embedded_treasure", 1.0);
    w.entity_mut(id)
        .unwrap()
        .text
        .insert("treasure".into(), treasure.into());
}
fn ship(world: &mut World, rng: &mut Rng, tile: TemplateTile, sprite: &str, depth: f64) {
    world.set_tile(tile.x, tile.y, "oAlienShip");
    let id = terrain_property(world, tile.x, tile.y, "alien_ship", 1.0);
    world
        .entity_mut(id)
        .unwrap()
        .text
        .insert("terrain_sprite".into(), sprite.into());
    decoration_tile(
        world,
        rng,
        "bgAlienShip3",
        tile.origin(),
        Vec2::default(),
        depth,
    );
}

fn tree(w: &mut World, r: &mut Rng, x: usize, y: usize, p: Vec2, cemetery: bool) {
    w.set_tile(x, y, "oTree");
    crate::world_events::initialize_tree(w, x, y);
    let mut ty = y as i32 - 1;
    let mut right = false;
    let mut left = false;
    for m in 0..5 {
        if r.range(m + 1) > 2 {
            break;
        }
        if [-1, 0, 1].iter().any(|dx| {
            solid_point(
                w,
                Vec2::new((x as i32 + dx) as f64 * 16.0, (ty - 1) as f64 * 16.0),
            )
        }) {
            break;
        }
        if ty < 0 {
            break;
        }
        w.set_tile(x, ty as usize, "oTree");
        crate::world_events::initialize_tree(w, x, ty as usize);
        if m < 4 {
            for (dx, previous_branch) in [(16.0, &mut right), (-16.0, &mut left)] {
                let grow_branch = r.range(5) < 3 && !*previous_branch;
                if grow_branch {
                    let origin = Vec2::new(p.x + dx, f64::from(ty) * 16.0);
                    let branch = spawn_mut(w, r, "oTreeBranch", origin);
                    if cemetery {
                        branch.set_sprite("sTreeBranchDeadR");
                    }
                }
                *previous_branch = grow_branch;
            }
        }
        ty -= 1;
    }
    let top = Vec2::new(p.x, ty as f64 * 16.0 + 16.0);
    for dx in [-16.0, 16.0] {
        let id = spawn(w, r, "oLeaves", offset(top, dx, 0.0));
        // Create chooses its orientation immediately, using only instances
        // already present. The coordinator applies the cemetery sprite variant
        // before the first frame, without changing these equal-sized masks.
        crate::world_events::initialize_leaves(w, id, false);
    }
}

fn shop_candidate(rng: &mut Rng, style: &str, attempts: u32) -> &'static str {
    let retry_odds = attempts.max(1);
    let (stock, overrides): (&[&str], &[(u32, &str)]) = match style {
        "Bomb" => return roll_object(rng, &[(5, "oPaste"), (4, "oBombBox")]).unwrap_or("oBombBag"),
        "Weapon" => (
            &["oPistol", "oMachete", "oBombBag", "oBow"],
            &[(12, "oWebCannon"), (10, "oShotgun"), (6, "oBombBox")],
        ),
        "Clothing" => (
            &[
                "oSpringShoes",
                "oSpectacles",
                "oGloves",
                "oMitt",
                "oCapePickup",
                "oSpikeShoes",
            ],
            &[(retry_odds, "oRopePile")],
        ),
        "Rare" => (
            &[
                "oSpringShoes",
                "oCompass",
                "oMattock",
                "oSpectacles",
                "oJetpack",
                "oGloves",
                "oMitt",
                "oWebCannon",
                "oCapePickup",
                "oTeleporter",
                "oSpikeShoes",
            ],
            &[(retry_odds, "oBombBox")],
        ),
        _ => (
            &["oBombBag", "oRopePile", "oParaPickup"],
            &[(20, "oMattock"), (10, "oGloves"), (10, "oCompass")],
        ),
    };
    let index = rng.range(stock.len() as u32) as usize;
    if style == "Weapon" && attempts == 0 {
        return "oBombBag";
    }
    roll_object(rng, overrides).unwrap_or(stock[index])
}

fn shop_item(w: &mut World, r: &mut Rng, p: Vec2, style: &str) {
    let mut attempts = 20_u32;
    let object = loop {
        let candidate = shop_candidate(r, style, attempts);
        let duplicate = w.entities.iter().any(|e| e.alive && e.object == candidate);
        if !duplicate
            || matches!(
                candidate,
                "oBombBag" | "oBombBox" | "oRopePile" | "oParaPickup"
            )
        {
            break candidate;
        }
        attempts = attempts.saturating_sub(1);
    };
    let dy = match object {
        "oBombBox" if style == "Weapon" => 10.0,
        "oGloves" | "oMitt" | "oJetpack" | "oBombBox" => 8.0,
        "oPistol" | "oMachete" | "oBow" | "oWebCannon" | "oShotgun" | "oTeleporter" => 12.0,
        "oRopePile" => 11.0,
        _ => 10.0,
    };
    let level = w.level;
    let e = spawn_mut(w, r, object, offset(p, 8.0, dy));
    let base = classic_pickup_price(object);
    e.data
        .insert("cost".into(), classic_shop_price(base, level));
    e.data.insert("forSale".into(), 1.0);
    if level > 2 {
        // scrShopItemsGen updates buyMessage after Create alongside the
        // inflated price. Generated stock predates Game Create, so its source
        // type/shopDesc fields come from the object-name fallback.
        let description = crate::enemies::shop_dialogue::scaled_shop_description(e);
        let cost = e.value("cost").max(0.0) as u32;
        let message = format!("{description} FOR ${cost}.");
        e.text.insert("buyMessage".into(), message);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{InputFrame, RulesPreset};
    fn room(w: &mut World, symbols: &str) {
        let template = format!("{symbols:0<80}");
        stamp_historical_at(w, &mut Rng::new(42), &template, 1, 1, false, "General");
    }

    #[test]
    fn terrain_property_skips_metadata_retired_by_source_terrain_create() {
        let mut world = World::new(20, 16, Area::Mines, 1);
        world.name = "Mines".into();
        world.set_tile(6, 6, "oBrick");
        let old = terrain_property(&mut world, 6, 6, "shopWall", 1.0);

        super::super::terrain::create_source_room_terrain(
            &mut world,
            &mut Rng::new(17),
            6,
            6,
            super::super::GenerationContext::default(),
        );
        assert!(
            world.entity(old).is_none(),
            "terrain Create retires old proxy"
        );

        let live = terrain_property(&mut world, 6, 6, "shopWall", 1.0);
        assert_ne!(live, old);
        let metadata = world.entity(live).expect("property attaches to live proxy");
        assert_eq!(metadata.value("shopWall"), 1.0);
        assert_eq!(metadata.text.get("type").map(String::as_str), Some("None"));
    }

    #[test]
    fn generated_damsel_create_precedes_free_and_shop_producer_overrides() {
        let mut world = World::new(12, 12, Area::Jungle, 5);
        let mut rng = Rng::new(17);
        free_item(&mut world, &mut rng, "oDamsel", Vec2::new(40.0, 40.0));
        sale_damsel(&mut world, &mut rng, Vec2::new(64.0, 32.0));
        let free = &world.entities[0];
        let shop = &world.entities[1];
        for damsel in [free, shop] {
            assert_eq!(damsel.value("npc_local_created"), 1.0);
        }
        assert_eq!(free.value("cost"), 0.0);
        assert_eq!(free.value("forSale"), 0.0);
        assert_eq!(shop.value("cost"), 75000.0);
        assert_eq!(shop.value("forSale"), 1.0);
        for damsel in [free, shop] {
            assert!(damsel.data.contains_key("forSale"));
            assert!(!damsel.data.contains_key("for_sale"));
        }
        assert_eq!(shop.state, 5);
        assert_eq!(rng.next_u64(), Rng::new(17).next_u64());
    }

    #[test]
    fn generated_tree_metadata_keeps_bottom_to_top_source_creation_order() {
        let mut world = World::new(42, 34, Area::Jungle, 5);
        tree(
            &mut world,
            &mut Rng::new(42),
            10,
            10,
            Vec2::new(160.0, 160.0),
            false,
        );
        let trunks: Vec<_> = world
            .entities
            .iter()
            .enumerate()
            .filter(|(_, e)| e.object == "oTerrainMetadata" && e.value("tree_initialized") != 0.0)
            .collect();
        assert!(
            trunks.len() > 2,
            "fixture must exercise interleaved trunk and branch creation"
        );
        assert!(world.has_stored("oTreeBranch"));
        for pair in trunks.windows(2) {
            assert_eq!(pair[0].1.pos.y - pair[1].1.pos.y, 16.0);
            assert!(pair[0].0 < pair[1].0);
        }
        for (index, branch) in world
            .entities
            .iter()
            .enumerate()
            .filter(|(_, e)| e.object == "oTreeBranch")
        {
            let trunk = trunks
                .iter()
                .find(|(_, trunk)| trunk.pos.y == branch.pos.y + 8.0)
                .unwrap();
            assert!(
                trunk.0 < index,
                "Tree Step must precede its newly created branch"
            );
            if let Some(next) = trunks
                .iter()
                .find(|(_, next)| next.pos.y == trunk.1.pos.y - 16.0)
            {
                assert!(
                    index < next.0,
                    "branch belongs between consecutive source Tree creations"
                );
            }
        }
        let last_trunk = trunks.last().unwrap().0;
        assert!(
            world
                .entities
                .iter()
                .enumerate()
                .filter(|(_, e)| e.object == "oLeaves")
                .all(|(index, _)| index > last_trunk)
        );
    }

    #[test]
    fn source_cemetery_tree_branch_create_suppresses_covered_destroy_leaf_and_rng() {
        let mut world = World::new(20, 20, Area::Jungle, 5);
        world.name = "Cemetery".into();
        let mut rng = Rng::new(3);
        stamp_biome(
            &mut world,
            &mut rng,
            TileDialect::Jungle,
            TemplateTile {
                symbol: b'T',
                x: 10,
                y: 10,
            },
            false,
            Some(super::super::GenerationContext {
                has_spectacles: false,
                has_cemetery: true,
                has_city_of_gold: false,
            }),
        );

        assert_eq!(rng.state_bits(), 1_638_206_372);
        let covered = world
            .entities
            .iter()
            .find(|entity| entity.object == "oTreeBranch" && entity.pos == Vec2::new(176.0, 96.0))
            .expect("seed 3 grows the source branch below the top-right leaf");
        let covered_id = covered.id;
        assert_eq!(covered.sprite, "sTreeBranchDeadR");
        let source_leaves = world.live_named("oLeaves").count();
        assert_eq!(source_leaves, 2);

        super::super::canopy::trees_and_branches(&mut world, &mut rng, true);

        assert!(world.entity(covered_id).is_none());
        assert_eq!(
            world.live_named("oLeaves").count(),
            source_leaves,
            "dead branch Destroy emits no leaf"
        );
        assert_eq!(rng.state_bits(), 1_638_206_372);
    }

    #[test]
    fn source_living_tree_branch_destroy_keeps_its_leaf_and_rng_draws() {
        let mut world = World::new(20, 20, Area::Jungle, 5);
        let mut rng = Rng::new(3);
        stamp_biome(
            &mut world,
            &mut rng,
            TileDialect::Jungle,
            TemplateTile {
                symbol: b'T',
                x: 10,
                y: 10,
            },
            false,
            Some(super::super::GenerationContext::default()),
        );
        let covered = world
            .entities
            .iter()
            .find(|entity| entity.object == "oTreeBranch" && entity.pos == Vec2::new(176.0, 96.0))
            .expect("seed 3 grows the source branch below the top-right leaf");
        let covered_id = covered.id;
        assert_eq!(covered.sprite, "sTreeBranchRight");
        let source_leaves = world.live_named("oLeaves").count();
        assert_eq!(source_leaves, 2);

        super::super::canopy::trees_and_branches(&mut world, &mut rng, false);

        assert!(world.entity(covered_id).is_none());
        let destroy_leaf = world
            .first_live("oLeaf")
            .expect("living branch Destroy births one leaf");
        assert_eq!(destroy_leaf.pos, Vec2::new(182.0, 103.0));
        assert_eq!(world.live_named("oLeaves").count(), source_leaves);
        assert_eq!(rng.state_bits(), 1_155_990_528);
    }

    #[test]
    fn tree_creation_reuses_cell_metadata_without_losing_fields_or_identity() {
        let mut world = World::new(42, 34, Area::Jungle, 5);
        let reused = world.spawn("oTerrainMetadata", Vec2::new(168.0, 168.0));
        world
            .entity_mut(reused)
            .unwrap()
            .data
            .insert("author_marker".into(), 73.0);
        let prior = world.spawn("oRock", Vec2::new(32.0, 32.0));
        tree(
            &mut world,
            &mut Rng::new(42),
            10,
            10,
            Vec2::new(160.0, 160.0),
            false,
        );
        assert_eq!(world.entities[0].id, prior);
        assert_eq!(
            world.entities[1].id, reused,
            "reused metadata must move to the source Tree creation position"
        );
        let metadata = world.entity(reused).unwrap();
        assert_eq!(metadata.value("author_marker"), 73.0);
        assert_eq!(metadata.value("tree_initialized"), 1.0);
        assert_eq!(
            world
                .entities
                .iter()
                .filter(|e| e.object == "oTerrainMetadata" && e.pos == Vec2::new(168.0, 168.0))
                .count(),
            1
        );
    }

    #[test]
    fn kali_create_draws_before_following_prize_in_normal_area_alphabets() {
        for (area, name) in [
            (Area::Mines, "Mines"),
            (Area::Jungle, "Jungle"),
            (Area::Ice, "Ice Caves"),
            (Area::Temple, "Temple"),
        ] {
            // Each source scrRoomGen* creates the head synchronously for x;
            // its Create rand(1,3) precedes q's unused rand(1,6) and item roll.
            for seed in [1, 42, 123, 2026] {
                let mut world = World::new(42, 34, area, 2);
                world.name = name.into();
                let mut actual = Rng::new(seed);
                let mut source = actual.clone();
                let sprite = format!("sKaliHead{}", source.range(3) + 1);
                source.range(6);
                let prize = high_end_prize(&mut source);
                stamp_historical_at(
                    &mut world,
                    &mut actual,
                    &format!("xq{:0<78}", ""),
                    1,
                    1,
                    false,
                    "Craps",
                );
                let head = world.first_stored("oKaliHead").unwrap();
                assert_eq!(head.sprite, sprite, "{name}, seed {seed}");
                assert_eq!(head.value("kali_create_initialized"), 1.0);
                let head_id = head.id;
                let generated_prize = world
                    .entities
                    .iter()
                    .find(|e| e.value("inDiceHouse") != 0.0)
                    .unwrap();
                assert_eq!(generated_prize.object, prize, "{name}, seed {seed}");
                // The later dispatcher Create must retain this birth-time
                // choice and consume no additional generation RNG draw.
                crate::traps::initialize_kali_head(&mut world, &mut actual, head_id);
                assert_eq!(
                    actual.range(100000),
                    source.range(100000),
                    "{name}, seed {seed}"
                );
                assert_eq!(world.entity(head_id).unwrap().sprite, sprite);
            }
        }
    }

    #[test]
    fn kali_prize_weapon_create_prices_reach_pickup_and_theft_steps() {
        for (object, cost, pickup_message) in [
            ("oShotgun", 15000.0, "YOU GOT A SHOTGUN!"),
            ("oMattock", 8000.0, "YOU GOT A MATTOCK!"),
            ("oPistol", 5000.0, "YOU GOT A PISTOL!"),
            ("oMachete", 7000.0, "YOU GOT A MACHETE!"),
        ] {
            // Kali Create and q's unused dice roll both run before the high-end
            // item draw in the real xq room alphabet.
            let seed = (0..20_000)
                .find(|seed| {
                    let mut source = Rng::new(*seed);
                    source.range(3);
                    source.range(6);
                    high_end_prize(&mut source) == object
                })
                .unwrap_or_else(|| panic!("no test seed generated {object}"));
            let mut world = World::new(42, 34, Area::Jungle, 2);
            world.name = "Jungle".into();
            let mut rng = Rng::new(seed);
            stamp_historical_at(
                &mut world,
                &mut rng,
                &format!("xq{:0<78}", ""),
                1,
                1,
                false,
                "Craps",
            );
            let prize_id = world
                .entities
                .iter()
                .find(|item| item.value("inDiceHouse") != 0.0)
                .expect("Kali room generated its q prize")
                .id;
            assert_eq!(world.entity(prize_id).unwrap().object, object);
            assert_eq!(world.entity(prize_id).unwrap().value("cost"), cost);

            // The source weapon Create price must be present before inherited
            // Item Step chooses the theft branch when no keeper remains.
            let mut thief = crate::Game::shell(seed, crate::RulesPreset::Classic);
            thief.world = world.clone();
            crate::items::step_instance(&mut thief, prize_id);
            assert_eq!(thief.data["itemsStolen"], 1.0, "{object}");
            assert_eq!(thief.lifetime_stats.items_stolen, 1, "{object}");
            assert_eq!(thief.world.entity(prize_id).unwrap().value("cost"), 0.0);

            // In the Dice House, a keeper preserves the price through Item
            // Step. Carrying the prize out then reaches the paid-weapon branch
            // of the source pickup/theft handler.
            let mut carrier = crate::Game::shell(seed, crate::RulesPreset::Classic);
            carrier.world = world;
            carrier.world.spawn("oShopkeeper", Vec2::new(24.0, 24.0));
            carrier.player.pos = Vec2::new(200.0, 32.0);
            carrier.player.held = Some(prize_id);
            carrier.world.entity_mut(prize_id).unwrap().held = true;
            crate::items::step_instance(&mut carrier, prize_id);
            assert_eq!(carrier.world.entity(prize_id).unwrap().value("cost"), cost);
            crate::economy::player_held_step(&mut carrier);
            assert_eq!(carrier.world.entity(prize_id).unwrap().value("cost"), 0.0);
            assert!(
                carrier.events.iter().any(|event| matches!(
                    event,
                    crate::GameEvent::Dialogue(message)
                        if message.first == pickup_message && message.ticks == 120
                )),
                "{object}"
            );
        }
    }

    #[test]
    fn dice_create_draws_before_following_prize_in_each_source_alphabet() {
        for (area, name, symbol) in [
            (Area::Mines, "Mines", 'd'),
            (Area::Ice, "Yeti Lair", 'd'),
            (Area::Jungle, "Jungle", 'u'),
            (Area::Ice, "Ice Caves", 'u'),
            (Area::Temple, "Temple", 'u'),
            (Area::Jungle, "Black Market", 'z'),
        ] {
            let mut world = World::new(42, 34, area, 2);
            world.name = name.into();
            let mut actual = Rng::new(123);
            let mut source = actual.clone();
            let values = [1 + source.range(6), 1 + source.range(6)];
            source.range(6); // q's source-local unused dice roll.
            let prize = high_end_prize(&mut source);
            stamp_historical_at(
                &mut world,
                &mut actual,
                &format!("{symbol}{symbol}q{:0<77}", ""),
                1,
                1,
                false,
                "Craps",
            );
            let dice: Vec<_> = world.stored_named("oDice").collect();
            assert_eq!(dice.len(), 2, "{name}");
            for (die, expected) in dice.into_iter().zip(values) {
                assert_eq!(die.value("value"), f64::from(expected), "{name}");
                assert_eq!(die.value("dice_create_initialized"), 1.0);
            }
            let generated_prize = world
                .entities
                .iter()
                .find(|e| e.value("inDiceHouse") != 0.0)
                .unwrap();
            assert_eq!(generated_prize.object, prize, "{name}");
            assert_eq!(actual.range(100000), source.range(100000), "{name}");
        }
    }

    #[test]
    fn origins_match_source_instead_of_unconditionally_centering_entities() {
        let mut w = World::new(42, 34, Area::Mines, 1);
        room(&mut w, "SaITM");
        for (object, p) in [
            ("oSnake", Vec2::new(16.0, 16.0)),
            ("oChest", Vec2::new(32.0, 16.0)),
            ("oGoldIdol", Vec2::new(64.0, 28.0)),
            ("oRubyBig", Vec2::new(72.0, 24.0)),
            ("oMattock", Vec2::new(88.0, 24.0)),
        ] {
            assert_eq!(
                w.entities.iter().find(|e| e.object == object).unwrap().pos,
                p,
                "{object}"
            );
        }
    }

    #[test]
    fn doors_have_centered_world_markers_and_original_instance_origins() {
        let mut w = World::new(42, 55, Area::Boss, 16);
        stamp_historical_at(
            &mut w,
            &mut Rng::new(4),
            &format!("{:0<80}", "9"),
            1,
            37,
            true,
            "General",
        );
        assert_eq!(w.entrance, Vec2::new(24.0, 600.0));
        assert_eq!(
            w.entities
                .iter()
                .find(|e| e.object == "oEntrance")
                .unwrap()
                .pos,
            Vec2::new(16.0, 592.0)
        );
        assert_eq!(w.tile(1, 38).unwrap().object, "oTemple");
        assert_eq!(
            w.entities
                .iter()
                .find(|e| e.object == "oTerrainMetadata")
                .unwrap()
                .value("invincible"),
            1.0
        );
    }

    #[test]
    fn ice_and_yeti_alphabets_are_distinct() {
        let mut normal = World::new(42, 34, Area::Ice, 10);
        room(&mut normal, "YTiL");
        assert!(normal.entities.iter().any(|e| e.object == "oYeti"));
        assert!(normal.entities.iter().any(|e| e.object == "oJetpack"));
        assert_eq!(normal.tile(4, 1).unwrap().object, "oVine");
        let mut yeti = World::new(42, 34, Area::Ice, 10);
        yeti.name = "Yeti Lair".into();
        room(&mut yeti, "YTiL");
        assert!(yeti.entities.iter().any(|e| e.object == "oYetiKing"));
        assert!(yeti.entities.iter().any(|e| e.object == "oRubyBig"));
        assert_eq!(yeti.tile(4, 1).unwrap().object, "oLadderOrange");
    }

    #[test]
    fn market_ankh_and_swimming_chests_keep_source_offsets() {
        let mut w = World::new(42, 34, Area::Jungle, 6);
        w.name = "Black Market".into();
        room(&mut w, "AdGH");
        let ankh = w.entities.iter().find(|e| e.object == "oAnkh").unwrap();
        assert_eq!(ankh.pos, Vec2::new(24.0, 24.0));
        assert_eq!(ankh.value("cost"), 50000.0);
        assert_eq!(
            w.entities
                .iter()
                .find(|e| e.object == "oChest")
                .unwrap()
                .pos,
            Vec2::new(32.0, 16.0)
        );
        assert_eq!(w.tile(3, 1).unwrap().object, "oLadderOrange");
        assert_eq!(w.tile(4, 1).unwrap().object, "oLadderTop");
    }

    #[test]
    fn shop_inventory_prices_use_original_bases_and_level_scaling() {
        for style in ["Bomb", "Weapon", "Clothing", "Rare", "General"] {
            let mut w = World::new(42, 34, Area::Mines, 4);
            stamp_historical_at(
                &mut w,
                &mut Rng::new(9),
                &format!("{:0<80}", "Kkiiii"),
                1,
                1,
                false,
                style,
            );
            assert_eq!(
                w.entities
                    .iter()
                    .find(|e| e.object == "oShopkeeper")
                    .unwrap()
                    .text
                    .get("style")
                    .unwrap(),
                style
            );
            assert_eq!(
                w.entities
                    .iter()
                    .find(|e| e.object == "oSign")
                    .unwrap()
                    .sprite,
                format!("sSign{style}")
            );
            let goods: Vec<_> = w
                .entities
                .iter()
                .filter(|e| e.value("forSale") == 1.0)
                .collect();
            assert_eq!(goods.len(), 4);
            assert!(
                goods
                    .iter()
                    .all(|e| e.value("cost") >= 1200.0 && e.pos.x % 16.0 == 8.0)
            );
            for item in goods {
                let description = crate::enemies::shop_dialogue::scaled_shop_description(item);
                if let Some(source_description) = match item.object.as_str() {
                    "oBombBag" => Some("A BAG OF 3 BOMBS"),
                    "oBow" => Some("BOW AND ARROWS"),
                    "oMachete" => Some("A MACHETE"),
                    "oSpectacles" => Some("A SPECTACLES"),
                    "oShotgun" => Some("A SHOTGUN"),
                    _ => None,
                } {
                    assert_eq!(description, source_description, "{}", item.object);
                }
                assert_eq!(
                    item.text.get("buyMessage"),
                    Some(&format!(
                        "{description} FOR ${}.",
                        item.value("cost") as u32
                    )),
                    "sale prompt must be regenerated after level-based price inflation: {}",
                    item.object
                );
            }
        }
    }

    #[test]
    fn source_shopkeeper_create_finishes_before_room_stock_births() {
        // scrRoomGen's ordinary shop room template reaches K before its four
        // i cells; scrShopItemsGen runs synchronously at each later cell.
        let template =
            "111111111111111111111111221111111l000211...000W010...00000k0..Kiiii000bbbbbbbbbb";
        assert_eq!(template.len(), 80);

        let mut world = World::new(42, 34, Area::Mines, 4);
        world.name = "Mines".into();
        world.source_create_projection = true;
        let mut rng = Rng::new(17);
        stamp_source_classic_at(
            &mut world,
            &mut rng,
            template,
            0,
            0,
            false,
            "Bomb",
            false,
            GenerationContext::default(),
        );

        let keeper = world
            .first_stored("oShopkeeper")
            .expect("source shop room creates its keeper");
        assert_eq!(keeper.value("source_generated_create_initialized"), 1.0);
        assert_eq!(keeper.value("favor"), 12.0);
        assert_eq!(keeper.value("betValue"), 3000.0);
        assert_eq!(keeper.text.get("style").map(String::as_str), Some("Bomb"));

        let stock: Vec<_> = world
            .entities
            .iter()
            .filter(|entity| entity.value("forSale") == 1.0)
            .collect();
        assert_eq!(stock.len(), 4);
        assert!(keeper.creation_serial < stock[0].creation_serial);
        assert!(
            stock
                .windows(2)
                .all(|pair| pair[0].creation_serial < pair[1].creation_serial)
        );
        assert!(
            stock
                .iter()
                .all(|item| item.value("source_generated_create_initialized") == 1.0)
        );
    }

    #[test]
    fn actual_pickup_prompt_uses_scaled_generated_weapon_price() {
        let (mut game, shotgun) = (0..128)
            .find_map(|seed| {
                let mut game = crate::Game::shell(seed, RulesPreset::Classic);
                game.world.name = "rLevel".into();
                game.world.level = 3;
                let mut rng = Rng::new(seed);
                shop_item(&mut game.world, &mut rng, Vec2::new(16.0, 46.0), "Weapon");
                let shotgun = game.world.first_stored("oShotgun")?.id;
                Some((game, shotgun))
            })
            .expect("bounded Weapon shop seeds must generate a shotgun");

        let mut room_path = [[0; 4]; 5];
        room_path[0][0] = 4;
        game.world.source_room_path = Some(room_path);
        game.world.set_tile_row(0..game.world.width, 4, "oTemple");
        game.player
            .place_at(game.world.entity(shotgun).unwrap().pos);
        game.player.grounded = true;
        let keeper = game.spawn("oShopkeeper", Vec2::new(128.0, 48.0));
        game.world
            .entity_mut(keeper)
            .unwrap()
            .text
            .insert("style".into(), "Weapon".into());

        let stock = game.world.entity(shotgun).unwrap();
        assert_eq!(stock.value("cost"), 16_500.0);
        assert_eq!(
            stock.text.get("buyMessage").map(String::as_str),
            Some("A SHOTGUN FOR $16500.")
        );
        game.step(&InputFrame::default());
        game.step(&frame!(down, attack, attack_pressed));
        assert_eq!(game.player.held, Some(shotgun));
        assert_eq!(
            game.events.iter().rev().find_map(|event| match event {
                crate::GameEvent::Dialogue(message) => Some(message.first.as_str()),
                _ => None,
            }),
            Some("A SHOTGUN FOR $16500."),
            "the actual pickup flow must display the generated sale price"
        );
    }

    #[test]
    fn temple_specials_preserve_embedded_treasure_and_free_rescue() {
        let mut w = World::new(42, 34, Area::Temple, 14);
        room(&mut w, "R;DX");
        assert!(
            w.entities
                .iter()
                .any(|e| e.text.get("treasure").is_some_and(|t| t == "Big Ruby"))
        );
        let damsel = w.entities.iter().find(|e| e.object == "oDamsel").unwrap();
        assert_eq!(damsel.pos, Vec2::new(40.0, 24.0));
        assert_eq!(damsel.value("forSale"), 0.0);
        assert_eq!(
            w.entities
                .iter()
                .filter(|e| e.object == "oTempleFake")
                .count(),
            2
        );
        assert!(w.tiles.iter().any(|t| t.object == "oXocBlock"));
    }

    #[test]
    fn source_temple_fake_door_birth_order_and_rng_match_literal_source() {
        let source = include_str!(
            "../../../../references/classic-1.1/Scripts/Level Generation/scrRoomGen4.gml"
        );
        let body = source
            .split("else if (tile == \"D\")")
            .nth(1)
            .expect("Temple D tile branch")
            .split("else if (tile == \"A\")")
            .next()
            .expect("end of Temple D tile branch");
        let expected_source_order: Vec<_> = body
            .lines()
            .filter_map(|line| {
                let call = line.split("instance_create(").nth(1)?;
                Some(call.split(");").next()?.rsplit(',').next()?.trim())
            })
            .collect();
        assert_eq!(
            expected_source_order,
            ["oDoor", "oTempleFake", "oTempleFake"]
        );

        // Every room cell reaches the Temple decoder's three earlier random
        // guards before D (or a nonmatching zero) ends the elseif chain.
        let decoder = source.split("// Generate the tiles").nth(1).unwrap();
        let mut predicate_widths = Vec::new();
        for line in decoder.lines() {
            let clause = line.trim();
            if clause.starts_with("else if (tile == \"D\"") {
                break;
            }
            if clause.starts_with("if (tile == \"") || clause.starts_with("else if (tile == \"") {
                if let Some(random) = clause.split("rand(1,").nth(1) {
                    predicate_widths
                        .push(random.split(')').next().unwrap().parse::<u32>().unwrap());
                }
            }
        }
        assert_eq!(predicate_widths, [2, 3, 4]);

        let mut world = World::new(20, 16, Area::Temple, 13);
        world.name = "Temple".into();
        let mut actual_rng = Rng::new(53);
        let mut expected_rng = actual_rng.clone();
        // The source Door -> MovingSolid -> Solid -> DrawnSprite Create chain
        // assigns fixed fields, and TempleFake has no Create or parent. Rust's
        // Door callbacks are RNG-free; moving::create_local draws only for SmashTraps.
        for _ in 0..80 {
            for width in &predicate_widths {
                expected_rng.range(*width);
            }
        }
        stamp_source_classic_at(
            &mut world,
            &mut actual_rng,
            &format!("D{}", "0".repeat(79)),
            3,
            3,
            false,
            "General",
            false,
            GenerationContext::default(),
        );

        let actual_order: Vec<_> = world
            .entities
            .iter()
            .filter(|entity| {
                entity.alive && matches!(entity.object.as_str(), "oDoor" | "oTempleFake")
            })
            .map(|entity| entity.object.as_str())
            .collect();
        assert_eq!(actual_order, expected_source_order);
        let births: Vec<_> = world
            .entities
            .iter()
            .filter(|entity| {
                entity.alive && matches!(entity.object.as_str(), "oDoor" | "oTempleFake")
            })
            .map(|entity| (entity.object.as_str(), entity.pos))
            .collect();
        assert_eq!(
            births,
            vec![
                ("oDoor", Vec2::new(48.0, 48.0)),
                ("oTempleFake", Vec2::new(48.0, 48.0)),
                ("oTempleFake", Vec2::new(48.0, 64.0)),
            ]
        );
        assert_eq!(actual_rng.state_bits(), expected_rng.state_bits());
    }

    #[test]
    fn boss_fake_door_birth_order_and_rng_match_literal_source() {
        let source = include_str!(
            "../../../../references/classic-1.1/Scripts/Level Generation/scrRoomGen5.gml"
        );
        let body = source
            .split("else if (tile == \"D\")")
            .nth(1)
            .expect("Boss D tile branch")
            .split('}')
            .next()
            .expect("Boss D tile branch body");
        let expected: Vec<_> = body
            .lines()
            .filter_map(|line| {
                let call = line.split("instance_create(").nth(1)?;
                Some(call.split(");").next()?.rsplit(',').next()?.trim())
            })
            .collect();
        assert_eq!(expected, ["oTempleFake", "oTempleFake", "oDoor"]);

        let mut world = World::new(42, 55, Area::Boss, 1);
        world.name = "Olmec's Lair".into();
        let mut rng = Rng::new(53);
        let mut expected_rng = rng.clone();
        for width in [2, 3, 4] {
            expected_rng.range(width);
        }
        stamp_source_classic_at(
            &mut world,
            &mut rng,
            "D",
            3,
            3,
            false,
            "General",
            false,
            GenerationContext::default(),
        );
        let actual: Vec<_> = world
            .entities
            .iter()
            .map(|entity| entity.object.as_str())
            .collect();
        assert_eq!(actual, expected);
        assert_eq!(rng.state_bits(), expected_rng.state_bits());

        let mut historical_world = World::new(42, 55, Area::Boss, 1);
        let mut historical_rng = Rng::new(53);
        stamp_historical_at(
            &mut historical_world,
            &mut historical_rng,
            "D",
            3,
            3,
            false,
            "General",
        );
        assert_eq!(
            historical_world
                .entities
                .iter()
                .map(|entity| entity.object.as_str())
                .collect::<Vec<_>>(),
            ["oDoor", "oTempleFake", "oTempleFake"]
        );
    }

    #[test]
    fn all_seven_source_decoders_preserve_ladder_and_platform_families() {
        for (area, name, ladder, top) in [
            (Area::Mines, "", "oLadderOrange", "oLadderTop"),
            (Area::Jungle, "", "oVine", "oVineTop"),
            (Area::Ice, "", "oVine", "oVine"),
            (Area::Temple, "", "oLadderOrange", "oLadderTop"),
            (Area::Boss, "", "oVine", "oVineTop"),
            (Area::Ice, "Yeti Lair", "oLadderOrange", "oLadderTop"),
            (Area::Jungle, "Black Market", "oVine", "oVineTop"),
        ] {
            let mut w = World::new(42, 55, area, 1);
            w.name = name.into();
            room(&mut w, "LP");
            assert_eq!(w.tile(1, 1).unwrap().object, ladder, "{area:?} {name}");
            assert_eq!(w.tile(2, 1).unwrap().object, top, "{area:?} {name}");
            assert!(!w.tile(1, 1).unwrap().is_solid());
            assert!(!w.tile(2, 1).unwrap().is_solid());
            assert!(w.tile(1, 1).unwrap().is_ladder());
            assert!(w.tile(2, 1).unwrap().is_ladder());
            assert_eq!(crate::catalog::is_a(top, "oPlatform"), top == "oLadderTop");
        }
    }

    #[test]
    fn source_collision_point_counts_dynamic_solids_but_ignores_platforms() {
        for (object, should_block) in [
            ("oPushBlock", true),
            ("oTrapBlock", true),
            ("oCeilingTrap", true),
            ("oTreeBranch", false),
            ("oLeaves", false),
            ("oTempleFake", false),
        ] {
            let mut w = World::new(42, 34, Area::Mines, 1);
            spawn(&mut w, &mut Rng::new(0), object, Vec2::new(16.0, 16.0));
            room(&mut w, "1");
            assert_eq!(
                w.tile(1, 1).unwrap().object.is_empty(),
                should_block,
                "{object}"
            );
        }
    }

    #[test]
    fn ladder_stamping_keeps_the_original_door_support_collision_layer() {
        let mut w = World::new(42, 34, Area::Mines, 1);
        let mut template = vec![b'0'; 80];
        template[0] = b'9';
        template[10] = b'L';
        room(&mut w, std::str::from_utf8(&template).unwrap());
        assert_eq!(w.tile(1, 2).unwrap().object, "oBrick");
        let ladder = w
            .entities
            .iter()
            .find(|e| e.object == "oLadderOrange")
            .unwrap();
        assert_eq!(ladder.pos, Vec2::new(16.0, 32.0));
        assert!(!ladder.solid);
    }

    #[test]
    fn moai_side_masks_span_four_rows_and_suppress_overlapping_terrain() {
        let mut w = World::new(42, 34, Area::Ice, 10);
        room(&mut w, "M");
        let left = w.entities.iter().find(|e| e.object == "oMoai").unwrap();
        assert_eq!(
            left.bounds(),
            crate::model::Rect::new(16.0, 16.0, 16.0, 64.0)
        );
        assert!(left.solid);
        assert_eq!(left.value("invincible"), 1.0);
        for row in 1..=4 {
            stamp_historical_at(&mut w, &mut Rng::new(0), "1", 1, row, false, "General");
            assert!(w.tile(1, row as i32).unwrap().object.is_empty());
        }
        assert_eq!(
            w.entities
                .iter()
                .filter(|e| matches!(
                    e.object.as_str(),
                    "oMoai" | "oMoai2" | "oMoai3" | "oMoaiInside"
                ))
                .count(),
            4
        );
    }

    #[test]
    fn generated_tree_branch_is_jump_through_and_supports_falling_player() {
        use crate::model::{Game, InputFrame, PlayerState, RulesPreset};
        let mut game = Game::shell(0, RulesPreset::Classic);
        game.world = World::new(20, 20, Area::Jungle, 5);
        let id = spawn(
            &mut game.world,
            &mut game.rng,
            "oTreeBranch",
            Vec2::new(80.0, 128.0),
        );
        assert!(!game.world.entity(id).unwrap().solid);
        game.player.pos = Vec2::new(88.0, 148.0);
        game.player.state = PlayerState::Jumping;
        game.player.vel.y = -6.0;
        game.tick = 1;
        crate::player::tick(&mut game, &InputFrame::default());
        assert!(
            game.player.pos.y < 148.0,
            "a branch must not block upward movement"
        );
        assert!(game.player.vel.y < 0.0);
        game.player.pos = Vec2::new(88.0, 118.0);
        game.player.state = PlayerState::Falling;
        game.player.vel.y = 3.0;
        game.tick += 1;
        crate::player::tick(&mut game, &InputFrame::default());
        assert_eq!(
            game.player.pos.y, 120.0,
            "falling must land on the platform top"
        );
    }

    #[test]
    fn falling_ice_and_spike_masks_use_source_origin_and_collision_bounds() {
        let mut w = World::new(42, 34, Area::Ice, 9);
        room(&mut w, "f7");
        let falling = w.entities.iter().find(|e| e.object == "oDarkFall").unwrap();
        assert_eq!(
            falling.bounds(),
            crate::model::Rect::new(16.0, 16.0, 16.0, 8.0)
        );
        // collision_point uses the sprite's inclusive mask, independent of the
        // eight-pixel custom rectangle used to move the falling block.
        assert!(!falling.bounds().contains(Vec2::new(16.0, 24.0)));
        assert!(solid_point(&w, Vec2::new(16.0, 24.0)));
        let spikes = w.entities.iter().find(|e| e.object == "oSpikes").unwrap();
        assert_eq!(
            spikes.bounds(),
            crate::model::Rect::new(32.0, 19.0, 16.0, 13.0)
        );
        assert!(!spikes.solid);
    }
}

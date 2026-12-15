//! Outer room selection precedes template alternatives, obstacle expansion and stamping.
//! HistoricalV1 skips some draws. SourceClassicV2 reproduces GM8 evaluation order.
use super::{Features, has, rand};
use crate::{GenerationRevision, Rng, World};
use std::borrow::Cow;
use std::collections::BTreeSet;

pub(super) struct Context<'a> {
    pub revision: GenerationRevision,
    pub script_name: &'a str,
    pub path: u8,
    pub above: u8,
    pub start: bool,
    pub end: bool,
    pub col: usize,
    pub row: usize,
    pub level: u32,
    pub flags: &'a BTreeSet<String>,
    pub world: &'a World,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Selection {
    pub kind: Cow<'static, str>,
    pub number: u32,
    pub shop: &'static str,
}

fn room(kind: impl Into<Cow<'static, str>>, number: u32) -> Selection {
    Selection {
        kind: kind.into(),
        number,
        shop: "General",
    }
}

fn shop_name(number: u32) -> &'static str {
    match number {
        2 => "Bomb",
        3 => "Weapon",
        4 => "Rare",
        5 => "Clothing",
        6 => "Craps",
        7 => "Kissing",
        _ => "General",
    }
}

fn yeti_king_present(world: &World) -> bool {
    world
        .active_family_entities("oYetiKing", None)
        .next()
        .is_some()
}

pub(super) fn select(rng: &mut Rng, context: &Context<'_>, features: &mut Features) -> Selection {
    #[cfg(test)]
    let before = trace_before(rng, context, features);
    let selection = select_inner(rng, context, features);
    #[cfg(test)]
    trace_after(rng, before, &selection, features);
    selection
}

// Historical fixed rooms consume no random draw.
fn boundary_roll(rng: &mut Rng, source: bool, lo: u32, hi: u32) -> u32 {
    if !source && lo == hi {
        lo
    } else {
        rand(rng, lo, hi)
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Generator {
    Mines,
    Jungle,
    Ice,
    Temple,
    Boss,
    Market,
    Yeti,
}
use Generator::*;

impl Context<'_> {
    fn generator(&self) -> Generator {
        match self.script_name {
            "scrRoomGen" => Mines,
            "scrRoomGen2" => Jungle,
            "scrRoomGen3" => Ice,
            "scrRoomGen4" => Temple,
            "scrRoomGen5" => Boss,
            "scrRoomGenMarket" => Market,
            "scrRoomGenYeti" => Yeti,
            _ => unreachable!("unknown generator {}", self.script_name),
        }
    }
}

fn select_inner(rng: &mut Rng, context: &Context<'_>, features: &mut Features) -> Selection {
    let source = context.revision == GenerationRevision::SourceClassicV2;
    let script = context.generator();
    if script == Boss {
        // scrRoomGen5:50-73 skips common side/main guards.
        return room(
            if context.row < 3 {
                "boss_upper"
            } else {
                "boss_lower"
            },
            rand(rng, 1, 6),
        );
    }
    if context.start {
        let (lo, hi) = match (script, context.path) {
            (Mines, 2) => (5, 8),
            (Mines, _) => (1, 4),
            (Ice | Temple, 2) => (2, 2),
            (Ice | Temple, _) => (1, 1),
            (_, 2) => (3, 4),
            _ => (1, 2),
        };
        return room("start", boundary_roll(rng, source, lo, hi));
    }
    if context.end {
        let (lo, hi) = match (script, context.above) {
            (Jungle, _) if has(context.flags, "lake") => (5, 5),
            (Mines, 2) => (2, 4),
            (Mines | Yeti, _) if context.above != 2 => (3, 6),
            (Ice | Temple, _) => (1, 1),
            (Yeti, 2) => (1, 4),
            (_, 2) => (1, 2),
            _ => (3, 4),
        };
        return room("end", boundary_roll(rng, source, lo, hi));
    }

    // GM8 evaluates both operands, even when path excludes a side room.
    let side = (source || context.path == 0)
        && match script {
            Mines => true,
            Jungle => rng.chance(2, 3),
            Ice => rng.chance(1, 2),
            Temple if source => rand(rng, 1, 4) > 1,
            Temple | Yeti => rng.chance(3, 4),
            Market | Boss => false,
        };
    if context.path == 0 && side {
        return room("side", side_room(rng, context, features, script, source));
    }
    if script == Ice {
        // scrRoomGen3:105 also draws for shop, special and landing paths.
        let main = (source || context.path <= 2) && rng.chance(9, 10);
        if context.path <= 2 && main {
            return room("main", rand(rng, 1, 9));
        }
    } else if context.path == 1 || (context.path == 0 && !(source && script == Market)) {
        let n = match script {
            Yeti if source => yeti_main(rng, context),
            Mines => rand(rng, 1, 12),
            Temple if !source || has(context.flags, "city_of_gold") => rand(rng, 1, 12),
            Market => rand(rng, 1, 8),
            _ => rand(rng, 1, 10),
        };
        return room("main", n);
    }
    if context.path == 3 && script != Ice {
        let max = match script {
            Mines => 8,
            Yeti => 9,
            Temple => 4,
            _ => 7,
        };
        return room("landing", rand(rng, 1, max));
    }
    if matches!(context.path, 4 | 5) {
        return shop(rng, context, features, script, source);
    }
    if source && script == Temple && matches!(context.path, 6..=9) {
        // scrRoomGen4:190-205 assigns literals, consuming no RNG.
        return room(format!("special_{}", context.path), 0);
    }
    let special = match (script, context.path) {
        (Jungle, 8) if context.above == 2 => Some(5),
        (Jungle, 7 | 8) => Some(8),
        (Ice, 6) => Some(2),
        (Mines | Yeti, 8 | 9) | (Jungle, 9) | (Ice, 7..=9) => Some(1),
        (_, 6..) if !source && !(script == Mines && context.path == 7) => Some(1),
        _ => None,
    };
    if let Some(high) = special {
        return room(format!("special_{}", context.path), rand(rng, 1, high));
    }
    let (lo, hi) = match script {
        Mines | Yeti if context.path == 7 => (4, 12),
        Mines | Yeti if context.above != 2 => (1, 12),
        Mines | Yeti | Temple => (1, 8),
        Ice => (1, 1),
        _ if context.above != 2 => (1, 6),
        _ => (1, 5),
    };
    room("drop", boundary_roll(rng, source, lo, hi))
}

fn side_room(
    rng: &mut Rng,
    context: &Context<'_>,
    features: &mut Features,
    script: Generator,
    source: bool,
) -> u32 {
    if script == Yeti {
        return boundary_roll(
            rng,
            source,
            1,
            if features.idol || context.row == 3 {
                2
            } else {
                1
            },
        );
    }
    if script == Temple && has(context.flags, "city_of_gold") {
        let n = rand(rng, 1, 14);
        return if n == 12 { 15 } else { n };
    }
    // GM8 consumes the altar roll even when an earlier room claimed it.
    let eligible = !features.altar && (script != Mines || context.level > 1);
    let altar = (source || eligible) && rng.chance(1, if script == Mines { 16 } else { 12 });
    if eligible && altar {
        features.altar = true;
        return match script {
            Mines => 11,
            Temple => 16,
            _ => 10,
        };
    }
    let idol = match script {
        Mines => 10,
        Temple => 12,
        _ => 9,
    };
    let exclude = features.idol || (script == Mines && context.row == 3);
    let n = rand(rng, 1, idol - u32::from(exclude));
    features.idol |= n == idol;
    n
}

fn yeti_main(rng: &mut Rng, context: &Context<'_>) -> u32 {
    if yeti_king_present(context.world) {
        return rand(rng, 1, 9);
    }
    let n = rand(rng, 1, 10);
    let y = 16 + context.row * 128;
    if y > 384 {
        return 10;
    }
    // Both depth guards in scrRoomGenYeti evaluate the random operand eagerly.
    let half = rand(rng, 1, 2);
    if y > 256 && half == 1 {
        return 10;
    }
    let third = rand(rng, 1, 3);
    if y > 128 && third == 1 { 10 } else { n }
}

fn shop(
    rng: &mut Rng,
    context: &Context<'_>,
    features: &mut Features,
    script: Generator,
    source: bool,
) -> Selection {
    let kind = if context.path == 4 {
        "shop_left"
    } else {
        "shop_right"
    };
    let (number, style) = if script == Market {
        let style = match (context.path, context.col) {
            (5, _) => "Craps",
            (4, 3) if source => "Ankh", // No roll and no shop claim in scrRoomGenMarket:113-117.
            _ => {
                let name = market_shop(rng, features, source);
                if context.col == 3 { "Ankh" } else { name }
            }
        };
        (0, style)
    } else {
        let n = rand(
            rng,
            1,
            if source && script == Temple && features.damsel {
                6
            } else {
                7
            },
        );
        features.damsel |= source && n == 7;
        (if n >= 6 { n } else { 0 }, shop_name(n))
    };
    Selection {
        kind: kind.into(),
        number,
        shop: style,
    }
}

fn market_shop(rng: &mut Rng, features: &mut Features, source: bool) -> &'static str {
    let first = rand(rng, 1, 5);
    let mut n = first;
    for attempt in 1..=5 {
        let selected = features.market_shops.insert(n);
        // The original checks wraparound after the flag write, even on success.
        if source && attempt == 5 {
            return "General";
        }
        if selected {
            return shop_name(n);
        }
        n = n % 5 + 1;
    }
    shop_name(first)
}

#[cfg(test)]
#[derive(Clone, Debug)]
pub(super) struct Trace {
    pub script_name: String,
    pub path: u8,
    pub above: u8,
    pub start: bool,
    pub end: bool,
    pub col: usize,
    pub row: usize,
    pub level: u32,
    pub flags: BTreeSet<String>,
    pub king_present: bool,
    pub features_before: Features,
    pub features_after: Features,
    pub rng_before: Rng,
    pub rng_after: Rng,
    pub selection: Selection,
}
#[cfg(test)]
std::thread_local! {
    static TRACE: std::cell::RefCell<Option<Vec<Trace>>> = const { std::cell::RefCell::new(None) };
}
#[cfg(test)]
pub(super) fn begin_trace() {
    TRACE.with(|t| *t.borrow_mut() = Some(Vec::new()));
}
#[cfg(test)]
pub(super) fn take_trace() -> Vec<Trace> {
    TRACE.with(|t| t.borrow_mut().take().unwrap_or_default())
}
#[cfg(test)]
fn trace_before(rng: &Rng, c: &Context<'_>, f: &Features) -> Option<Trace> {
    if c.revision != GenerationRevision::SourceClassicV2 {
        return None;
    }
    TRACE.with(|t| {
        t.borrow().as_ref().map(|_| Trace {
            script_name: c.script_name.into(),
            path: c.path,
            above: c.above,
            start: c.start,
            end: c.end,
            col: c.col,
            row: c.row,
            level: c.level,
            flags: c.flags.clone(),
            king_present: yeti_king_present(c.world),
            features_before: f.clone(),
            features_after: f.clone(),
            rng_before: rng.clone(),
            rng_after: rng.clone(),
            selection: room("", 0),
        })
    })
}
#[cfg(test)]
fn trace_after(rng: &Rng, before: Option<Trace>, selection: &Selection, f: &Features) {
    if let Some(mut trace) = before {
        trace.rng_after = rng.clone();
        trace.features_after = f.clone();
        trace.selection = selection.clone();
        TRACE.with(|t| {
            if let Some(rows) = t.borrow_mut().as_mut() {
                rows.push(trace);
            }
        });
    }
}

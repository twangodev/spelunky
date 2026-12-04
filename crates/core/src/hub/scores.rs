//! Record gates and the authored highscores room.

use crate::{
    CollisionPrecision, Game, Vec2, World,
    progression::{TunnelStage, reset_tunnel_balances},
};
use std::collections::BTreeSet;

struct TrophyGate {
    record: &'static str,
    unlock: &'static str,
    door: &'static str,
    door_position: Vec2,
}

const MONEY: TrophyGate = TrophyGate {
    record: "money",
    unlock: "unlock_sun",
    door: "oXSun",
    door_position: Vec2::new(32.0, 48.0),
};
const TIME: TrophyGate = TrophyGate {
    record: "time",
    unlock: "unlock_moon",
    door: "oXMoon",
    door_position: Vec2::new(64.0, 80.0),
};
const KILLS: TrophyGate = TrophyGate {
    record: "kills",
    unlock: "unlock_stars",
    door: "oXStars",
    door_position: Vec2::new(32.0, 112.0),
};
const SAVES: TrophyGate = TrophyGate {
    record: "saves",
    unlock: "unlock_damsel",
    door: "oXChange",
    door_position: Vec2::new(64.0, 144.0),
};

const TROPHY_GATES: [TrophyGate; 4] = [MONEY, TIME, KILLS, SAVES];
#[derive(Clone, Copy, PartialEq, Eq)]
enum Medal {
    Bronze,
    Silver,
    Gold,
}

impl Medal {
    fn source_rank(self) -> u8 {
        match self {
            Self::Bronze => 1,
            Self::Silver => 2,
            Self::Gold => 3,
        }
    }

    fn sprite(self) -> &'static str {
        match self {
            Self::Bronze => "sBronzeTrophy",
            Self::Silver => "sSilverTrophy",
            Self::Gold => "sGoldTrophy",
        }
    }
}

const NEW_RECORD_MARKERS: [(&str, &str, f64); 4] = [
    ("new_money", "newMoney", 48.0),
    ("new_kills", "newKills", 64.0),
    ("new_saves", "newSaves", 80.0),
    ("new_time", "newTime", 96.0),
];

impl TrophyGate {
    fn trophy_flag(&self, medal: Medal) -> String {
        format!("trophy_{}_{}", self.record, medal.source_rank())
    }

    fn displayed_medal(&self, flags: &BTreeSet<String>) -> Option<Medal> {
        if flags.contains(self.unlock) {
            return Some(Medal::Gold);
        }
        [Medal::Gold, Medal::Silver, Medal::Bronze]
            .into_iter()
            .find(|medal| flags.contains(&self.trophy_flag(*medal)))
    }
}

fn count_medal(count: u32, [bronze, silver, gold]: [u32; 3]) -> Option<Medal> {
    if count >= gold {
        Some(Medal::Gold)
    } else if count >= silver {
        Some(Medal::Silver)
    } else if count >= bronze {
        Some(Medal::Bronze)
    } else {
        None
    }
}

fn time_medal(seconds: Option<f64>) -> Option<Medal> {
    match seconds.filter(|time| time.is_finite() && *time > 0.0) {
        Some(time) if time <= 600.0 => Some(Medal::Gold),
        Some(time) if time <= 720.0 => Some(Medal::Silver),
        Some(time) if time < 960.0 => Some(Medal::Bronze),
        _ => None,
    }
}

/// Convert independent best run records to the source trophy and door gates.
/// `seconds` must come from a completed winning run; absent/zero is not a medal.
pub fn record_unlocks(
    money: u32,
    seconds: Option<f64>,
    kills: u32,
    saves: u32,
) -> BTreeSet<String> {
    let mut flags = BTreeSet::new();
    for (gate, medal) in [
        (MONEY, count_medal(money, [50000, 100000, 200000])),
        (TIME, time_medal(seconds)),
        (KILLS, count_medal(kills, [80, 100, 120])),
        (SAVES, count_medal(saves, [4, 6, 8])),
    ] {
        if let Some(medal) = medal {
            flags.insert(gate.trophy_flag(medal));
            if medal == Medal::Gold {
                flags.insert(gate.unlock.into());
            }
        }
    }
    unlock_tunnel_man_for_trophies(&mut flags);
    flags
}

/// Apply the character unlock to gold trophies earned across any number of runs.
pub fn unlock_tunnel_man_for_trophies(flags: &mut BTreeSet<String>) {
    if all_gold(flags) {
        flags.insert("unlock_tunnel_man".into());
    }
}

pub(super) fn all_gold(flags: &BTreeSet<String>) -> bool {
    TROPHY_GATES.iter().all(|gate| flags.contains(gate.unlock))
}

pub(super) fn clear_new_record_markers(flags: &mut BTreeSet<String>) {
    for (flag, source_flag, _) in NEW_RECORD_MARKERS {
        flags.remove(flag);
        flags.remove(source_flag);
    }
}

pub(super) fn add_record_displays(world: &mut World, flags: &BTreeSet<String>) {
    for (flag, source_flag, y) in NEW_RECORD_MARKERS {
        if flags.contains(flag) || flags.contains(source_flag) {
            let id = world.spawn("oNew", Vec2::new(272.0, y));
            world
                .entity_mut(id)
                .unwrap()
                .data
                .insert("visible".into(), 1.0);
        }
    }

    for gate in TROPHY_GATES {
        if let Some(medal) = gate.displayed_medal(flags) {
            let door = gate.door_position;
            let id = world.spawn("oTrophy", Vec2::new(door.x, door.y - 16.0));
            world.entity_mut(id).unwrap().set_sprite(medal.sprite());
        }
        if flags.contains(gate.unlock) {
            world.spawn(gate.door, gate.door_position);
        }
    }
}

pub(super) fn initialize(game: &mut Game, source_start: Option<u8>) {
    for flag in ["dark", "darkLevel", "snake_pit", "snakePit"] {
        game.flags.remove(flag);
    }
    // oHighscores Create resets these globals on every entry, including
    // a return from a challenge or a completed campaign. In particular,
    // stale campaign levels must not survive into a score-room session.
    game.data.insert("currLevel".into(), 1.0);
    game.data.insert("message_timer".into(), 0.0);
    // oHighscores owns this alternating phase as an instance variable;
    // keep it separate from oLevel's global shakeToggle.
    game.data.insert("scores_shake_toggle".into(), 0.0);
    game.data.insert("scores_yview".into(), 0.0);
    game.data.insert("xview".into(), 0.0);
    game.player.equipment.remove("Jordans");
    game.data.insert("arrows".into(), 0.0);
    for key in ["mini1", "mini2", "mini3"] {
        game.data.remove(key);
    }
    if let Some(pos) = match source_start {
        Some(1) => Some(Vec2::new(40.0, 56.0)),
        Some(2) => Some(Vec2::new(72.0, 88.0)),
        Some(3) => Some(Vec2::new(40.0, 120.0)),
        _ => None,
    } {
        game.player.pos = pos;
        game.player.previous_pos = pos;
    }
}

pub(super) fn step(game: &mut Game) {
    // Resource 548 (oHighscores) Steps before resource 641 (oButtonHighscore),
    // so the button's shake request reaches the camera on the following tick.
    scores_camera_step(game);
    scores_step(game);
}

/// oHighscores Step, including its instance-local alternating shake phase.
fn scores_camera_step(game: &mut Game) {
    let shake = game.data.get("shake").copied().unwrap_or(0.0);
    if shake > 0.0 {
        let toggle = game.data.get("scores_shake_toggle").copied().unwrap_or(0.0) != 0.0;
        let yview = if toggle {
            game.data.get("scores_yview").copied().unwrap_or(0.0) + 1.0 + game.rng.range(8) as f64
        } else {
            0.0
        };
        game.data.insert("scores_yview".into(), yview);
        game.data
            .insert("scores_shake_toggle".into(), if toggle { 0.0 } else { 1.0 });
        game.data.insert("shake".into(), shake - 1.0);
    } else {
        game.data.insert("xview".into(), 0.0);
        game.data.insert("scores_yview".into(), 0.0);
    }
}

fn clear_highscores(game: &mut Game) {
    game.flags.retain(|flag| {
        !flag.starts_with("trophy_")
            && !TROPHY_GATES.iter().any(|gate| flag == gate.unlock)
            && flag != "unlock_tunnel_man"
            && !TunnelStage::is_shortcut_flag(flag)
    });
    for key in [
        "best_money",
        "best_time",
        "best_kills",
        "best_saves",
        "best_mini1",
        "best_mini2",
        "best_mini3",
        "total_plays",
        "total_wins",
        "total_deaths",
    ] {
        game.data.insert(key.into(), 0.);
    }
    reset_tunnel_balances(game);
    game.flags.insert("highscores_clear_requested".into());
    game.data.insert("shake".into(), 60.);
}
pub(super) fn scores_step(game: &mut Game) {
    let ids: Vec<_> = game
        .world
        .entities
        .iter()
        .filter(|e| e.alive && e.object == "oButtonHighscore")
        .map(|e| e.id)
        .collect();
    for id in ids {
        let mut button = game.world.entity(id).unwrap().clone();
        // Source collision_rectangle(x+2,y+11,x+13,y+15,oSolid,0,0)
        // includes both endpoint pixels and queries active family members.
        let pressed = game.world.rectangle_family_except(
            Vec2::new(button.pos.x + 2.0, button.pos.y + 11.0),
            Vec2::new(button.pos.x + 13.0, button.pos.y + 15.0),
            "oSolid",
            None,
            CollisionPrecision::BoundingBox,
        );
        if pressed && button.value("pushed") == 0. {
            button.data.insert("counter".into(), 20.);
            game.sound("sndClick", button.pos);
        }
        button.data.insert("pushed".into(), f64::from(pressed));
        if pressed {
            let counter = button.value("counter");
            if counter > 0. {
                button.data.insert("counter".into(), counter - 1.);
            }
            if button.value("counter") == 1. {
                clear_highscores(game);
                game.sound("sndThump", button.pos);
            }
            for e in &mut game.world.entities {
                if e.object == "oTrophy" || TROPHY_GATES.iter().any(|gate| e.object == gate.door) {
                    e.alive = false;
                }
            }
            button.set_sprite("sButtonPushed");
            for key in [
                "hub_record_money",
                "hub_record_time",
                "hub_record_kills",
                "hub_record_saves",
            ] {
                game.data.insert(key.into(), 0.);
            }
            game.flags.insert("hub_records_erased".into());
        } else {
            button.set_sprite("sButton");
        }
        *game.world.entity_mut(id).unwrap() = button;
    }
    // Source Draw mutates this visibility latch only in these two branches.
    // Keeping it authoritative makes arbitrary presentation rates read-only.
    let visible = if game.player.pos.y >= 156. {
        Some(1.)
    } else if game.player.pos.y >= 128. {
        Some(0.)
    } else {
        None
    };
    if let Some(visible) = visible {
        for e in &mut game.world.entities {
            if e.object == "oNew" {
                e.data.insert("visible".into(), visible);
            }
        }
    }
}

//! Independent Player alarms for level announcements, movement sounds, and equipment.

use crate::model::{Game, GameEvent, SourceMessage, Vec2};

use super::{has, set, value};

#[derive(Clone, Copy)]
struct LevelFeature {
    room: &'static str,
    flags: &'static [&'static str],
}

impl LevelFeature {
    fn present(self, game: &Game) -> bool {
        (!game.flags.contains("custom_level") && game.world.name == self.room)
            || self.flags.iter().any(|flag| game.flags.contains(*flag))
    }
}

const BLACK_MARKET: LevelFeature = LevelFeature {
    room: "Black Market",
    flags: &["black_market", "blackMarket"],
};
const SNAKE_PIT: LevelFeature = LevelFeature {
    room: "Snake Pit",
    flags: &["snake_pit", "snakePit"],
};
const CEMETERY: LevelFeature = LevelFeature {
    room: "Cemetery",
    flags: &["cemetery", "cemetary"],
};
const LAKE: LevelFeature = LevelFeature {
    room: "Lake",
    flags: &["lake"],
};
const YETI_LAIR: LevelFeature = LevelFeature {
    room: "Yeti Lair",
    flags: &["yeti_lair", "yetiLair"],
};
const ALIEN_SHIP: LevelFeature = LevelFeature {
    room: "Alien Ship",
    flags: &["alien_ship", "alienCraft"],
};
const SACRIFICE_PIT: LevelFeature = LevelFeature {
    room: "Sacrifice Pit",
    flags: &["sacrifice_pit", "sacrificePit"],
};
const CITY_OF_GOLD: LevelFeature = LevelFeature {
    room: "City of Gold",
    flags: &["city_of_gold", "cityOfGold"],
};

/// scrInitLevel schedules the feature announcement after ten source ticks.
/// Imported editor rooms are rLoadLevel and omit this announcement alarm.
pub(crate) fn initialize_level_alarms(game: &mut Game) {
    if game.flags.contains("custom_level") {
        return;
    }
    let announced_features = [
        BLACK_MARKET,
        SNAKE_PIT,
        CEMETERY,
        LAKE,
        YETI_LAIR,
        ALIEN_SHIP,
        SACRIFICE_PIT,
        CITY_OF_GOLD,
    ];
    if game.world.dark
        || announced_features
            .into_iter()
            .any(|feature| feature.present(game))
    {
        game.player.alarms[0] = 10;
    }
}

fn level_message(game: &mut Game, first: &str, second: &str) {
    game.data.insert("message_timer".into(), 200.0);
    game.events.push(GameEvent::Dialogue(SourceMessage {
        first: first.into(),
        second: second.into(),
        ticks: 200,
    }));
}

/// The player's source Alarm events are dispatched independently of its active
/// controller flag, through the engine's indexed Alarm phase.
pub fn alarm(game: &mut Game, number: u8) {
    if matches!(number, 0 | 1 | 4) {
        if number != 4 && game.flags.contains("tutorial") {
            return;
        }
        let dark = game.world.dark;
        let cemetery = CEMETERY.present(game);
        let lake = LAKE.present(game);
        let sacrifice = SACRIFICE_PIT.present(game);
        let next_announcement = if number == 0 { 1 } else { 4 };
        let message = if number == 0 && dark {
            game.player.alarms[1] = 210;
            if has(&game.player, &["Crown", "crown", "Hedjet"]) {
                Some(("THE HEDJET SHINES BRIGHTLY.", ""))
            } else {
                Some(("I CAN'T SEE A THING!", "I'D BETTER USE THESE FLARES!"))
            }
        } else if number == 0 && BLACK_MARKET.present(game) {
            game.player.alarms[1] = 210;
            Some(("WELCOME TO THE BLACK MARKET!", ""))
        } else if number != 4 && SNAKE_PIT.present(game) {
            Some(("I HEAR SNAKES... I HATE SNAKES!", ""))
        } else if cemetery && (number == 0 || (number == 1 && dark)) {
            if lake {
                game.player.alarms[next_announcement] = 210;
            }
            Some(("THE DEAD ARE RESTLESS!", ""))
        } else if lake {
            Some((
                if number == 4 {
                    "YOU HEAR RUSHING WATER..."
                } else {
                    "I CAN HEAR RUSHING WATER..."
                },
                "",
            ))
        } else if number != 4 && YETI_LAIR.present(game) {
            Some(("IT SMELLS LIKE WET FUR IN HERE!", ""))
        } else if number != 4 && ALIEN_SHIP.present(game) {
            Some(("THERE'S A PSYCHIC PRESENCE HERE!", ""))
        } else if number != 4 && CITY_OF_GOLD.present(game) {
            if sacrifice {
                game.player.alarms[next_announcement] = 210;
            }
            Some(("IT'S THE LEGENDARY CITY OF GOLD!", ""))
        } else if sacrifice {
            Some(("I CAN HEAR PRAYERS TO KALI!", ""))
        } else {
            None
        };
        if let Some((first, second)) = message {
            level_message(game, first, second);
        }
        return;
    }
    match number {
        2 | 3 => {
            let key = if number == 2 {
                "climb_sound_toggle"
            } else {
                "walk_sound_toggle"
            };
            let toggle = value(&game.player, key, 0.0) != 0.0;
            let sound = match (number, toggle) {
                (2, true) => "sndClimb1",
                (2, false) => "sndClimb2",
                (_, true) => "sndStep1",
                (_, false) => "sndStep2",
            };
            game.sound(sound, game.player.pos);
            set(&mut game.player, key, f64::from(!toggle));
        }
        10 => {
            let x = game.player.pos.x + f64::from(game.rng.range(4)) - f64::from(game.rng.range(4));
            let y = game.player.pos.y + f64::from(game.rng.range(4)) - f64::from(game.rng.range(4));
            let id = crate::world_events::spawn_effect(game, "oFlareSpark", Vec2::new(x, y));
            let vy = f64::from(1 + game.rng.range(3));
            let vx = f64::from(game.rng.range(4)) - f64::from(game.rng.range(4));
            if let Some(spark) = game.world.entity_mut(id) {
                spark.vel = Vec2::new(vx, vy);
            }
            game.sound("sndJetpack", game.player.pos);
        }
        11 => {
            // Classic Alarm 11 is keyed to `holdArrow`, not `bowArmed`: a
            // bomb-arrow fuse can clear the held visual while a fully charged
            // bow remains armed.
            if value(&game.player, "hold_arrow", 0.0) > 0.0 {
                let toggle = value(&game.player, "bow_arrow_toggle", 0.0) == 0.0;
                set(&mut game.player, "bow_arrow_toggle", f64::from(toggle));
                game.player.alarms[11] = 1;
            }
        }
        _ => {}
    }
}

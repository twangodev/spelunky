//! Independent Player alarms for level announcements, movement sounds, and equipment.

use crate::model::{Game, GameEvent, SourceMessage, Vec2};

use super::{has, set, value};

struct Announcement {
    first: &'static str,
    second: &'static str,
    follow_up: Option<usize>,
}

impl Announcement {
    fn pending(game: &Game, alarm: u8) -> Option<Self> {
        let feature = |room: &str, flags: &[&str]| {
            (!game.flags.contains("custom_level") && game.world.name == room)
                || flags.iter().any(|flag| game.flags.contains(*flag))
        };
        let dark = game.world.dark;
        let lake = feature("Lake", &["lake"]);
        let sacrifice = feature("Sacrifice Pit", &["sacrifice_pit", "sacrificePit"]);
        let next = if alarm == 0 { 1 } else { 4 };
        let mut follow_up = None;
        let mut second = "";
        let first = if alarm == 0 && dark {
            follow_up = Some(1);
            if has(&game.player, &["Crown", "crown", "Hedjet"]) {
                "THE HEDJET SHINES BRIGHTLY."
            } else {
                second = "I'D BETTER USE THESE FLARES!";
                "I CAN'T SEE A THING!"
            }
        } else if alarm == 0 && feature("Black Market", &["black_market", "blackMarket"]) {
            follow_up = Some(1);
            "WELCOME TO THE BLACK MARKET!"
        } else if alarm != 4 && feature("Snake Pit", &["snake_pit", "snakePit"]) {
            "I HEAR SNAKES... I HATE SNAKES!"
        } else if (alarm == 0 || (alarm == 1 && dark))
            && feature("Cemetery", &["cemetery", "cemetary"])
        {
            follow_up = lake.then_some(next);
            "THE DEAD ARE RESTLESS!"
        } else if lake {
            if alarm == 4 {
                "YOU HEAR RUSHING WATER..."
            } else {
                "I CAN HEAR RUSHING WATER..."
            }
        } else if alarm != 4 && feature("Yeti Lair", &["yeti_lair", "yetiLair"]) {
            "IT SMELLS LIKE WET FUR IN HERE!"
        } else if alarm != 4 && feature("Alien Ship", &["alien_ship", "alienCraft"]) {
            "THERE'S A PSYCHIC PRESENCE HERE!"
        } else if alarm != 4 && feature("City of Gold", &["city_of_gold", "cityOfGold"]) {
            follow_up = sacrifice.then_some(next);
            "IT'S THE LEGENDARY CITY OF GOLD!"
        } else if sacrifice {
            "I CAN HEAR PRAYERS TO KALI!"
        } else {
            return None;
        };
        Some(Self {
            first,
            second,
            follow_up,
        })
    }

    fn show(self, game: &mut Game) {
        if let Some(next) = self.follow_up {
            game.player.alarms[next] = 210;
        }
        game.data.insert("message_timer".into(), 200.0);
        game.events.push(GameEvent::Dialogue(SourceMessage {
            first: self.first.into(),
            second: self.second.into(),
            ticks: 200,
        }));
    }
}

/// The source checks for a feature at room creation and chooses the message
/// again ten ticks later. Imported editor rooms skip the initial alarm.
pub(crate) fn initialize_level_alarms(game: &mut Game) {
    if !game.flags.contains("custom_level") && Announcement::pending(game, 0).is_some() {
        game.player.alarms[0] = 10;
    }
}

/// Player alarms run independently of the active controller flag.
pub fn alarm(game: &mut Game, number: u8) {
    match number {
        0 | 1 | 4 => {
            if (number == 4 || !game.flags.contains("tutorial"))
                && let Some(message) = Announcement::pending(game, number)
            {
                message.show(game);
            }
        }
        2 | 3 => {
            let (key, first, second) = if number == 2 {
                ("climb_sound_toggle", "sndClimb1", "sndClimb2")
            } else {
                ("walk_sound_toggle", "sndStep1", "sndStep2")
            };
            let toggle = value(&game.player, key, 0.0) != 0.0;
            game.sound(if toggle { first } else { second }, game.player.pos);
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

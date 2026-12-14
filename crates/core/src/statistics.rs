//! Original extended statistics. Eligibility and timing remain at source producers.
use crate::Game;
use serde::{Deserialize, Serialize};
use std::fmt::Write as _;
use strum::VariantNames;

const REPORT_TITLE: &str = "|  SPELUNKY EXTENDED STATS  |";
const REPORT_BORDER: &str = "+---------------------------+";
const LEVEL_DEATHS_HEADING: &str = "LEVEL        DEATHS";
const ENEMY_DEATHS_HEADING: &str = "ENEMY        DEATHS";
const MISC_DEATHS_HEADING: &str = "MISC         DEATHS";
const ENEMY_KILLS_HEADING: &str = "ENEMY        KILLS";
const TABLE_DIVIDER: &str = "------------+------------";
const MONKEY_KILL_ROW: usize = EnemyKill::FireFrog as usize;

macro_rules! lifetime_counters {
    ($( [$( $counter:ident => $field:ident = $label:literal, )+] )+) => {
        #[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
        #[serde(default)]
        pub struct LifetimeStats {
            pub enemy_kills: [u64; 22],
            pub enemy_deaths: [u64; 24],
            pub level_deaths: [u64; 16],
            pub misc_deaths: [u64; 12],
            $( $(pub $field: u64,)+ )+
            pub total_monkey_kills: u64,
        }

        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        pub enum LifetimeCounter {
            $( $($counter,)+ )+
            TotalMonkeyKills,
        }

        impl LifetimeStats {
            pub fn increment(&mut self, counter: LifetimeCounter) {
                let value = match counter {
                    $( $(LifetimeCounter::$counter => &mut self.$field,)+ )+
                    LifetimeCounter::TotalMonkeyKills => &mut self.total_monkey_kills,
                };
                *value = value.saturating_add(1);
            }

            fn read_counters(lines: &[&str]) -> Result<Self, String> {
                Ok(Self {
                    $( $($field: parse_source_scalar(lines, $label)?,)+ )+
                    ..Self::default()
                })
            }

            fn write_counters(&self, report: &mut String) {
                $(
                    $( let _ = writeln!(report, "{:<20}{}", $label, self.$field); )+
                    report.push('\n');
                )+
            }
        }
    };
}

lifetime_counters! {
    [
        TotalCrates => total_crates = "CRATES OPENED:",
        TotalChests => total_chests = "CHESTS OPENED:",
    ]
    [
        IdolsGrabbed => idols_grabbed = "IDOLS GRABBED:",
        IdolsConverted => idols_converted = "IDOLS CONVERTED:",
    ]
    [
        DamselsGrabbed => damsels_grabbed = "DAMSELS GRABBED:",
        KissesBought => kisses_bought = "KISSES BOUGHT:",
        DamselsBought => damsels_bought = "DAMSELS BOUGHT:",
        DamselsSavedTotal => damsels_saved_total = "DAMSELS SAVED:",
        DamselsKilledTotal => damsels_killed_total = "DAMSELS KILLED:",
    ]
    [
        ItemsBought => items_bought = "ITEMS BOUGHT:",
        ItemsStolen => items_stolen = "ITEMS STOLEN:",
    ]
    [
        DiceGamesPlayed => dice_games_played = "DICE GAMES PLAYED:",
        DiceGamesWon => dice_games_won = "DICE GAMES WON:",
        DiceGamesLost => dice_games_lost = "DICE GAMES LOST:",
    ]
}

macro_rules! enemy_stat_table {
    ($(
        $(#[$label:meta])?
        $enemy:ident = $row:literal, contact $kind:literal, $objects:pat => $counter:literal;
    )+) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq, VariantNames)]
        #[strum(serialize_all = "UPPERCASE")]
        #[repr(usize)]
        pub enum EnemyKill {
            $( $(#[$label])? $enemy = $row, )+
            Olmec = 21,
        }

        #[derive(Debug, Clone, Copy, PartialEq, Eq, VariantNames)]
        #[strum(serialize_all = "UPPERCASE")]
        #[repr(usize)]
        pub enum EnemyDeath {
            $( $(#[$label])? $enemy = $row, )+
            #[strum(serialize = "MAGMA MAN")]
            MagmaMan = 21,
            Olmec = 22,
            Ghost = 23,
        }

        impl EnemyDeath {
            pub(crate) fn from_contact_type(kind: &str) -> Option<Self> {
                match kind {
                    $( $kind => Some(Self::$enemy), )+
                    "Magma Man" => Some(Self::MagmaMan),
                    "Olmec" => Some(Self::Olmec),
                    _ => None,
                }
            }
        }

        impl EnemyKill {
            pub(crate) fn counters(object: &str) -> (Option<&'static str>, Option<Self>) {
                match object {
                    $( $objects => (Some($counter), Some(Self::$enemy)), )+
                    "oDeadFish" => (Some("deadfish"), Some(Self::Piranha)),
                    "oMonkey" => (Some("monkeys"), None),
                    "oDamsel" => (Some("damselsKilled"), None),
                    "oOlmec" => (None, Some(Self::Olmec)),
                    _ => (None, None),
                }
            }
        }
    };
}

enemy_stat_table! {
    Bat = 0, contact "Bat", "oBat" => "bats";
    Snake = 1, contact "Snake", "oSnake" => "snakes";
    Spider = 2, contact "Spider", "oSpider" | "oSpiderHang" => "spiders";
    #[strum(serialize = "G. SPIDER")]
    GiantSpider = 3, contact "Giant Spider", "oGiantSpider" | "oGiantSpiderHang" => "giantspiders";
    Caveman = 4, contact "Caveman", "oCaveman" => "cavemen";
    Skeleton = 5, contact "Skeleton", "oSkeleton" => "skeletons";
    Zombie = 6, contact "Zombie", "oZombie" => "zombies";
    Vampire = 7, contact "Vampire", "oVampire" => "vampires";
    Frog = 8, contact "Frog", "oFrog" => "frogs";
    #[strum(serialize = "FIRE FROG")]
    FireFrog = 9, contact "Fire Frog", "oFireFrog" => "firefrogs";
    ManTrap = 10, contact "Mantrap", "oManTrap" => "mantraps";
    Piranha = 11, contact "Piranha", "oPiranha" => "piranhas";
    // Jaws Create assigns "Mega Mouth", which misses the original contact check.
    #[strum(serialize = "MEGAMOUTH")]
    Jaws = 12, contact "Megamouth", "oJaws" => "megamouths";
    Yeti = 13, contact "Yeti", "oYeti" => "yetis";
    #[strum(serialize = "YETI KING")]
    YetiKing = 14, contact "Yeti King", "oYetiKing" => "yetikings";
    Alien = 15, contact "Alien", "oAlien" | "oAlienEject" => "aliens";
    Ufo = 16, contact "UFO", "oUFO" => "ufos";
    #[strum(serialize = "ALIEN BOSS")]
    AlienBoss = 17, contact "Alien Boss", "oAlienBoss" => "alienbosses";
    Hawkman = 18, contact "Hawkman", "oHawkman" => "hawkmen";
    Shopkeeper = 19, contact "Shopkeeper", "oShopkeeper" | "oShopkeeper2" => "shopkeepers";
    #[strum(serialize = "TOMB LORD")]
    TombLord = 20, contact "Tomb Lord", "oTombLord" => "tomblords";
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, VariantNames)]
#[strum(serialize_all = "UPPERCASE")]
#[repr(usize)]
pub enum MiscDeath {
    Rock = 0,
    Explosion = 1,
    Crushed = 2,
    #[strum(serialize = "LONG FALL")]
    LongFall = 3,
    Spikes = 4,
    Boulder = 5,
    #[strum(serialize = "ARROW TRAP")]
    ArrowTrap = 6,
    #[strum(serialize = "SPEAR TRAP")]
    SpearTrap = 7,
    #[strum(serialize = "SMASH TRAP")]
    SmashTrap = 8,
    #[strum(serialize = "CEILING T.")]
    CeilingTrap = 9,
    Pit = 10,
    Lava = 11,
}

impl LifetimeStats {
    pub fn enemy_kill(&mut self, kind: EnemyKill) {
        let value = &mut self.enemy_kills[kind as usize];
        *value = value.saturating_add(1);
    }
    pub fn enemy_death(&mut self, kind: EnemyDeath) {
        let value = &mut self.enemy_deaths[kind as usize];
        *value = value.saturating_add(1);
    }
    pub fn misc_death(&mut self, kind: MiscDeath) {
        let value = &mut self.misc_deaths[kind as usize];
        *value = value.saturating_add(1);
    }
    pub fn level_death(&mut self, index: usize) {
        if let Some(value) = self.level_deaths.get_mut(index) {
            *value = value.saturating_add(1);
        }
    }
    /// Source stats.txt total excludes Damsels and includes its separate Monkey row.
    pub fn total_enemy_kills(&self) -> u64 {
        self.enemy_kills
            .iter()
            .fold(self.total_monkey_kills, |sum, n| sum.saturating_add(*n))
    }

    /// Parse Classic's fixed-order report. Row position identifies the counter
    /// because Classic prints `???` as the label when a count is zero.
    pub fn from_classic_report(report: &str) -> Result<Self, String> {
        let lines: Vec<_> = report.lines().collect();
        if lines.get(1).map(|line| line.trim()) != Some(REPORT_TITLE) {
            return Err("Not a Classic extended stats report".into());
        }

        let mut stats = Self::read_counters(&lines)?;
        stats.level_deaths = parse_source_table(&lines, LEVEL_DEATHS_HEADING)?;
        stats.enemy_deaths = parse_source_table(&lines, ENEMY_DEATHS_HEADING)?;
        stats.misc_deaths = parse_source_table(&lines, MISC_DEATHS_HEADING)?;
        let kills: [u64; 23] = parse_source_table(&lines, ENEMY_KILLS_HEADING)?;
        stats.enemy_kills[..MONKEY_KILL_ROW].copy_from_slice(&kills[..MONKEY_KILL_ROW]);
        stats.total_monkey_kills = kills[MONKEY_KILL_ROW];
        stats.enemy_kills[MONKEY_KILL_ROW..].copy_from_slice(&kills[MONKEY_KILL_ROW + 1..]);
        Ok(stats)
    }

    /// Recreate the readable `stats.txt` report produced by scrWriteStats.
    pub fn to_classic_report(&self) -> String {
        let mut report = String::new();
        let _ = writeln!(report, "{REPORT_BORDER}\n{REPORT_TITLE}\n{REPORT_BORDER}\n");
        self.write_counters(&mut report);

        let _ = writeln!(report, "{LEVEL_DEATHS_HEADING}\n{TABLE_DIVIDER}");
        for (index, value) in self.level_deaths.iter().enumerate() {
            let _ = writeln!(report, " {:<11}| {value}", index + 1);
        }
        let level_deaths = self
            .level_deaths
            .iter()
            .fold(0_u64, |sum, n| sum.saturating_add(*n));
        let _ = writeln!(report, "{TABLE_DIVIDER}\n TOTAL      | {level_deaths}\n");

        write_classic_table::<EnemyDeath, _>(&mut report, ENEMY_DEATHS_HEADING, &self.enemy_deaths);
        write_classic_table::<MiscDeath, _>(&mut report, MISC_DEATHS_HEADING, &self.misc_deaths);

        let _ = writeln!(report, "{ENEMY_KILLS_HEADING}\n{TABLE_DIVIDER}");
        let kills = EnemyKill::VARIANTS.iter().zip(&self.enemy_kills);
        for (index, (&label, &value)) in kills.enumerate() {
            if index == MONKEY_KILL_ROW {
                write_classic_count(&mut report, "MONKEY", self.total_monkey_kills);
            }
            write_classic_count(&mut report, label, value);
        }
        let total_kills = self.total_enemy_kills();
        let _ = writeln!(report, "{TABLE_DIVIDER}\n TOTAL      | {total_kills}");
        report
    }
}

fn parse_source_scalar(lines: &[&str], label: &str) -> Result<u64, String> {
    let line = lines
        .iter()
        .find(|line| line.starts_with(label))
        .ok_or_else(|| format!("Classic stats report is missing {label}"))?;
    parse_source_count(line[label.len()..].trim(), label)
}

fn parse_source_table<const N: usize>(lines: &[&str], heading: &str) -> Result<[u64; N], String> {
    let heading_index = lines
        .iter()
        .position(|line| *line == heading)
        .ok_or_else(|| format!("Classic stats report is missing {heading} table"))?;
    if lines.get(heading_index + 1) != Some(&TABLE_DIVIDER) {
        return Err(format!("Classic {heading} table has an invalid divider"));
    }
    let rows = &lines[heading_index + 2..];
    let mut counts = [0; N];
    for (index, count) in counts.iter_mut().enumerate() {
        let line = rows
            .get(index)
            .ok_or_else(|| format!("Classic {heading} table is truncated"))?;
        let (_, value) = line
            .split_once('|')
            .ok_or_else(|| format!("Classic {heading} row {} is invalid", index + 1))?;
        *count = parse_source_count(value.trim(), heading)?;
    }
    Ok(counts)
}

fn parse_source_count(value: &str, label: &str) -> Result<u64, String> {
    value
        .parse::<u64>()
        .map_err(|_| format!("Classic stats value for {label} is not an unsigned integer"))
}

fn write_classic_table<T: VariantNames, const N: usize>(
    report: &mut String,
    heading: &str,
    counts: &[u64; N],
) {
    const { assert!(T::VARIANTS.len() == N) };
    let _ = writeln!(report, "{heading}\n{TABLE_DIVIDER}");
    for (&label, &value) in T::VARIANTS.iter().zip(counts) {
        write_classic_count(report, label, value);
    }
    report.push('\n');
}

fn write_classic_count(report: &mut String, label: &str, value: u64) {
    let label = if value == 0 { "???" } else { label };
    let _ = writeln!(report, " {label:<11}| {value}");
}

/// Source isRealLevel is a room-resource check. World.name is user-facing in
/// this port, so use logical contexts, preserving source IDs in imported fixtures.
pub fn is_real_level(game: &Game) -> bool {
    game.is_real_level()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::RulesPreset;

    #[test]
    fn inherited_contact_uses_the_literal_type_name() {
        let contact = EnemyDeath::from_contact_type;
        assert_eq!(contact("Megamouth"), Some(EnemyDeath::Jaws));
        assert_eq!(contact("Mantrap"), Some(EnemyDeath::ManTrap));
        assert_eq!(contact("UFO"), Some(EnemyDeath::Ufo));
        for name in [
            "Mega Mouth",
            "MEGAMOUTH",
            "oJaws",
            "ManTrap",
            "Ghost",
            "None",
        ] {
            assert_eq!(contact(name), None, "{name}");
        }
    }

    #[test]
    fn kill_counters_keep_aliases_and_separate_run_from_lifetime_credit() {
        let counters = EnemyKill::counters;
        assert_eq!(counters("oSpiderHang"), counters("oSpider"));
        assert_eq!(counters("oGiantSpiderHang"), counters("oGiantSpider"));
        assert_eq!(counters("oAlienEject"), counters("oAlien"));
        assert_eq!(counters("oShopkeeper2"), counters("oShopkeeper"));
        assert_eq!(
            counters("oDeadFish"),
            (Some("deadfish"), Some(EnemyKill::Piranha))
        );
        assert_eq!(counters("oMonkey"), (Some("monkeys"), None));
        assert_eq!(counters("oDamsel"), (Some("damselsKilled"), None));
        assert_eq!(counters("oOlmec"), (None, Some(EnemyKill::Olmec)));
        assert_eq!(counters("oGhost"), (None, None));
    }

    #[test]
    fn source_index_layout_keeps_monkey_and_magma_distinctions() {
        let mut stats = LifetimeStats::default();
        stats.enemy_kill(EnemyKill::Olmec);
        stats.enemy_death(EnemyDeath::MagmaMan);
        stats.enemy_death(EnemyDeath::Olmec);
        stats.enemy_death(EnemyDeath::Ghost);
        stats.increment(LifetimeCounter::TotalMonkeyKills);
        stats.increment(LifetimeCounter::DamselsKilledTotal);
        assert_eq!(stats.enemy_kills[21], 1);
        assert_eq!(&stats.enemy_deaths[21..], &[1, 1, 1]);
        assert_eq!(stats.total_enemy_kills(), 2);
    }
    #[test]
    fn missing_and_partial_statistics_default_without_losing_known_fields() {
        let empty: LifetimeStats = serde_json::from_str("{}").unwrap();
        assert_eq!(empty, LifetimeStats::default());
        let partial: LifetimeStats = serde_json::from_str(r#"{"damsels_saved_total":9}"#).unwrap();
        assert_eq!(partial.damsels_saved_total, 9);
        assert_eq!(partial.enemy_kills, [0; 22]);
        assert_eq!(
            serde_json::from_str::<LifetimeStats>(&serde_json::to_string(&partial).unwrap())
                .unwrap(),
            partial
        );
    }

    fn source_report_fixture() -> String {
        let mut report = String::from(
            "+---------------------------+\n\
             |  SPELUNKY EXTENDED STATS  |\n\
             +---------------------------+\n\n\
             CRATES OPENED:      7\n\
             CHESTS OPENED:      8\n\
             \n\
             IDOLS GRABBED:      9\n\
             IDOLS CONVERTED:    10\n\
             \n\
             DAMSELS GRABBED:    11\n\
             KISSES BOUGHT:      12\n\
             DAMSELS BOUGHT:     13\n\
             DAMSELS SAVED:      14\n\
             DAMSELS KILLED:     15\n\
             \n\
             ITEMS BOUGHT:       16\n\
             ITEMS STOLEN:       17\n\
             \n\
             DICE GAMES PLAYED:  18\n\
             DICE GAMES WON:     19\n\
             DICE GAMES LOST:    20\n\
             \n\
             LEVEL        DEATHS\n\
             ------------+------------\n",
        );
        for index in 0..16 {
            let _ = writeln!(report, " {:<11}| {}", index + 1, u64::from(index == 0));
        }
        report.push_str("------------+------------\n TOTAL      | 1\n\nENEMY        DEATHS\n------------+------------\n");
        for index in 0..24 {
            let value = u64::from(index == 23);
            let label = if value == 0 {
                " ???        | "
            } else {
                " GHOST      | "
            };
            let _ = writeln!(report, "{label}{value}");
        }
        report.push_str("\nMISC         DEATHS\n------------+------------\n");
        for index in 0..12 {
            let value = u64::from(index == 11);
            let label = if value == 0 {
                " ???        | "
            } else {
                " LAVA       | "
            };
            let _ = writeln!(report, "{label}{value}");
        }
        report.push_str("\nENEMY        KILLS\n------------+------------\n");
        for index in 0..22 {
            let value = u64::from(index == 21);
            let label = if value == 0 {
                " ???        | "
            } else {
                " OLMEC      | "
            };
            let _ = writeln!(report, "{label}{value}");
            if index == 8 {
                report.push_str(" MONKEY     | 2\n");
            }
        }
        report.push_str("------------+------------\n TOTAL      | 3\n");
        report
    }

    #[test]
    fn imports_actual_classic_report_order_including_zero_rows_and_monkey_row() {
        let stats = LifetimeStats::from_classic_report(&source_report_fixture()).unwrap();

        assert_eq!(stats.total_crates, 7);
        assert_eq!(stats.dice_games_lost, 20);
        assert_eq!(stats.level_deaths[0], 1);
        assert_eq!(stats.enemy_deaths[23], 1);
        assert_eq!(stats.misc_deaths[11], 1);
        assert_eq!(stats.enemy_kills[8], 0);
        assert_eq!(stats.total_monkey_kills, 2);
        assert_eq!(stats.enemy_kills[21], 1);
        assert_eq!(stats.total_enemy_kills(), 3);
    }

    #[test]
    fn classic_report_formatter_matches_source_layout_and_round_trips() {
        let mut expected = LifetimeStats {
            total_crates: 7,
            total_chests: 8,
            idols_grabbed: 9,
            idols_converted: 10,
            damsels_grabbed: 11,
            kisses_bought: 12,
            damsels_bought: 13,
            damsels_saved_total: 14,
            damsels_killed_total: 15,
            items_bought: 16,
            items_stolen: 17,
            dice_games_played: 18,
            dice_games_won: 19,
            dice_games_lost: 20,
            ..LifetimeStats::default()
        };
        expected.level_deaths[0] = 1;
        expected.enemy_deaths[23] = 1;
        expected.misc_deaths[11] = 1;
        expected.total_monkey_kills = 2;
        expected.enemy_kills[21] = 1;

        let report = expected.to_classic_report();
        assert!(report.starts_with(
            "+---------------------------+\n|  SPELUNKY EXTENDED STATS  |\n+---------------------------+\n\n"
        ));
        assert!(report.contains("CRATES OPENED:      7\nCHESTS OPENED:      8\n\n"));
        assert!(report.contains(" 1          | 1\n"));
        assert!(report.contains(" ???        | 0\n"));
        assert!(report.contains(" MONKEY     | 2\n"));
        assert!(report.ends_with("------------+------------\n TOTAL      | 3\n"));
        let scalar_order = [
            "CRATES OPENED:",
            "CHESTS OPENED:",
            "IDOLS GRABBED:",
            "IDOLS CONVERTED:",
            "DAMSELS GRABBED:",
            "KISSES BOUGHT:",
            "DAMSELS BOUGHT:",
            "DAMSELS SAVED:",
            "DAMSELS KILLED:",
            "ITEMS BOUGHT:",
            "ITEMS STOLEN:",
            "DICE GAMES PLAYED:",
            "DICE GAMES WON:",
            "DICE GAMES LOST:",
        ];
        let lines: Vec<_> = report.lines().collect();
        let scalar_positions: Vec<_> = scalar_order
            .iter()
            .map(|label| {
                lines
                    .iter()
                    .position(|line| line.starts_with(label))
                    .expect("source scalar label is written")
            })
            .collect();
        assert!(scalar_positions.windows(2).all(|pair| pair[0] < pair[1]));
        let table_order = [
            "LEVEL        DEATHS",
            "ENEMY        DEATHS",
            "MISC         DEATHS",
            "ENEMY        KILLS",
        ];
        let table_positions: Vec<_> = table_order
            .iter()
            .map(|heading| {
                lines
                    .iter()
                    .position(|line| line == heading)
                    .expect("source table heading is written")
            })
            .collect();
        assert!(table_positions.windows(2).all(|pair| pair[0] < pair[1]));
        assert_eq!(
            LifetimeStats::from_classic_report(&report).unwrap(),
            expected
        );
    }

    #[test]
    fn classic_report_round_trips_every_source_counter_and_table_row() {
        let mut stats = LifetimeStats {
            total_crates: 1_001,
            total_chests: 1_002,
            idols_grabbed: 1_003,
            idols_converted: 1_004,
            damsels_grabbed: 1_005,
            kisses_bought: 1_006,
            damsels_bought: 1_007,
            damsels_saved_total: 1_008,
            damsels_killed_total: 1_009,
            items_bought: 1_010,
            items_stolen: 1_011,
            dice_games_played: 1_012,
            dice_games_won: 1_013,
            dice_games_lost: 1_014,
            total_monkey_kills: 1_015,
            ..LifetimeStats::default()
        };
        for (index, value) in stats.level_deaths.iter_mut().enumerate() {
            *value = 2_000 + index as u64;
        }
        for (index, value) in stats.enemy_deaths.iter_mut().enumerate() {
            *value = 3_000 + index as u64;
        }
        for (index, value) in stats.misc_deaths.iter_mut().enumerate() {
            *value = 4_000 + index as u64;
        }
        for (index, value) in stats.enemy_kills.iter_mut().enumerate() {
            *value = 5_000 + index as u64;
        }

        let report = stats.to_classic_report();

        assert_eq!(LifetimeStats::from_classic_report(&report).unwrap(), stats);
    }

    #[test]
    fn classic_stats_parser_rejects_invalid_and_truncated_reports() {
        assert!(LifetimeStats::from_classic_report("not a stats file").is_err());
        let report = source_report_fixture();
        let truncated = report.lines().take(35).collect::<Vec<_>>().join("\n");
        assert!(LifetimeStats::from_classic_report(&truncated).is_err());
        let invalid = report.replacen("CRATES OPENED:      7", "CRATES OPENED:      -7", 1);
        assert!(LifetimeStats::from_classic_report(&invalid).is_err());
    }
    #[test]
    fn real_room_eligibility_excludes_noncampaign_contexts() {
        let mut game = Game::shell(1, RulesPreset::Classic);
        assert!(is_real_level(&game));
        for flag in ["custom_level", "tutorial", "hub", "hub_stars"] {
            game.flags.insert(flag.into());
            assert!(!is_real_level(&game), "{flag}");
            game.flags.remove(flag);
        }
        for name in ["rLevel", "rLevel2", "rLevel3", "rOlmec"] {
            game.world.name = name.into();
            assert!(is_real_level(&game));
        }
        for name in ["rTutorial", "rLoadLevel", "rTitle", "rTransition1", "rEnd"] {
            game.world.name = name.into();
            assert!(!is_real_level(&game));
        }
    }
}

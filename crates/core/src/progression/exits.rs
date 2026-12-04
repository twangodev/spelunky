//! Player exit selection, carried-item settlement, and room transitions.

use super::acknowledge_game_over;
use crate::model::{Area, Game, GameEvent, InputFrame, RunState, Vec2};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum ExitAction {
    LeaveRoom,
    TouchDeposit,
}

/// Player Step775–984: portal actions and Game Over precede its hurt block.
pub(crate) fn player_actions(game: &mut Game, input: &InputFrame) {
    if game.state == RunState::Dead {
        acknowledge_game_over(game, input);
        return;
    }
    // Classic checks oXStart/oExit before the later `dead or stunned or not
    // active` gate. In particular, an inactive Olmec-intro Player still
    // evaluates a grounded Up press against an overlapping oXEnd.
    if game.state != RunState::Playing || !game.is_level() {
        return;
    }
    let source_up = game
        .player
        .data
        .get("source_k_up")
        .is_some_and(|value| *value >= 0.5);
    if !source_up
        || !crate::player::source_platform_grounded(game)
        || game.player.is_stunned()
        || game.player.attack_timer > 0
    {
        return;
    }
    // The oXStart-derived ending branch precedes ordinary oExit in the source.
    let door = exit_query(game, "oXEnd")
        .receiver
        .or_else(|| exit_query(game, "oExit").receiver);
    if let Some(id) = door {
        complete_exit(game, id);
    }
}

/// Player Step2199: touching an ordinary exit deposits a remaining held item.
pub(crate) fn player_deposits(game: &mut Game) {
    if game.is_level() {
        deposit_at_exit(game);
    }
}

/// A damsel enters the door independently of the player. Each rescue increments
/// the source tally, but the transition creates one kiss actor whenever at
/// least one Damsel was saved; continuation therefore grants one life total.
fn rescue_held_damsel(game: &mut Game, id: u64, door_center: Vec2, action: ExitAction) {
    let Some(damsel) = game.world.entity_mut(id) else {
        return;
    };
    if damsel.health <= 0 || damsel.state == 4 {
        return;
    }
    damsel.state = 4;
    damsel.pos = door_center;
    damsel.previous_pos = door_center;
    damsel.vel = Vec2::default();
    damsel.held = false;
    damsel.sprite = if game.flags.contains("character_damsel") {
        "sPExit".into()
    } else if action == ExitAction::LeaveRoom {
        // The Up + grounded Player branch assigns sDamselExit. The passive
        // touch-deposit branch below uses the Damsel's own sDamselExit2.
        "sDamselExit".into()
    } else {
        "sDamselExit2".into()
    };
    damsel.data.insert("inactive".into(), 1.);
    damsel.data.insert("canPickUp".into(), 0.);
    game.player.held = None;
    increment_run_stat(game, "damsels");
    increment_run_stat(game, "xdamsels");
    increment_run_stat(game, "pending_damsel_kisses");
    if crate::statistics::is_real_level(game) {
        game.lifetime_stats
            .increment(crate::statistics::LifetimeCounter::DamselsSavedTotal);
    }
    game.flags.insert("damsel_rescued".into());
    game.sound("sndSteps", door_center);
}

pub(super) fn redeem_held_idol(game: &mut Game, id: u64, action: ExitAction) {
    let Some(idol) = game.world.entity(id) else {
        return;
    };
    let crystal = idol.object == "oCrystalSkull" || idol.sprite == "sCrystalSkull";
    let value = idol.value("value").max(0.) as u32;
    // Player Step pays `value * (global.levelType + 1)` directly. Read its
    // mirrored source global so Olmec's levelType=4 payout remains fivefold.
    let level_type = game.data.get("levelType").copied().unwrap_or(0.0).max(0.0) as u32;
    let multiplier = level_type.saturating_add(1);
    let amount = value.saturating_mul(multiplier);
    if action == ExitAction::LeaveRoom {
        game.player.money = game.player.money.saturating_add(amount);
    } else {
        *game.data.entry("collect".into()).or_default() += f64::from(amount);
        let counter = game.data.entry("collectCounter".into()).or_default();
        *counter = (*counter + 20.).min(100.);
    }
    if crate::statistics::is_real_level(game) {
        increment_run_stat(game, "idolsConverted");
        game.lifetime_stats
            .increment(crate::statistics::LifetimeCounter::IdolsConverted);
    }
    increment_run_stat(game, if crystal { "skulls" } else { "idols" });
    // Both source exit branches birth the collection flash before Destroy,
    // at the Player origin even when the idol itself has another offset.
    game.spawn(
        "oBigCollect",
        Vec2::new(game.player.pos.x, game.player.pos.y - 8.),
    );
    if let Some(idol) = game.world.entity_mut(id) {
        idol.alive = false;
        idol.held = false;
    }
    game.player.held = None;
    game.sound("sndCoin", game.player.pos);
}

/// Source oPlayer1 Step also deposits idols and live damsels merely by touching
/// an exit. This does not require Up, standing on the floor, or leaving the room.
fn deposit_at_exit(game: &mut Game) {
    let Some(id) = game.player.held else {
        return;
    };
    let contact = exit_query(game, "oExit");
    if !contact.contains_player_origin {
        return;
    }
    let Some(object) = game.world.entity(id).map(|e| e.object.clone()) else {
        return;
    };
    if object == "oDamsel" {
        if let Some(center) = contact
            .receiver
            .and_then(|door| game.world.entity(door))
            .map(|door| door_center(door.pos))
        {
            rescue_held_damsel(game, id, center, ExitAction::TouchDeposit);
        }
    } else if matches!(object.as_str(), "oGoldIdol" | "oCrystalSkull") {
        redeem_held_idol(game, id, ExitAction::TouchDeposit);
    }
}

#[derive(Debug, Default)]
pub(super) struct ExitContact {
    contains_player_origin: bool,
    receiver: Option<u64>,
}

/// Player Step gates its door branches with collision_point(...,prec=false),
/// then independently resolves instance_place with the Player's full mask.
/// Both queries use source family order, independently of physical storage.
pub(super) fn exit_query(game: &mut Game, family: &str) -> ExitContact {
    crate::dispatcher::register_instances(game);
    let doors: Vec<_> = crate::dispatcher::descendant_instances(game, family)
        .into_iter()
        .filter_map(|instance| match instance {
            crate::dispatcher::Instance::Entity(id) => game.world.entity(id),
            _ => None,
        })
        .filter(|door| door.engine_active)
        .collect();
    if !doors
        .iter()
        .any(|door| door.mask_contains(game.player.pos, crate::CollisionPrecision::BoundingBox))
    {
        return ExitContact::default();
    }
    let player_mask = game.player.collision_mask();
    ExitContact {
        contains_player_origin: true,
        receiver: doors
            .into_iter()
            .find(|door| player_mask.intersects_mask(&door.collision_mask()))
            .map(|door| door.id),
    }
}

fn door_center(origin: Vec2) -> Vec2 {
    Vec2::new(origin.x + 8., origin.y + 8.)
}

fn complete_exit(game: &mut Game, door_id: u64) {
    let Some(door) = game.world.entity(door_id) else {
        return;
    };
    let object = door.object.clone();
    let ending = object == "oXEnd";
    if crate::catalog::is_a(&object, "oExit") {
        // Classic oPlayer1 Step clears holdArrow in the inherited oExit
        // branch, including the Market and City of Gold portals.
        game.player.data.insert("hold_arrow".into(), 0.0);
    }
    let leads_to = door.text.get("leadsTo").cloned().unwrap_or_default();
    let center = door_center(door.pos);
    if object == "oXMarket" {
        game.flags.insert("genBlackMarket".into());
    }
    if object == "oXGold" {
        game.flags.insert("cityOfGold".into());
    }
    if !leads_to.is_empty() {
        game.flags.retain(|f| !f.starts_with("custom_level:"));
        game.flags.insert(format!("custom_level:{leads_to}"));
    }
    settle_exit_carry(game, center, ending);
    game.player.pos = center;
    game.player.previous_pos = center;
    // The source exit snaps the player but leaves xVel/yVel intact while
    // its inactive exit animation and the rest of the room keep running.
    if game.generation_revision == crate::GenerationRevision::HistoricalV1 {
        game.player.vel = Vec2::default();
    }
    game.flags.insert("render_discontinuity".into());
    if !ending {
        advance_from_ordinary_exit(game);
    }
    game.events.push(GameEvent::LevelComplete);
    crate::music::stop_all(game);
    game.sound("sndSteps", game.player.pos);
    let kind = if ending || (game.world.area == Area::Boss && object == "oExit") {
        crate::ending::EndingKind::Campaign
    } else {
        crate::ending::EndingKind::Transition
    };
    crate::ending::begin_exit(game, kind);
    if !ending {
        dislodge_grabbing_monkeys(game);
    }
}

fn settle_exit_carry(game: &mut Game, center: Vec2, ending: bool) {
    let held = game.player.held;
    let restore_stashed_type = held.is_some_and(|id| settle_held_item(game, id, center, ending));
    game.player.held = None;
    if restore_stashed_type {
        game.flags.retain(|flag| !flag.starts_with("carry:"));
        if let Some(object) = crate::items::explosives::hold_object(&game.player.pickup_item_type) {
            game.flags.insert(format!("carry:{object}"));
        }
    }
    if ending || held.is_some() {
        game.player.pickup_item_type.clear();
    }
}

/// Returns whether a loose supply stood in for the item type remembered by inventory cycling.
fn settle_held_item(game: &mut Game, id: u64, center: Vec2, ending: bool) -> bool {
    let Some(item) = game.world.entity(id) else {
        return false;
    };
    let object = item.object.clone();
    let heavy = item.value("heavy") > 0.;
    let armed = item.value("armed") > 0.;
    let live_damsel = object == "oDamsel" && item.health > 0;
    // oXEnd inherits oXStart. Its portal drops heavy items before redemption.
    if ending && heavy {
        release_item(game, id);
        return false;
    }
    match object.as_str() {
        "oDamsel" if live_damsel => rescue_held_damsel(game, id, center, ExitAction::LeaveRoom),
        "oGoldIdol" | "oCrystalSkull" => redeem_held_idol(game, id, ExitAction::LeaveRoom),
        "oDamsel" => {
            if let Some(damsel) = game.world.entity_mut(id) {
                // Its later own Step executes the THROWN branch after release.
                damsel.state = 2;
                damsel.held = false;
            }
        }
        _ if heavy => release_item(game, id),
        "oBomb" => {
            if armed {
                release_item(game, id);
            } else {
                game.player.bombs += 1.0;
                retire_supply(game, id);
            }
            return true;
        }
        "oRopeThrow" | "oRope" => {
            game.player.ropes += 1.0;
            retire_supply(game, id);
            return true;
        }
        _ => {
            // Store only pickupItem's type. The old instance is destroyed
            // without spawning fragments before the exit animation.
            game.flags.retain(|flag| !flag.starts_with("carry:"));
            game.flags.insert(format!("carry:{object}"));
            if let Some(item) = game.world.entity_mut(id) {
                item.data.insert("breakPieces".into(), 0.);
                item.held = false;
                item.alive = false;
            }
        }
    }
    false
}

fn release_item(game: &mut Game, id: u64) {
    if let Some(item) = game.world.entity_mut(id) {
        item.held = false;
    }
}

fn retire_supply(game: &mut Game, id: u64) {
    if let Some(item) = game.world.entity_mut(id) {
        item.alive = false;
        item.held = false;
    }
}

fn advance_from_ordinary_exit(game: &mut Game) {
    // Player Step pays pending collection at the ordinary exit. Animation End
    // handles collection that occurs later.
    let collect = game.data.remove("collect").unwrap_or(0.).max(0.) as u32;
    game.player.money = game.player.money.saturating_add(collect);
    *game.data.entry("xmoney".into()).or_default() += f64::from(collect);
    if let Some(thief) = game.data.get_mut("thiefLevel") {
        *thief = (*thief - 1.).max(0.);
    }
    if game.data.get("thiefLevel").copied().unwrap_or(0.) == 0. && !game.flags.contains("murderer")
    {
        game.flags.remove("wanted");
    }
    let next_level = game.world.level.saturating_add(1);
    // Player Step advances currLevel before the exit animation. The port's
    // loader uses next_level; keep the source and loader in sync at this edge.
    game.data.insert("currLevel".into(), f64::from(next_level));
    game.data.insert("next_level".into(), f64::from(next_level));
}

fn dislodge_grabbing_monkeys(game: &mut Game) {
    // Player Step932–943 visits active GRAB monkeys in descendant order and
    // samples both random values before their later Step can steal again.
    for instance in crate::dispatcher::descendant_instances(game, "oMonkey") {
        let crate::dispatcher::Instance::Entity(id) = instance else {
            continue;
        };
        if !game
            .world
            .entity(id)
            .is_some_and(|monkey| monkey.engine_active && monkey.state == 7)
        {
            continue;
        }
        let x_vel = f64::from(game.rng.range(2)) - f64::from(game.rng.range(2));
        let monkey = game.world.entity_mut(id).unwrap();
        monkey.vel = Vec2::new(x_vel, -4.);
        monkey.state = 1;
        monkey.data.insert("vine_counter".into(), 20.);
        monkey.data.insert("grab_counter".into(), 60.);
    }
}

fn increment_run_stat(game: &mut Game, key: &str) {
    *game.data.entry(key.into()).or_default() += 1.;
}

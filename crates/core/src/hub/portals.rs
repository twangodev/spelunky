//! Source start-door selection and Animation End transitions.

use super::{HubDestination, HubKind, authored::furthest_shortcut, scores_start_from_challenge};
use crate::{Game, PlayerState, RunState, characters, collision_queries::player_door_contact};
use serde::{Deserialize, Serialize};

/// Source oPlayer1 pExit values for authored start-door descendants.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum HubPortal {
    Start,
    End,
    Scores,
    Tutorial,
    Title,
    Shortcut5,
    Shortcut9,
    Shortcut13,
    Sun,
    Moon,
    Stars,
    Change,
    Change2,
}

/// oPlayer1's start-door branch, before inventory actions and hurt queries.
pub(crate) fn player_portal_actions(game: &mut Game) {
    let source_up = game.player.value("source_k_up") >= 0.5;
    if (game.flags.contains("hub") || game.flags.contains("tutorial")) && source_up {
        activate_portal(game);
    }
}

/// The player's Title Step replaces the climbing controller before input can
/// release the rope. The dummy then ascends and fades into the exit credits.
pub(crate) fn begin_title_exit(game: &mut Game) -> bool {
    if !game.flags.contains("hub_title")
        || !crate::player::source_climbing(game)
        || game.player.pos.y >= 32.
        || game.state != RunState::Playing
    {
        return false;
    }
    if game.player.held.is_some() {
        release_portal_item(game);
    }
    crate::ending::begin_title_credits(game);
    true
}

fn release_portal_item(game: &mut Game) {
    game.player.pickup_item_type.clear();
    game.release_held_entity();
}

pub(super) fn activate_portal(game: &mut Game) {
    if !crate::player::source_platform_grounded(game)
        || game.player.health <= 0.0
        || game.player.state == PlayerState::Dead
        || game.player.is_stunned()
        || game.player.attack_timer > 0
        || game.player.is_exiting()
        || game.state != RunState::Playing
    {
        return;
    }

    let Some(contact) = player_door_contact(game, "oXStart") else {
        return;
    };
    let mut portal_point = contact.origin;
    if let Some(door) = contact.receiver {
        portal_point.x = door.pos.x + 8.0;
    }

    // pExit is resolved at the snapped position, using the source's explicit
    // subtype precedence rather than assuming it is the same instance that
    // `instance_place` selected.
    let portal = [
        ("oXScores", HubPortal::Scores),
        ("oXTutorial", HubPortal::Tutorial),
        ("oXTitle", HubPortal::Title),
        ("oXEnd", HubPortal::End),
        ("oXShortcut5", HubPortal::Shortcut5),
        ("oXShortcut9", HubPortal::Shortcut9),
        ("oXShortcut13", HubPortal::Shortcut13),
        ("oXSun", HubPortal::Sun),
        ("oXMoon", HubPortal::Moon),
        ("oXStars", HubPortal::Stars),
        ("oXChange", HubPortal::Change),
        ("oXChange2", HubPortal::Change2),
    ]
    .into_iter()
    .find_map(|(object, portal)| {
        contact
            .contains_subtype(portal_point, object)
            .then_some(portal)
    })
    .unwrap_or(HubPortal::Start);
    game.player.pos.x = portal_point.x;
    // rTitle includes the level-five door even before any tunnel is unlocked.
    let required = match portal {
        HubPortal::Shortcut9 => 9,
        HubPortal::Shortcut13 => 13,
        _ => 0,
    };
    if furthest_shortcut(&game.flags).unwrap_or_default() < required {
        return;
    }
    release_portal_item(game);
    crate::ending::begin_hub_exit(game, portal);
    if portal != HubPortal::Change2 {
        crate::music::stop_all(game);
    }
    game.sound("sndSteps", game.player.pos);
}

fn change_character(game: &mut Game, flag: &str, target: characters::Character, facing: i8) {
    let character = if game.flags.remove(flag) {
        characters::selected(game)
    } else {
        target
    };
    // The Exit sprite has already wrapped this frame.
    let image_index = game.player.animation;
    characters::apply(game, character);
    game.player.animation = image_index;
    crate::player::assign_platform(game, PlayerState::Standing);
    game.player.vel.x = 0.;
    game.player.invincible = 0;
    game.player.set_value("active", 1.);
    game.player.set_value("depth", 50.);
    game.player.facing = facing;
    game.state = RunState::Playing;
}

/// Animation End commits the source pExit branch after common collect payout.
pub fn complete_portal(game: &mut Game, portal: HubPortal) {
    use HubDestination::{Campaign, Hub, Tutorial};
    use characters::Character::{Damsel, TunnelMan};
    let destination = match portal {
        HubPortal::Change => return change_character(game, "character_damsel", Damsel, -1),
        HubPortal::Change2 => return change_character(game, "character_tunnelman", TunnelMan, 1),
        HubPortal::End => unreachable!("xEND enters the campaign chamber in Animation End"),
        HubPortal::Start if game.flags.remove("first_time") => {
            game.flags.insert("onboarding_consumed".into());
            Tutorial
        }
        HubPortal::Start => Campaign(1),
        HubPortal::Tutorial => Tutorial,
        HubPortal::Scores => {
            let start = scores_start_from_challenge(&game.flags).unwrap_or(0);
            super::set_start_slot(game, "scores_start:", start);
            Hub(HubKind::Scores)
        }
        HubPortal::Title => {
            if game.flags.contains("tutorial") {
                game.flags.insert("reset_run_on_title".into());
                super::set_start_slot(game, "title_start:", 3);
            } else if game.flags.contains("hub_scores") {
                super::set_start_slot(game, "title_start:", 1);
            }
            Hub(HubKind::Title)
        }
        HubPortal::Shortcut5 => Campaign(5),
        HubPortal::Shortcut9 => Campaign(9),
        HubPortal::Shortcut13 => Campaign(13),
        HubPortal::Sun => Hub(HubKind::Sun),
        HubPortal::Moon => Hub(HubKind::Moon),
        HubPortal::Stars => Hub(HubKind::Stars),
    };
    if destination == Tutorial {
        game.world.level = 0;
        game.set_tutorial_supplies();
    }
    destination.queue(game);
    game.state = RunState::Transition;
}

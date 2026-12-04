//! Source start-door selection and Animation End transitions.

use super::authored::ShortcutUnlocks;
use crate::{Game, PlayerState, RunState};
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
    let source_up = game
        .player
        .data
        .get("source_k_up")
        .is_some_and(|value| *value >= 0.5);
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
    if let Some(id) = game.player.held.take() {
        game.player.pickup_item_type.clear();
        if let Some(item) = game.world.entity_mut(id) {
            item.held = false;
        }
    }
    crate::ending::begin_title_credits(game);
    true
}

pub(super) fn activate_portal(game: &mut Game) {
    if !crate::player::source_platform_grounded(game)
        || game.player.health <= 0.0
        || game.player.state == PlayerState::Dead
        || game.state == RunState::Dead
        || game.player.is_stunned()
        || game.player.attack_timer > 0
        || game.player.is_exiting()
        || game.state != RunState::Playing
    {
        return;
    }

    // Player Step first gates on collision_point(x, y, oXStart), then resolves
    // `instance_place(x, y, oXStart)` separately. Both source queries see only
    // active members and preserve the registered family order; the latter
    // uses the Player's full sprite mask rather than its origin point.
    crate::dispatcher::register_instances(game);
    let doors: Vec<_> = crate::dispatcher::descendant_instances(game, "oXStart")
        .into_iter()
        .filter_map(|instance| match instance {
            crate::dispatcher::Instance::Entity(id) => game.world.entity(id),
            _ => None,
        })
        .filter(|door| door.alive && door.engine_active)
        .cloned()
        .collect();
    if !doors
        .iter()
        .any(|door| door.mask_contains(game.player.pos, crate::CollisionPrecision::BoundingBox))
    {
        return;
    }
    let player_mask = game.player.collision_mask();
    let receiver = doors
        .iter()
        .find(|door| player_mask.intersects_mask(&door.collision_mask()));
    if let Some(receiver) = receiver {
        game.player.pos.x = receiver.pos.x + 8.0;
    }

    // pExit is resolved after the receiver snap, using the source's explicit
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
        doors
            .iter()
            .any(|door| {
                door.object == object
                    && door.mask_contains(game.player.pos, crate::CollisionPrecision::BoundingBox)
            })
            .then_some(portal)
    })
    .unwrap_or(HubPortal::Start);
    let shortcuts = ShortcutUnlocks::from_flags(&game.flags);
    // The level-five shortcut is authored into rTitle and the source player
    // accepts it unconditionally. Only the later doors appear after their
    // tunnel donations; those rooms are already guarded by their creation
    // conditions, with this check protecting stray/custom instances too.
    if matches!(portal, HubPortal::Shortcut9) && !shortcuts.level_nine
        || matches!(portal, HubPortal::Shortcut13) && !shortcuts.level_thirteen
    {
        return;
    }
    if let Some(id) = game.player.held.take() {
        if let Some(item) = game.world.entity_mut(id) {
            item.held = false;
        }
    }
    game.player.pickup_item_type.clear();
    crate::ending::begin_hub_exit(game, portal);
    if portal != HubPortal::Change2 {
        crate::music::stop_all(game);
    }
    game.sound("sndSteps", game.player.pos);
}

/// Animation End commits the source pExit branch after common collect payout.
pub fn complete_portal(game: &mut Game, portal: HubPortal) {
    if matches!(portal, HubPortal::Change | HubPortal::Change2) {
        let (selected, other) = if portal == HubPortal::Change {
            ("character_damsel", "character_tunnelman")
        } else {
            ("character_tunnelman", "character_damsel")
        };
        if !game.flags.remove(selected) {
            game.flags.remove(other);
            game.flags.insert(selected.into());
        }
        let character = crate::characters::selected(game);
        let image_index = game.player.animation;
        crate::characters::apply(game, character);
        // Source character switches mutate inventory, not image_index. Its
        // automatic animation pass has already wrapped the Exit index.
        game.player.animation = image_index;
        crate::player::assign_platform(game, PlayerState::Standing);
        game.player.vel.x = 0.;
        game.player.invincible = 0;
        game.player.data.insert("active".into(), 1.);
        game.player.data.insert("depth".into(), 50.);
        game.player.facing = if portal == HubPortal::Change { -1 } else { 1 };
        game.player.set_sprite(match character {
            crate::characters::Character::Damsel => "sDamselLeft",
            crate::characters::Character::TunnelMan => "sTunnelLeft",
            crate::characters::Character::Explorer => "sStandLeft",
        });
        game.state = RunState::Playing;
        return;
    }
    let destination = match portal {
        HubPortal::Scores => "scores",
        HubPortal::End => unreachable!("xEND enters the campaign chamber in Animation End"),
        HubPortal::Tutorial => "tutorial",
        HubPortal::Start if game.flags.remove("first_time") => {
            game.flags.insert("onboarding_consumed".into());
            "tutorial"
        }
        HubPortal::Title => "title",
        HubPortal::Shortcut5 => "shortcut5",
        HubPortal::Shortcut9 => "shortcut9",
        HubPortal::Shortcut13 => "shortcut13",
        HubPortal::Sun => "sun",
        HubPortal::Moon => "moon",
        HubPortal::Stars => "stars",
        _ => "campaign",
    };
    if destination == "tutorial" {
        // Both xSTART's first-use branch and xTUTORIAL use these inventory
        // values. Only the former consumes the firstTime sentinel.
        game.world.level = 0;
        game.player.bombs = 0.0;
        game.player.ropes = 2.0;
    }
    if destination == "scores" {
        let start = if game.flags.contains("hub_sun") {
            1
        } else if game.flags.contains("hub_moon") {
            2
        } else if game.flags.contains("hub_stars") {
            3
        } else {
            0
        };
        game.flags.retain(|f| !f.starts_with("scores_start:"));
        game.flags.insert(format!("scores_start:{start}"));
    }
    if destination == "title" {
        if game.flags.contains("hub_scores") || game.flags.contains("tutorial") {
            let start = if game.flags.contains("tutorial") {
                3
            } else {
                1
            };
            if game.flags.contains("tutorial") {
                game.flags.insert("reset_run_on_title".into());
            }
            game.flags.retain(|f| !f.starts_with("title_start:"));
            game.flags.insert(format!("title_start:{start}"));
        }
    }
    game.flags.retain(|f| !f.starts_with("hub_destination:"));
    game.flags.insert(format!("hub_destination:{destination}"));
    game.state = RunState::Transition;
}

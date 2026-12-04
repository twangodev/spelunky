//! Source sign messages and their two consumption phases.
use crate::{Entity, Game, GameEvent, catalog};

use super::light;

#[derive(Clone, Copy)]
enum MessagePhase {
    ScreenBeginStep,
    LevelDraw,
}

/// Real receivers override the implicit room/controller adapter, including
/// inactive receivers retained outside query-visible storage. Visibility only
/// gates Draw; oScreen is invisible but still receives Begin Step.
fn message_receivers(game: &Game, phase: MessagePhase) -> usize {
    let object = match phase {
        MessagePhase::ScreenBeginStep => "oScreen",
        MessagePhase::LevelDraw => "oLevel",
    };
    let mut actual = game
        .world
        .entities
        .iter()
        .chain(game.dispatcher.hidden_entities().iter())
        .filter(|e| e.alive && catalog::is_a(&e.object, object))
        .peekable();
    if actual.peek().is_none() {
        return usize::from(game.is_level());
    }
    actual
        .filter(|e| {
            e.engine_active
                && (!matches!(phase, MessagePhase::LevelDraw)
                    || e.data.get("visible").map_or_else(
                        || catalog::object(&e.object).is_some_and(|o| o.visible),
                        |v| *v != 0.0,
                    ))
        })
        .count()
}

/// Returns the last positive pre-decrement timer drawn by this callback phase.
fn consume_message(game: &mut Game, receivers: usize) -> f64 {
    let Some(timer) = game.data.get_mut("message_timer") else {
        return 0.0;
    };
    let mut drawn = 0.0;
    for _ in 0..receivers {
        if *timer > 0.0 {
            drawn = *timer;
            *timer -= 1.0;
        } else {
            break;
        }
    }
    drawn
}

/// oScreen Begin Step draws and screen_refresh()s BEFORE normal Step producers.
/// Pausing/focus freeze never calls Game.step. A dead Player still exists.
pub(crate) fn begin_step(game: &mut Game) -> f64 {
    let receivers = if game.is_level() && game.player.engine_active {
        message_receivers(game, MessagePhase::ScreenBeginStep)
    } else {
        0
    };
    light::capture_screen_red_lamps(game, receivers > 0);
    consume_message(game, receivers)
}

/// oLevel Draw is a second consumption in bright rooms. It writes the offscreen
/// surface after Screen Begin's refresh, and must run once per source Draw,
/// never once per interpolated host render. Actual receivers need no Player.
pub(crate) fn message_draw(game: &mut Game) -> f64 {
    let receivers = if game.world.dark {
        0
    } else {
        message_receivers(game, MessagePhase::LevelDraw)
    };
    consume_message(game, receivers)
}

pub(super) fn sign(game: &mut Game, e: &Entity) {
    let mask = e.sprite_bounds();
    if !mask.intersects(game.player.sprite_bounds())
        && !game.world.entities.iter().any(|character| {
            character.alive
                && catalog::is_a(&character.object, "oCharacter")
                && mask.intersects(character.sprite_bounds())
        })
    {
        return;
    }
    // The source collision refreshes the global display lifetime every tick.
    game.data.insert("message_timer".into(), 200.0);
    // Collision assigns both globals EVERY time, including an empty first
    // line and after another producer assigned a message earlier this tick.
    game.events.push(GameEvent::Dialogue(crate::SourceMessage {
        first: e.text.get("message").cloned().unwrap_or_default(),
        second: e.text.get("message2").cloned().unwrap_or_default(),
        ticks: 200,
    }));
}

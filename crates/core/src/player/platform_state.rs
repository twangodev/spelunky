//! The source platform state is independent of its dead/stunned flags.
//! Keep it only when the host's extra Stunned/Dead enums hide that value.
use crate::{Game, GenerationRevision, Player, PlayerState};

const KEY: &str = "source_platform_state";

#[derive(Debug, Clone, Copy, PartialEq, Eq, strum::FromRepr)]
#[repr(u8)]
pub(crate) enum State {
    Standing = 10,
    Running = 11,
    Ducking = 12,
    LookingUp = 13,
    Climbing = 14,
    Jumping = 15,
    Falling = 16,
    Dying = 17,
    Hanging = 23,
    DuckToHang = 24,
}
impl State {
    fn code(self) -> f64 {
        f64::from(self as u8)
    }

    fn decode(code: f64) -> Option<Self> {
        Self::from_repr(code as u8).filter(|state| state.code() == code)
    }

    fn from_host(state: PlayerState) -> Option<Self> {
        Some(match state {
            PlayerState::Standing => Self::Standing,
            PlayerState::Running => Self::Running,
            PlayerState::Ducking => Self::Ducking,
            PlayerState::LookingUp => Self::LookingUp,
            PlayerState::Climbing => Self::Climbing,
            PlayerState::Jumping => Self::Jumping,
            PlayerState::Falling => Self::Falling,
            PlayerState::Hanging => Self::Hanging,
            PlayerState::Stunned | PlayerState::Dead => return None,
        })
    }
    fn host(self) -> Option<PlayerState> {
        Some(match self {
            Self::Standing => PlayerState::Standing,
            Self::Running => PlayerState::Running,
            Self::Ducking | Self::DuckToHang => PlayerState::Ducking,
            Self::LookingUp => PlayerState::LookingUp,
            Self::Climbing => PlayerState::Climbing,
            Self::Jumping => PlayerState::Jumping,
            Self::Falling => PlayerState::Falling,
            Self::Hanging => PlayerState::Hanging,
            // Declared in characterCreateEvent, with no ordinary Player writer.
            Self::Dying => return None,
        })
    }
    fn grounded(self) -> bool {
        matches!(
            self,
            Self::Standing | Self::Running | Self::Ducking | Self::LookingUp
        )
    }
}

pub(super) fn canonical(game: &Game) -> bool {
    game.generation_revision == GenerationRevision::SourceClassicV2
}

pub(super) fn read(player: &Player, canonical: bool) -> Option<State> {
    if canonical && player.value("duck_to_hang") != 0.0 {
        return Some(State::DuckToHang);
    }
    State::from_host(player.state).or_else(|| {
        // Legacy class bits cannot distinguish exact platform states.
        if !canonical {
            return None;
        }
        State::decode(*player.data.get(KEY)?)
    })
}

pub(super) fn remember(player: &mut Player, state: State) {
    player.set_value(KEY, state.code());
    cache_traits(player, state.grounded(), state == State::Climbing);
}

pub(super) fn cache_traits(player: &mut Player, grounded: bool, climbing: bool) {
    player.set_value("source_platform_grounded", f64::from(grounded));
    player.set_value("source_platform_climbing", f64::from(climbing));
}

pub(super) fn settle_after_injury(player: &mut Player, canonical: bool) {
    if !canonical {
        cache_traits(player, player.value("duck_to_hang") == 0.0, false);
    } else if !matches!(read(player, true), Some(State::Ducking | State::DuckToHang)) {
        assign(player, State::Standing, true);
    }
}

pub(super) fn capture(player: &mut Player, canonical: bool) {
    if canonical && let Some(state) = read(player, true) {
        remember(player, state);
    }
}

pub(super) fn assign(player: &mut Player, state: State, canonical: bool) {
    debug_assert!(state != State::Dying, "no ordinary Player DYING writer");
    if canonical {
        // A literal state=DUCKING (12) replaces DUCKTOHANG (24); callers
        // assigning the DTH state must request it explicitly.
        if state == State::DuckToHang {
            player.set_value("duck_to_hang", 1.0);
        } else if player.value("duck_to_hang") != 0.0 {
            player.set_value("duck_to_hang", 0.0);
        }
        if matches!(player.state, PlayerState::Stunned | PlayerState::Dead) {
            remember(player, state);
            return;
        }
    }
    if let Some(host) = state.host() {
        player.state = host;
    }
    if canonical && player.data.contains_key(KEY) {
        remember(player, state);
    }
}

pub(super) fn recovered(player: &mut Player, canonical: bool) {
    if player.state == PlayerState::Stunned {
        player.state = if canonical {
            read(player, true)
                .and_then(State::host)
                .unwrap_or(PlayerState::Standing)
        } else {
            PlayerState::Standing
        };
    }
}

pub(super) fn grounded(player: &Player, canonical: bool) -> bool {
    if canonical && let Some(state) = read(player, true) {
        return state.grounded();
    }
    // Compatibility fallback: only the known class, never an invented subtype.
    super::source_grounded(player)
}

// These two historical Player preludes used the raw enum/class cache,
// unlike their source_grounded item/character callers (which exclude DTH).
pub(super) fn prelude_grounded(player: &Player, canonical: bool) -> bool {
    if canonical {
        grounded(player, true)
    } else {
        super::grounded_state(player.state)
            || (matches!(player.state, PlayerState::Stunned | PlayerState::Dead)
                && player.value("source_platform_grounded") != 0.0)
    }
}

pub(crate) fn source_grounded(game: &Game) -> bool {
    grounded(&game.player, canonical(game))
}
pub(crate) fn source_airborne(game: &Game) -> bool {
    matches!(
        read(&game.player, canonical(game)),
        Some(State::Jumping | State::Falling)
    )
}
/// Fall timing and held-item depth both honor the legacy climbing bit
/// when the stunned/dead presentation hides the platform state.
pub(super) fn prelude_climbing(player: &Player, canonical: bool) -> bool {
    match read(player, canonical) {
        Some(state) => state == State::Climbing,
        None => player.value("source_platform_climbing") != 0.0,
    }
}

/// Historical character attachments read only the exposed platform state.
pub fn source_climbing(game: &Game) -> bool {
    if canonical(game) {
        prelude_climbing(&game.player, true)
    } else {
        game.player.state == PlayerState::Climbing
    }
}

pub(crate) fn source_ducking(game: &Game) -> bool {
    matches!(read(&game.player, canonical(game)), Some(State::Ducking))
}
pub(crate) fn source_hanging(game: &Game) -> bool {
    matches!(read(&game.player, canonical(game)), Some(State::Hanging))
}
pub(crate) fn source_falling(game: &Game) -> bool {
    matches!(read(&game.player, canonical(game)), Some(State::Falling))
}

pub(crate) fn enter_stunned(game: &mut Game) {
    let canonical = canonical(game);
    let player = &mut game.player;
    capture(player, canonical);
    if canonical {
        player.set_value("source_stunned", 1.0);
    }
    if !canonical || player.state != PlayerState::Dead {
        player.state = PlayerState::Stunned;
    }
}
pub(crate) fn enter_dead(game: &mut Game) {
    let canonical = canonical(game);
    capture(&mut game.player, canonical);
    game.player.state = PlayerState::Dead;
}
pub(crate) fn assign_platform(game: &mut Game, state: PlayerState) {
    let canonical = canonical(game);
    if let Some(state) = State::from_host(state) {
        assign(&mut game.player, state, canonical);
    } else {
        debug_assert!(false, "use independent stun/dead adapters for host flags");
    }
}
pub(crate) fn revive(game: &mut Game) {
    if game.player.state != PlayerState::Dead {
        return;
    }
    let canonical = canonical(game);
    let player = &mut game.player;
    if canonical && let Some(state) = read(player, true).and_then(State::host) {
        player.state = state;
        return;
    }
    // Existing historical/old-save adapter when no exact state was retained.
    player.state = if player.stun > 0 {
        PlayerState::Stunned
    } else {
        PlayerState::Falling
    };
}

#[cfg(test)]
#[path = "platform_state_tests.rs"]
mod tests;

#[test]
fn platform_codes_preserve_the_gap_and_reject_fractional_states() {
    for code in 0..=u8::MAX {
        let decoded = State::decode(f64::from(code));
        assert_eq!(decoded.is_some(), matches!(code, 10..=17 | 23 | 24));
    }
    for invalid in [10.5, 23.25, -1.0, 266.0, f64::NAN, f64::INFINITY] {
        assert_eq!(State::decode(invalid), None);
    }
}

use crate::{Entity, Game, Player, PlayerState, Vec2, characters::Character, hub};

use super::{OpeningKind, OpeningState, hide_player, spawn_dummy};

/// Start zero is the source alarm-driven entrance. Completed/return starts
/// already have their source player and Flare created by the hub controller.
pub fn begin_title(game: &mut Game, start: u8) {
    game.draw_view = None;
    if start != 0 {
        game.opening = None;
        crate::music::play(game, "musTitle", true);
        return;
    }
    let mut state = OpeningState::new(OpeningKind::Title);
    state.alarms[0] = 50;
    hide_player(game);
    game.camera = Vec2::new(320., 0.);
    game.previous_camera = game.camera;
    game.opening = Some(state);
}

pub(super) fn try_skip_entrance(game: &mut Game, state: &OpeningState, skip: bool) -> bool {
    if !skip || state.can_pause {
        return false;
    }
    game.flags.insert("title_start:2".into());
    game.load_hub(hub::HubKind::Title);
    true
}

pub(super) fn alarm(game: &mut Game, state: &mut OpeningState, index: usize) {
    const STAGE_DELAYS: [i32; 3] = [100, 70, 50];
    if let Some(&delay) = STAGE_DELAYS.get(index) {
        let next = index + 1;
        state.stage = next as u8;
        if next == STAGE_DELAYS.len() {
            let flare = Vec2::new(600., -8.);
            game.spawn("oFlare", flare);
            game.sound("sndIgnite", flare);
        }
        state.alarms[next] = delay;
    } else if index == STAGE_DELAYS.len() {
        spawn_dummy(game, state, "oPDummy4", Vec2::new(600., -32.));
        state.can_pause = true;
        crate::music::title_alarm_play(game);
    }
}

pub(super) fn step_dummy(state: &mut OpeningState, e: &mut Entity) -> Option<Vec2> {
    e.pos.x += e.vel.x;
    if e.pos.y >= 160. {
        e.set_sprite("sFallLeft");
        e.vel.y = 4.2;
    } else {
        e.set_sprite("sClimbUp3");
        e.vel.y = 2.;
        state.schedule_climb_sound();
    }
    if e.pos.y >= 184. {
        e.pos.y = 184.;
        e.alive = false;
        state.player_present = true;
        Some(e.pos)
    } else {
        None
    }
}

pub(super) fn land_player(player: &mut Player, pos: Vec2, character: Character) {
    player.place_at(pos);
    player.vel = Vec2::default();
    player.facing = -1;
    player.state = PlayerState::Falling;
    player.data.remove("hidden");
    player.data.insert("active".into(), 1.);
    player.animation = 0.;
    player.set_sprite(character.idle_sprite());
    player.data.insert("depth".into(), 50.);
}

pub(super) fn update_darkness(game: &Game, state: &mut OpeningState) {
    if state.need_dark
        && let Some(flare) = game.world.first_live("oFlare")
    {
        state.darkness = (160. - flare.pos.y).max(0.) / 160.;
        state.need_dark = state.darkness != 0.;
    }
}

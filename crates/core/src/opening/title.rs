use crate::{Game, PlayerState, Vec2, hub, model::Entity};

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
    match index {
        0 => {
            state.stage = 1;
            state.alarms[1] = 100;
        }
        1 => {
            state.stage = 2;
            state.alarms[2] = 70;
        }
        2 => {
            state.stage = 3;
            game.spawn("oFlare", Vec2::new(600., -8.));
            game.sound("sndIgnite", Vec2::new(600., -8.));
            state.alarms[3] = 50;
        }
        3 => {
            spawn_dummy(game, state, "oPDummy4", Vec2::new(600., -32.));
            state.can_pause = true;
            crate::music::title_alarm_play(game);
        }
        _ => {}
    }
}

pub(super) fn step_dummy(game: &mut Game, state: &mut OpeningState, e: &mut Entity) {
    e.pos.x += e.vel.x;
    if e.pos.y >= 160. {
        e.set_sprite("sFallLeft");
        e.vel.y = 4.2;
    } else {
        e.set_sprite("sClimbUp3");
        e.vel.y = 2.;
        if state.dummy_alarms[2] < 1 {
            state.dummy_alarms[2] = 8;
        }
    }
    if e.pos.y >= 184. {
        e.pos.y = 184.;
        e.alive = false;
        state.player_present = true;
        game.player.pos = e.pos;
        game.player.previous_pos = e.pos;
        game.player.vel = Vec2::default();
        game.player.facing = -1;
        game.player.state = PlayerState::Falling;
        game.player.data.remove("hidden");
        game.player.data.insert("active".into(), 1.);
        game.player.animation = 0.;
        game.player
            .set_sprite(match crate::characters::selected(game) {
                crate::characters::Character::Explorer => "sStandLeft",
                crate::characters::Character::Damsel => "sDamselLeft",
                crate::characters::Character::TunnelMan => "sTunnelLeft",
            });
        game.player.data.insert("depth".into(), 50.);
    }
}

pub(super) fn update_darkness(game: &Game, state: &mut OpeningState) {
    if state.need_dark {
        if let Some(flare) = game
            .world
            .entities
            .iter()
            .find(|e| e.alive && e.object == "oFlare")
        {
            state.darkness = (160. - flare.pos.y).max(0.) / 160.;
            if state.darkness == 0. {
                state.need_dark = false;
            }
        }
    }
}

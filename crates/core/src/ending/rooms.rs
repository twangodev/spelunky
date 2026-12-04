use std::{collections::BTreeMap, sync::OnceLock};

use serde::Deserialize;

use crate::{
    generation::GenerationContext,
    model::{Game, Vec2, World},
};

use super::{
    EndingKind, EndingStage, EndingState,
    actors::{add_carry_ornaments, init_actor, spawn},
    transition,
};

#[derive(Deserialize)]
struct CinematicAssets {
    rooms: BTreeMap<String, AuthoredRoom>,
}

#[derive(Deserialize)]
struct AuthoredRoom {
    width: u64,
    height: u64,
    instances: Vec<AuthoredInstance>,
}

#[derive(Deserialize)]
pub(super) struct AuthoredInstance {
    object: String,
    x: f64,
    y: f64,
}

impl AuthoredInstance {
    fn position(&self) -> Vec2 {
        Vec2::new(self.x, self.y)
    }
}

fn generation_context(game: &Game) -> GenerationContext {
    GenerationContext {
        has_spectacles: game.player.has("Spectacles"),
        has_cemetery: game.flags.contains("cemetary") || game.flags.contains("cemetery"),
        has_city_of_gold: game.flags.contains("cityOfGold") || game.flags.contains("city_of_gold"),
    }
}

pub(super) fn initialize_room_terrain_creates(game: &mut Game, instances: &[AuthoredInstance]) {
    if game.generation_revision != crate::model::GenerationRevision::SourceClassicV2 {
        crate::hub::initialize_brick_variants(game);
        return;
    }

    let context = generation_context(game);
    for instance in instances {
        let object = instance.object.as_str();
        if object == "oLava" {
            let position = instance.position();
            if let Some(id) = game
                .world
                .entities
                .iter()
                .find(|entity| {
                    entity.object == "oLava"
                        && entity.pos == position
                        && entity.value("lava_initialized") == 0.0
                })
                .map(|entity| entity.id)
            {
                crate::world_events::initialize_source_lava_create(game, id);
            }
            continue;
        }
        if !matches!(
            object,
            "oBrick" | "oLush" | "oDark" | "oTemple" | "oIce" | "oBlock"
        ) {
            continue;
        }
        let x = instance.x;
        let y = instance.y;
        if x < 0. || y < 0. || x % 16. != 0. || y % 16. != 0. {
            continue;
        }
        crate::generation::initialize_source_room_terrain(
            &mut game.world,
            &mut game.rng,
            (x / 16.) as usize,
            (y / 16.) as usize,
            object,
            context,
        );
    }
}

/// Load authored instances in file order and retain the gameplay counters the
/// host reads when recording the run.
pub fn load_room(game: &mut Game, name: &str) {
    static CINEMATICS: OnceLock<CinematicAssets> = OnceLock::new();
    let assets = CINEMATICS.get_or_init(|| {
        serde_json::from_str(include_str!("../../../../assets/cinematics.json"))
            .expect("checked cinematic assets")
    });
    let room = assets
        .rooms
        .get(name)
        .unwrap_or_else(|| panic!("unknown cinematic room {name}"));
    let mut world = World::new(
        room.width as usize / 16,
        (room.height as usize).div_ceil(16),
        game.world.area,
        game.world.level,
    );
    world.name = name.into();
    for instance in &room.instances {
        let position = instance.position();
        let object = instance.object.as_str();
        if object == "oEndPlat" {
            // This authored oSolid is an eighty-pixel moving platform. A
            // sixteen-pixel terrain cell loses both its mask and carry motion.
            world.spawn(object, position);
        } else {
            crate::hub::add_instance(&mut world, object, position, false);
        }
    }
    game.world = world;
    initialize_room_terrain_creates(game, &room.instances);
    let context = generation_context(game);
    if !crate::generation::initialize_authored_setup_walls(
        &mut game.world,
        &mut game.rng,
        game.generation_revision,
        !game.flags.contains("low_graphics"),
        context.has_city_of_gold,
        context.has_cemetery,
    ) {
        crate::hub::setup_wall_sprites(&mut game.world);
    }
    game.camera = Vec2::default();
    game.previous_camera = game.camera;
    game.level_tick = 0;
    game.player.data.insert("hidden".into(), 1.);
    game.data.insert("darkness".into(), 0.);
    game.data.insert("darkness_lerp".into(), 0.);
    game.flags.insert("render_discontinuity".into());
}

pub(super) fn enter(game: &mut Game, s: &mut EndingState, stage: EndingStage, room: &str) {
    // oEnd.events/Room End clears global.shake when leaving rEnd.
    if game.world.name == "rEnd" {
        game.data.insert("shake".into(), 0.);
    }
    load_room(game, room);
    if stage == EndingStage::Transition {
        // oTransition Create clears global.message and global.message2 as
        // soon as the authored tally room is created, before its first Step.
        game.events
            .push(crate::model::GameEvent::ClearSourceDialogue);
    }
    s.stage = stage;
    s.stage_tick = 0;
    s.alarms = [-1; 12];
    s.actor_alarms.clear();
    s.animation_order.clear();
    s.music.clear();
    let ids: Vec<_> = game.world.entities.iter().map(|e| e.id).collect();
    for id in ids {
        init_actor(game, s, id);
    }
    if matches!(
        stage,
        EndingStage::Chamber | EndingStage::Transition | EndingStage::Credits
    ) {
        crate::music::stop_all(game);
    }
    match stage {
        EndingStage::Chamber => {
            if let Some(actor) = game
                .world
                .entities
                .iter_mut()
                .find(|e| e.object == "oPDummy")
            {
                actor.state = 2;
            }
            add_carry_ornaments(game, s);
        }
        EndingStage::Volcano => {
            s.alarms[0] = 50;
            s.alarms[2] = 10;
        }
        EndingStage::Landing | EndingStage::Summary => {
            s.draw_status = 0;
            s.money_count = 0;
            s.fade_out = false;
            s.fade_in = false;
            s.fade_level = 0.;
            s.bonus_scheduled = false;
            s.alarms[0] = 50;
            set_menu(game, false);
        }
        EndingStage::Credits => {
            s.fade_in = true;
            s.fade_out = false;
            s.fade_level = 1.;
            s.credits_page = 0;
            s.scroll_started = false;
            s.scrolling = false;
            if s.kind == EndingKind::TitleCredits {
                spawn(game, s, "oIntroBG", Vec2::new(-120., 112.));
            }
        }
        EndingStage::Transition => {
            // oTransition Create clears the tutorial run after its ordinary
            // exit has advanced currLevel from zero to one. The authored
            // manual oXTitle portal takes its separate Title path instead.
            if s.completed_level == 0 && game.flags.contains("tutorial") {
                // Source creates the Cape before scrClearGlobals. Punishment
                // and kiss actors are considered afterward, using reset globals.
                if game.player.has("Cape") {
                    spawn(game, s, "oCape", Vec2::default());
                }
                game.clear_run_globals();
                game.flags.remove("tutorial");
                game.flags.remove("first_time");
                game.flags.insert("onboarding_consumed".into());
                game.data.insert("next_level".into(), 1.);
                s.source_time_ms = 0;
                s.level_time_ms = 0;
                s.level_money = 0;
                s.pickup_item.clear();
                // init_actor ran before this source Create boundary. Its Draw
                // cache must observe the same cleared global pickupItem.
                for actor in &mut game.world.entities {
                    if let Some(item) = actor.text.get_mut("pickup_item") {
                        item.clear();
                    }
                }
            }
            s.draw_loot = -2;
            s.money_count = 0;
            s.hurry_up = false;
            s.draw_pos = Vec2::new(100., 83.);
            s.alarms[0] = 10;
            s.alarms[1] = 30;
            if game
                .data
                .get("pending_damsel_kisses")
                .copied()
                .unwrap_or(0.)
                > 0.
                || game.flags.contains("damsel_rescued")
            {
                spawn(game, s, "oDamselKiss", Vec2::new(184., 184.));
            }
            add_carry_ornaments(game, s);
            transition::setup_tunnel(game, s, room);
        }
        _ => {}
    }
    s.previous_fade_level = s.fade_level;
}
pub(super) fn set_menu(game: &mut Game, visible: bool) {
    for e in &mut game.world.entities {
        if crate::catalog::is_a(&e.object, "oMenu") {
            e.data.insert("visible".into(), f64::from(visible));
        }
    }
}

//! Closed runtime Create bodies not owned by the room-stamp constructor.
//! Historical generation and replay births retain their existing handlers.
use crate::{Game, GenerationRevision, Vec2};

pub(super) fn create(game: &mut Game, id: u64) -> bool {
    if game.generation_revision != GenerationRevision::SourceClassicV2 {
        return false;
    }
    let city = game.has_city_of_gold_flag() || game.world.name == "City of Gold";
    let cemetery = super::in_cemetery(game);
    let Some(entity) = game.world.entity_mut(id) else {
        return false;
    };
    if !matches!(
        entity.object.as_str(),
        "oMoai"
            | "oMoai2"
            | "oMoai3"
            | "oMoaiInside"
            | "oIceBlock"
            | "oIce"
            | "oTreeBranch"
            | "oFrozenCaveman"
    ) {
        return false;
    }
    if entity.value("runtime_terrain_create_initialized") != 0.0 {
        return true;
    }
    if matches!(entity.object.as_str(), "oTreeBranch" | "oFrozenCaveman") {
        entity.data.insert("blinkToggle".into(), 0.0);
        entity.text.insert("type".into(), String::new());
    } else {
        super::initialize_solid(entity, "None");
    }
    entity
        .data
        .insert("runtime_terrain_create_initialized".into(), 1.0);
    match entity.object.as_str() {
        "oMoai" | "oMoai2" | "oMoai3" | "oMoaiInside" => {
            entity.data.insert("invincible".into(), 1.0);
        }
        "oIceBlock" => {
            // Solid -> MoveableSolid -> IceBlock, including the script bounds.
            entity.vel = Vec2::default();
            entity.data.insert("push_gravity".into(), 0.6);
            entity.set_movement_bounds([0.0, 0.0, 16.0, 16.0]);
            if city {
                entity.set_sprite("sGoldBlock");
            }
        }
        "oTreeBranch" if cemetery => entity.set_sprite("sTreeBranchDeadR"),
        "oIce" if game.rng.range(80) == 0 => {
            // The nested Create must see an initialized Ice parent.
            let origin = entity.pos;
            game.spawn("oFrozenCaveman", origin);
        }
        _ => {}
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Area, RulesPreset, World};

    #[test]
    fn completed_ice_create_is_not_replayed_and_preserves_caller_fields() {
        let mut game = Game::shell(13, RulesPreset::Classic);
        game.world = World::new(20, 16, Area::Ice, 9);
        let id = game.spawn("oIce", Vec2::new(80.0, 80.0));
        let before = game.rng.clone();
        let count = game.world.entities.len();
        game.world
            .entity_mut(id)
            .unwrap()
            .data
            .insert("shopWall".into(), 1.0);
        super::super::create_instance(&mut game, id);
        assert_eq!(game.world.entity(id).unwrap().value("shopWall"), 1.0);
        assert_eq!(game.world.entities.len(), count);
        assert_eq!(game.rng.clone().next_u64(), before.clone().next_u64());
    }
}

use crate::{Entity, Player, Vec2, World};

macro_rules! frame {
    ($($field:ident),+ $(,)?) => {
        $crate::InputFrame { $($field: true,)+ ..Default::default() }
    };
}

impl World {
    pub(crate) fn stored_named(&self, name: &str) -> impl DoubleEndedIterator<Item = &Entity> {
        self.entities
            .iter()
            .filter(move |actor| actor.object == name)
    }

    pub(crate) fn live_named(&self, name: &str) -> impl DoubleEndedIterator<Item = &Entity> {
        self.stored_named(name).filter(|actor| actor.alive)
    }

    pub(crate) fn has_stored(&self, name: &str) -> bool {
        self.stored_named(name).next().is_some()
    }

    pub(crate) fn has_live(&self, name: &str) -> bool {
        self.live_named(name).next().is_some()
    }

    pub(crate) fn tile_row(
        &mut self,
        columns: impl IntoIterator<Item = usize>,
        y: usize,
        tile: &str,
    ) {
        for x in columns {
            self.set_tile(x, y, tile);
        }
    }
}

impl Player {
    pub(crate) fn place_at(&mut self, position: Vec2) {
        self.pos = position;
        self.previous_pos = self.pos;
    }
}

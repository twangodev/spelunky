use crate::{Player, Vec2, World};

macro_rules! frame {
    ($($field:ident),+ $(,)?) => {
        $crate::InputFrame { $($field: true,)+ ..Default::default() }
    };
}

impl World {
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

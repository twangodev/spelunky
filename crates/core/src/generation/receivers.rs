use crate::{Vec2, World, catalog};

#[derive(Clone, Copy, Eq, PartialEq)]
pub(super) enum Instance {
    Tile(usize),
    Entity(u64),
}

#[derive(Clone, Copy)]
pub(super) struct Receiver {
    pub instance: Instance,
    pub serial: u64,
    pub origin: Vec2,
}

#[derive(Clone, Copy)]
pub(super) enum Selection<'a> {
    Exact(&'a str),
    Family(&'a str),
}

impl Selection<'_> {
    fn matches(self, object: &str) -> bool {
        match self {
            Self::Exact(expected) => object == expected,
            Self::Family(family) => catalog::is_a(object, family),
        }
    }
}

#[derive(Clone, Copy)]
pub(super) enum Activity {
    All,
    Active,
}

impl Activity {
    pub(super) fn includes(self, active: bool) -> bool {
        matches!(self, Self::All) || active
    }
}

impl Receiver {
    pub fn is_live(self, world: &World, selection: Selection<'_>, activity: Activity) -> bool {
        self.live_origin(world, selection, activity).is_some()
    }

    pub fn live_origin(
        self,
        world: &World,
        selection: Selection<'_>,
        activity: Activity,
    ) -> Option<Vec2> {
        match self.instance {
            Instance::Tile(index) => world
                .tiles
                .get(index)
                .filter(|tile| {
                    tile.creation_serial == self.serial
                        && selection.matches(&tile.object)
                        && activity.includes(tile.engine_active)
                })
                .map(|_| self.origin),
            Instance::Entity(id) => world
                .entity(id)
                .filter(|entity| {
                    entity.creation_serial == self.serial
                        && selection.matches(&entity.object)
                        && activity.includes(entity.engine_active)
                })
                .map(|entity| entity.pos),
        }
    }
}

pub(super) fn collect(
    world: &World,
    selection: Selection<'_>,
    activity: Activity,
) -> Vec<Receiver> {
    let mut receivers = collect_in_storage_order(world, selection, activity);
    // Family births span both storage forms. Preserve the original tiles-first
    // order for equal serials; this snapshot does not model mutable with-lists.
    receivers.sort_by_key(|receiver| receiver.serial);
    receivers
}

pub(super) fn collect_in_storage_order(
    world: &World,
    selection: Selection<'_>,
    activity: Activity,
) -> Vec<Receiver> {
    world
        .tiles
        .iter()
        .enumerate()
        .filter(|(_, tile)| {
            selection.matches(&tile.object) && activity.includes(tile.engine_active)
        })
        .map(|(index, tile)| Receiver {
            instance: Instance::Tile(index),
            serial: tile.creation_serial,
            origin: Vec2::new(
                (index % world.width) as f64 * 16.0,
                (index / world.width) as f64 * 16.0,
            ),
        })
        .chain(world.entities.iter().filter_map(|entity| {
            (entity.alive
                && selection.matches(&entity.object)
                && activity.includes(entity.engine_active))
            .then_some(Receiver {
                instance: Instance::Entity(entity.id),
                serial: entity.creation_serial,
                origin: entity.pos,
            })
        }))
        .collect()
}

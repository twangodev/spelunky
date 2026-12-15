use crate::{Entity, Vec2, World, catalog};

#[derive(Clone, Copy, Eq, PartialEq)]
pub(super) enum Instance {
    Tile(usize),
    Entity(u64),
}

impl Instance {
    pub(super) fn object(self, world: &World) -> &str {
        match self {
            Self::Tile(index) => &world.tiles[index].object,
            Self::Entity(id) => &world.entity(id).unwrap().object,
        }
    }

    pub(super) fn origin(self, world: &World) -> Vec2 {
        match self {
            Self::Tile(index) => world.tile_origin(index),
            Self::Entity(id) => world.entity(id).unwrap().pos,
        }
    }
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
    pub(super) fn visit_active(
        self,
        world: &mut World,
        mut visit: impl FnMut(&mut World, Receiver, Vec2),
    ) {
        for receiver in collect(world, self, Activity::Active) {
            if let Some(live_origin) = receiver.live_origin(world, self, Activity::Active) {
                visit(world, receiver, live_origin);
            }
        }
    }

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
    /// Take the parent's state before a replacement runs its own Create.
    /// Tile metadata carries the variables, while the grid owns the birth.
    pub(super) fn capture_parent(self, world: &World) -> (Entity, Option<&Entity>) {
        match self.instance {
            Instance::Tile(index) => {
                let mut parent = Entity::new(0, &world.tiles[index].object, self.origin);
                parent.creation_serial = self.serial;
                let metadata = world.terrain_metadata_at_center(self.origin.offset(8.0, 8.0));
                if let Some(metadata) = metadata {
                    parent.data = metadata.data.clone();
                    parent.text = metadata.text.clone();
                }
                (parent, metadata)
            }
            Instance::Entity(id) => (world.entity(id).unwrap().clone(), None),
        }
    }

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

/// The source Destroy callback decides whether this removal requests checkWater.
pub(super) fn clear_tile_without_fluid_check(world: &mut World, index: usize) {
    let dirty = world.fluid_dirty;
    world.set_tile(index % world.width, index / world.width, "");
    world.fluid_dirty = dirty;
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
            origin: world.tile_origin(index),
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

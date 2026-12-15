//! Immutable class families and Collision selections from the Classic exports.
use super::objects::CreateDefaults;
use std::sync::OnceLock;

pub(super) struct Class {
    pub(super) ancestors: &'static [&'static str],
    create: CreateDefaults,
    id: i32,
    receiver: usize,
    target: usize,
}

include!(concat!(env!("OUT_DIR"), "/classes.rs"));

pub(super) fn class(name: &str) -> Option<&'static Class> {
    Some(&CLASSES[class_index(name)?])
}

pub(crate) fn class_resource_id(name: &str) -> Option<i32> {
    Some(class(name)?.id)
}

pub(crate) fn resource_order_key(name: &str) -> i32 {
    class_resource_id(name).unwrap_or(i32::MAX)
}

pub(crate) fn create_defaults(name: &str) -> CreateDefaults {
    class(name).map(|c| c.create).unwrap_or_default()
}

fn event(receiver: &Class, target: &Class) -> u8 {
    GRID[receiver.receiver * TARGET_GROUPS + target.target]
}

pub(crate) fn selected_collision(
    receiver: &str,
    target: &str,
) -> Option<(&'static str, &'static str)> {
    let index = event(class(receiver)?, class(target)?).checked_sub(1)?;
    Some(EVENTS[usize::from(index)])
}

pub(crate) fn collision_pairs() -> &'static [(i32, i32)] {
    static PAIRS: OnceLock<Vec<(i32, i32)>> = OnceLock::new();
    PAIRS.get_or_init(|| {
        let mut pairs = Vec::new();
        for (index, a) in CLASSES.iter().enumerate() {
            for b in &CLASSES[index..] {
                if event(a, b) != 0 || event(b, a) != 0 {
                    pairs.push((a.id, b.id));
                }
            }
        }
        pairs
    })
}

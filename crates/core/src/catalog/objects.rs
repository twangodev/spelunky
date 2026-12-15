use serde::Deserialize;
use std::collections::BTreeMap;

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, Deserialize)]
pub struct ObjectDef {
    pub name: String,
    pub id: i32,
    pub sprite: String,
    pub parent: String,
    /// Original GameMaker property; this is not the gameplay collision group.
    pub solid: bool,
    pub visible: bool,
    pub depth: i32,
    pub persistent: bool,
    pub mask: String,
}

#[derive(Debug, Default, Clone, Copy, Deserialize)]
pub(crate) struct CreateDefaults<T = &'static str> {
    pub(crate) active: bool,
    pub(crate) drawn_sprite: bool,
    pub(crate) solid: bool,
    pub(crate) item_type: Option<T>,
    pub(crate) price: u32,
    pub(crate) description: Option<T>,
}

/// The source walk follows lookup keys and caps visits at the size of the catalog,
/// even when a malformed parent chain cycles.
pub(super) fn object_lineage<'a>(
    objects: &'a BTreeMap<String, ObjectDef>,
    mut key: &'a str,
) -> impl Iterator<Item = (&'a str, &'a ObjectDef)> {
    (0..objects.len()).map_while(move |_| {
        let def = objects.get(key)?;
        let entry = (key, def);
        key = &def.parent;
        Some(entry)
    })
}

// Shared by the build script that materializes the families and its fixture tests.
#[allow(dead_code)]
pub(super) fn ancestor_names<'a>(
    objects: &'a BTreeMap<String, ObjectDef>,
    name: &'a str,
) -> Vec<&'a str> {
    object_lineage(objects, name)
        .map(|(_, object)| object.name.as_str())
        .collect()
}

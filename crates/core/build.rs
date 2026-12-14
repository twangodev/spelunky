//! Index the two Classic source exports once when building the core.
#[allow(dead_code)] // The runtime uses the remaining object defaults.
#[path = "src/catalog/objects.rs"]
mod objects;

use objects::{ObjectDef, ancestor_names, object_lineage};
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;
use std::{env, fs, path::PathBuf};

#[derive(Deserialize)]
struct Catalog {
    objects: BTreeMap<String, ObjectDef>,
}

#[derive(Deserialize)]
struct Collisions {
    events: Vec<Declaration>,
}

#[derive(Deserialize)]
struct Declaration {
    owner: String,
    owner_id: i32,
    target: String,
    target_id: i32,
    action_count: usize,
}

fn main() {
    const CATALOG: &str = "../../assets/catalog.json";
    const COLLISIONS: &str = "../../assets/collision-events.json";
    for path in [CATALOG, COLLISIONS, "src/catalog/objects.rs", "build.rs"] {
        println!("cargo:rerun-if-changed={path}");
    }
    let Catalog { objects } = serde_json::from_slice(&fs::read(CATALOG).unwrap()).unwrap();
    let Collisions { events } = serde_json::from_slice(&fs::read(COLLISIONS).unwrap()).unwrap();
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    fs::write(out.join("classes.rs"), class_index(&objects, &events)).unwrap();
    fs::write(out.join("canonical_classes.rs"), ledger_classes(&objects)).unwrap();
}

fn ledger_classes(objects: &BTreeMap<String, ObjectDef>) -> String {
    let mut classes = vec![String::from("None"); 944];
    for object in objects.values() {
        let slot = &mut classes[usize::try_from(object.id).expect("nonnegative resource ID")];
        assert_eq!(slot, "None", "duplicate Classic resource ID {}", object.id);
        let parent = if object.parent.is_empty() {
            -100 // Original object header's no-parent resource value.
        } else {
            objects[&object.parent].id
        };
        *slot = format!(
            "Some(ClassDef {{ name: {:?}, parent: {parent}, persistent: {} }})",
            object.name, object.persistent
        );
    }
    format!("[{}]", classes.join(",\n"))
}

fn class_index(objects: &BTreeMap<String, ObjectDef>, events: &[Declaration]) -> String {
    let mut declarations = Vec::new();
    let mut local = BTreeMap::new();
    for event in events.iter().filter(|event| event.action_count > 0) {
        let owner = &objects[&event.owner];
        let target = &objects[&event.target];
        assert_eq!((owner.id, target.id), (event.owner_id, event.target_id));
        let pair = (owner.name.as_str(), target.name.as_str());
        declarations.push(pair);
        // Zero means no applicable event.
        let index = u8::try_from(declarations.len()).expect("Classic declaration must fit a byte");
        assert!(local.insert(pair, index).is_none(), "duplicate {pair:?}");
    }

    // Only classes declaring an event on this axis can change the answer.
    // Map every descendant to its nearest such ancestor. The empty group
    // contains classes with no participating ancestor.
    let receivers = groups(declarations.iter().map(|&(owner, _)| owner));
    let targets = groups(declarations.iter().map(|&(_, target)| target));
    let index_of = |groups: &[&str], name: &str| {
        object_lineage(objects, name)
            .find_map(|(key, _)| groups.binary_search(&key).ok())
            .unwrap_or(0)
    };
    let mut grid = Vec::new();
    for &receiver in &receivers {
        for &target in &targets {
            let event = object_lineage(objects, target).find_map(|(other, _)| {
                object_lineage(objects, receiver).find_map(|(this, _)| local.get(&(this, other)))
            });
            grid.push(event.copied().unwrap_or(0));
        }
    }
    let mut out = format!(
        "const EVENTS: &[(&str, &str)] = &{declarations:?};\n\
         const TARGET_GROUPS: usize = {};\n\
         const GRID: &[u8] = &{grid:?};\n",
        targets.len()
    );
    // The runner iterates resource pairs in ascending original ID order.
    let mut by_id: Vec<_> = objects.iter().collect();
    by_id.sort_by_key(|(_, object)| object.id);
    out.push_str("const CLASSES: &[Class] = &[\n");
    for (key, object) in &by_id {
        let ancestors = ancestor_names(objects, key);
        let receiver = index_of(&receivers, &object.name);
        let target = index_of(&targets, &object.name);
        writeln!(out, "Class {{ id: {}, ancestors: &{ancestors:?}, receiver: {receiver}, target: {target} }},", object.id).unwrap();
    }
    out.push_str("];\nfn class_index(name: &str) -> Option<usize> { Some(match name {\n");
    for (index, (key, _)) in by_id.iter().enumerate() {
        writeln!(out, "{key:?} => {index},").unwrap();
    }
    out.push_str("_ => return None, }) }\n");
    out
}

fn groups<'a>(names: impl Iterator<Item = &'a str>) -> Vec<&'a str> {
    std::iter::once("")
        .chain(names)
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect()
}

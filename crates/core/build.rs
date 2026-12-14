//! Index the Classic source exports once when building the core.
#[path = "src/atlas_metadata/records.rs"]
mod atlas;
#[allow(dead_code)] // Create defaults are emitted as Rust literals.
#[path = "src/catalog/objects.rs"]
mod objects;
#[allow(dead_code)] // The runtime consumes the generated room records.
#[path = "src/room_data.rs"]
mod room_data;
#[path = "src/generation/templates.rs"]
mod templates;

use objects::{CreateDefaults, ObjectDef, ancestor_names, object_lineage};
use room_data::{AuthoredInstance, RoomTile};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;
use std::{
    env, fs,
    path::{Path, PathBuf},
};
use templates::{Archive, Obstacle, ObstacleRoll, RoomTemplate, Script};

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

fn read_export<T: DeserializeOwned>(name: &str) -> T {
    let path = format!("../../assets/{name}.json");
    println!("cargo:rerun-if-changed={path}");
    let bytes = fs::read(&path).unwrap_or_else(|error| panic!("{path}: {error}"));
    serde_json::from_slice(&bytes).unwrap_or_else(|error| panic!("{path}: {error}"))
}

fn write_records(path: PathBuf, records: &impl Serialize) {
    fs::write(path, postcard::to_allocvec(records).unwrap()).unwrap();
}

fn main() {
    for path in [
        "src/atlas_metadata/records.rs",
        "src/catalog/objects.rs",
        "src/generation/templates.rs",
        "src/room_data.rs",
        "build.rs",
    ] {
        println!("cargo:rerun-if-changed={path}");
    }
    let Catalog { objects } = read_export("catalog");
    for (key, object) in &objects {
        assert_eq!(key, &object.name, "catalog object name mismatch");
    }
    let Collisions { events } = read_export("collision-events");
    let archive = compile_templates(read_export("generation"));
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let atlas: atlas::AtlasMetadata = read_export("atlas");
    write_records(out.join("atlas.bin"), &atlas);
    write_records(out.join("generation.bin"), &archive);
    fs::write(out.join("rooms.rs"), authored_rooms(&out)).unwrap();
    write_classes(&out, &objects, &events);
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

fn write_classes(
    destination: &Path,
    objects: &BTreeMap<String, ObjectDef>,
    events: &[Declaration],
) {
    let creates: BTreeMap<String, CreateDefaults<String>> = read_export("create-events");
    assert!(
        objects.keys().eq(creates.keys()),
        "Create events must match the catalog"
    );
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
    let masks: Vec<_> = objects
        .iter()
        .filter(|(_, object)| !object.mask.is_empty())
        .map(|(name, object)| (name, &object.mask))
        .collect();
    let mut out = format!(
        "pub(super) const MASKS: &[(&str, &str)] = &{masks:?};\n\
         const EVENTS: &[(&str, &str)] = &{declarations:?};\n\
         const TARGET_GROUPS: usize = {};\n\
         const GRID: &[u8] = &{grid:?};\n",
        targets.len()
    );
    // The runner iterates resource pairs in ascending original ID order.
    let mut by_id: Vec<_> = objects.values().collect();
    by_id.sort_by_key(|object| object.id);
    out.push_str("const CLASSES: &[Class] = &[\n");
    for object in &by_id {
        let key = &object.name;
        let ancestors = ancestor_names(objects, key);
        let receiver = index_of(&receivers, key);
        let target = index_of(&targets, key);
        writeln!(out, "Class {{ id: {}, ancestors: &{ancestors:?}, receiver: {receiver}, target: {target}, create: {:?} }},", object.id, creates[key]).unwrap();
    }
    out.push_str(
        "];\npub(super) fn class_index(name: &str) -> Option<usize> { Some(match name {\n",
    );
    for (index, object) in by_id.iter().enumerate() {
        writeln!(out, "{:?} => {index},", object.name).unwrap();
    }
    out.push_str("_ => return None, }) }\n");
    write_records(destination.join("objects.bin"), &by_id);
    fs::write(destination.join("classes.rs"), out).unwrap();
}

fn groups<'a>(names: impl Iterator<Item = &'a str>) -> Vec<&'a str> {
    std::iter::once("")
        .chain(names)
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect()
}

#[derive(Deserialize)]
struct Room {
    width: usize,
    height: usize,
    instances: Vec<AuthoredInstance<String>>,
    #[serde(default)]
    tiles: Vec<RoomTile<String>>,
}
#[derive(Deserialize)]
struct Rooms {
    rooms: BTreeMap<String, Room>,
    #[serde(default)]
    special: BTreeMap<String, Room>,
}

fn authored_rooms(dir: &Path) -> String {
    let mut out = String::new();
    for (function, file) in [("authored_room", "hub"), ("cinematic_room", "cinematics")] {
        let Rooms { rooms, special } = read_export(file);
        if file == "hub" {
            fs::write(dir.join("special_rooms.rs"), special_rooms(&special)).unwrap();
        }
        writeln!(
            out,
            "pub(crate) fn {function}(name:&str) -> Room {{ match name {{"
        )
        .unwrap();
        for (
            name,
            Room {
                width,
                height,
                instances,
                tiles,
            },
        ) in rooms
        {
            writeln!(out, "{name:?} => Room {{ width:{width}, height:{height}, instances:&{instances:?}, tiles:&{tiles:?} }},").unwrap();
        }
        out.push_str(r#"_ => panic!("unknown room {name}"), } }"#);
    }
    out
}

// Only the tutorial grid is row-major. Create callbacks run in XML order.
fn special_rooms(special: &BTreeMap<String, Room>) -> String {
    let mut tiles = BTreeMap::new();
    let mut bricks = Vec::new();
    let mut actors = Vec::new();
    let tutorial = &special["rTutorial"];
    let columns = tutorial.width.div_ceil(16);
    for actor in &tutorial.instances {
        let object = actor.object.as_str();
        match object {
            "oGame" | "oLevel" | "oPlayer1" => {}
            "oBrick" | "oHardBlock" | "oLadderOrange" | "oLadderTop" => {
                let index = (actor.y as usize / 16) * columns + actor.x as usize / 16;
                assert!(tiles.insert(index, object).is_none());
                if object == "oBrick" {
                    bricks.push(index);
                }
            }
            _ => actors.push((object, actor.x, actor.y)),
        }
    }
    let tiles: Vec<_> = tiles.into_iter().collect();
    let mut lava = Vec::new();
    let mut temples = Vec::new();
    let mut rooms = Vec::new();
    for actor in &special["rOlmec"].instances {
        let (x, y) = (actor.x as usize / 16, actor.y as usize / 16);
        match actor.object.as_str() {
            "oTemple" => temples.push((y - 35) * 40 + x - 1),
            "oLava" => lava.push((y - 48) * 40 + x - 1),
            "oRoom" => rooms.push((if y == 37 { 3 } else { (y - 1) / 8 }, (x - 1) / 10)),
            _ => {}
        }
    }
    format!(
        "
        pub(super) const BOSS_TEMPLE_CREATE_ORDER: [u8; 80] = {temples:?};
        pub(super) const BOSS_LAVA_CREATE_ORDER: [u8; 240] = {lava:?};
        pub(super) const BOSS_ROOM_ORDER: [(usize, usize); 16] = {rooms:?};
        const TUTORIAL_TILES: &[(usize, &str)] = &{tiles:?};
        const TUTORIAL_BRICK_CREATE_ORDER: [u16; 246] = {bricks:?};
        const TUTORIAL_ENTITIES: &[(&str, f64, f64)] = &{actors:?};
    "
    )
}

#[derive(Deserialize)]
struct TemplateSource {
    scripts: BTreeMap<String, ScriptSource>,
}

#[derive(Deserialize)]
struct ScriptSource {
    records: Vec<Literal>,
}

#[derive(Deserialize)]
struct Literal {
    variable: String,
    kind: String,
    #[serde(default)]
    case: u32,
    context: Vec<String>,
    value: String,
}

fn compile_templates(original: TemplateSource) -> Archive {
    let mut archive = Archive::default();
    for (name, script) in original.scripts {
        let mut program = Script::default();
        for record in script.records {
            assert!(record.value.is_ascii());
            if record.variable == "strTemp" {
                assert_eq!(record.value.len(), 80);
                program
                    .rooms
                    .entry(record.kind)
                    .or_default()
                    .push(RoomTemplate {
                        case: record.case,
                        value: record.value,
                        rightmost_shop: record.context.iter().any(|c| c.contains("x == 496")),
                    });
                continue;
            }
            if record.kind == "obstacle_default" {
                continue;
            }
            let marker: char = record
                .kind
                .strip_prefix("obstacle_")
                .unwrap()
                .parse()
                .unwrap();
            let obstacle = program.obstacles.entry(marker).or_insert_with(|| {
                // Olmec's air switch includes two intentionally empty cases.
                let bound = record
                    .context
                    .iter()
                    .find_map(|s| s.strip_prefix("switch(rand(1,"))
                    .map(|s| s.split_once(')').unwrap().0.parse().unwrap())
                    .unwrap_or(0);
                Obstacle {
                    width: record.value.len(),
                    height: if marker == 'V' { 4 } else { 3 },
                    roll: ObstacleRoll::Switch(bound),
                    rows: BTreeMap::new(),
                }
            });
            if marker == '5' && record.case == 100 {
                obstacle.roll = ObstacleRoll::SpecialGround;
            }
            if let ObstacleRoll::Switch(bound) = &mut obstacle.roll {
                *bound = (*bound).max(record.case);
            }
            assert_eq!(record.value.len(), obstacle.width);
            let rows = obstacle.rows.entry(record.case).or_default();
            assert_eq!(record.variable, format!("strObs{}", rows.len() + 1));
            rows.push(record.value);
        }
        for obstacle in program.obstacles.values() {
            assert!((1..=5).contains(&obstacle.width));
            assert!(
                obstacle
                    .rows
                    .values()
                    .all(|rows| rows.len() == obstacle.height)
            );
        }
        archive.scripts.insert(name, program);
    }
    archive
}

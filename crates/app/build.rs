use serde::Deserialize;
use std::{collections::BTreeMap, env, fmt::Write, fs, path::PathBuf};

#[derive(Deserialize)]
struct AudioManifest {
    sounds: BTreeMap<String, Sound>,
}

#[derive(Deserialize)]
struct Sound {
    path: String,
}

fn main() {
    const MANIFEST: &str = "../../assets/audio.json";
    println!("cargo:rerun-if-changed={MANIFEST}");
    let manifest: AudioManifest = serde_json::from_slice(&fs::read(MANIFEST).unwrap()).unwrap();
    let mut table = String::from("&[\n");
    for (name, Sound { path }) in manifest.sounds {
        let kind = match path.rsplit('.').next() {
            Some("ogg") => "Music",
            Some("wav") => "Effect",
            _ => panic!("unsupported audio asset {path}"),
        };
        writeln!(
            table,
            r#"AudioAsset {{
                name: {name:?},
                kind: AssetKind::{kind},
                bytes: include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/", {path:?})),
            }},"#
        ).unwrap();
    }
    table.push(']');
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    fs::write(out.join("audio_assets.rs"), table).unwrap();
}

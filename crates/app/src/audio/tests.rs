use super::{
    assets::*,
    deferred::*,
    mix::{pan, volume},
};
#[test]
fn classic_music_assets_skip_web_pcm_decoding() {
    for name in spelunky_core::music::RESOURCES {
        let asset = asset(name).unwrap_or_else(|| panic!("missing {name}"));
        assert!(asset.kind == AssetKind::Music, "{name} should stream");
        assert!(!asset.bytes.is_empty());
    }
    assert!(
        asset("jump").unwrap().kind == AssetKind::Effect,
        "WAV effects still use decoded buffers"
    );
}

#[test]
fn original_sound_and_music_aliases_resolve_to_embedded_assets() {
    let source =
        include_str!("../../../../references/classic-1.1/Objects/oMusic.events/Create.xml");
    let effects: std::collections::HashSet<_> = effect_assets().map(|asset| asset.name).collect();
    let mut count = 0;
    let mut source_effects = std::collections::HashSet::new();
    for line in source
        .lines()
        .filter(|line| line.contains("= SS_LoadSound("))
    {
        let alias = line.split('=').next().unwrap().trim();
        let filename = line
            .split('"')
            .nth(1)
            .unwrap()
            .split('/')
            .next_back()
            .unwrap();
        let asset = asset(alias).unwrap_or_else(|| panic!("missing {alias}"));
        assert_eq!(asset.name, filename.split('.').next().unwrap());
        assert!(!asset.bytes.is_empty());
        if filename.ends_with(".ogg") {
            assert!(
                line.trim_end().ends_with(", 1);"),
                "{alias} must use Classic stream mode"
            );
            assert!(
                asset.kind == AssetKind::Music,
                "{alias} must skip whole-file PCM decoding"
            );
        }
        if line.trim_end().ends_with(", 0);") {
            source_effects.insert(asset.name);
        }
        count += 1;
    }
    assert!(
        source_effects.is_subset(&effects),
        "all Classic nonstreamed sounds must be in the startup preload set"
    );
    assert!(count >= 60);
    assert!(asset("global.musJump.ogg").unwrap().kind == AssetKind::Effect);
    assert!(asset("global.sndTitle.wav").unwrap().kind == AssetKind::Music);
    assert!(asset("unknown").is_none());
}

#[test]
fn effect_preload_waits_for_every_effect_but_not_music() {
    let effect_names: Vec<_> = effect_assets().map(|asset| asset.name).collect();
    assert!(!effect_names.is_empty());

    let terminal: std::collections::HashSet<_> = effect_names
        .iter()
        .copied()
        .take(effect_names.len() - 1)
        .collect();
    assert!(!effect_assets_ready(|name| terminal.contains(name)));

    let terminal: std::collections::HashSet<_> = effect_names.into_iter().collect();
    assert!(effect_assets_ready(|name| terminal.contains(name)));
}

#[test]
fn failed_decodes_are_terminal_and_unavailable_contexts_fail_open() {
    let effect_names: Vec<_> = effect_assets().map(|asset| asset.name).collect();
    let failed = *effect_names.last().expect("embedded effects");
    let decoded: std::collections::HashSet<_> = effect_names
        .iter()
        .copied()
        .filter(|name| *name != failed)
        .collect();
    assert!(effect_preload_ready(true, true, |name| {
        decoded.contains(name) || name == failed
    }));
    assert!(effect_preload_ready(true, false, |_| false));

    let recovered_requirement = require_effect_preload_if_available(false, true);
    assert!(recovered_requirement);
    assert!(
        !effect_preload_ready(recovered_requirement, true, |_| false),
        "successful context recovery must wait for its first decode batch"
    );
    assert!(!require_effect_preload_if_available(false, false));
}
#[test]
fn sanitizes_public_volume_and_pan_values() {
    assert_eq!(volume(f32::NAN), 0.0);
    assert_eq!(volume(9.0), 1.0);
    assert_eq!(pan(f32::INFINITY), 0.0);
    assert_eq!(pan(-9.0), -1.0);
}
#[cfg(not(target_arch = "wasm32"))]
#[test]
fn native_decoder_accepts_every_original_asset() {
    for asset in ASSETS {
        let mut source = rodio::Decoder::try_from(std::io::Cursor::new(asset.bytes))
            .unwrap_or_else(|error| panic!("{}: {error}", asset.name));
        assert!(source.next().is_some(), "empty {}", asset.name);
    }
}

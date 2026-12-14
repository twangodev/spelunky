//! Embedded Classic resources and their source aliases.

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum AssetKind {
    Effect,
    Music,
}

pub(super) struct AudioAsset {
    pub(super) name: &'static str,
    pub(super) bytes: &'static [u8],
    pub(super) kind: AssetKind,
}

pub(super) static ASSETS: &[AudioAsset] = include!(concat!(env!("OUT_DIR"), "/audio_assets.rs"));

pub(super) fn asset(name: &str) -> Option<&'static AudioAsset> {
    let name = name.strip_prefix("global.").unwrap_or(name);
    let name = name
        .strip_prefix("snd")
        .or_else(|| name.strip_prefix("mus"))
        .unwrap_or(name);
    let name = name
        .strip_suffix(".wav")
        .or_else(|| name.strip_suffix(".ogg"))
        .unwrap_or(name);
    ASSETS
        .iter()
        .find(|asset| asset.name.eq_ignore_ascii_case(name))
}

pub(super) fn effect_assets() -> impl Iterator<Item = &'static AudioAsset> {
    ASSETS
        .iter()
        .filter(|asset| asset.kind == AssetKind::Effect)
}

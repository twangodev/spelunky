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

macro_rules! embed_audio {
    (@kind wav) => { AssetKind::Effect };
    (@kind ogg) => { AssetKind::Music };
    ($($stem:ident.$extension:ident),* $(,)?) => {
        &[$(AudioAsset {
            name: stringify!($stem),
            bytes: include_bytes!(concat!(
                "../../../../assets/audio/",
                stringify!($stem),
                ".",
                stringify!($extension)
            )),
            kind: embed_audio!(@kind $extension),
        }),*]
    };
}

pub(super) static ASSETS: &[AudioAsset] = embed_audio![
    alert.wav,
    alien.wav,
    arrowtrap.wav,
    bat.wav,
    bigjump.wav,
    blink1.wav,
    blink2.wav,
    boing.wav,
    bombready.wav,
    boss.ogg,
    bowpull.wav,
    break.wav,
    cave.ogg,
    cavemandie.wav,
    chestopen.wav,
    click.wav,
    climb1.wav,
    climb2.wav,
    coin.wav,
    credits.ogg,
    crunch.wav,
    damsel.wav,
    die.wav,
    explosion.wav,
    flame.wav,
    frog.wav,
    gem.wav,
    ghost.wav,
    giantspider.wav,
    gspiderjump.wav,
    hit.wav,
    hurt.wav,
    ice.ogg,
    ignite.wav,
    jetpack.wav,
    jump.wav,
    kiss.wav,
    land.wav,
    laser.wav,
    lasercharge.wav,
    letsexplore.wav,
    lush.ogg,
    mattockbreak.wav,
    monkey.wav,
    pause.wav,
    pfall.wav,
    pickup.wav,
    psychic.wav,
    push.wav,
    shotgun.wav,
    slam.wav,
    smallexplode.wav,
    spiderjump.wav,
    splash.wav,
    steps.wav,
    teleport.wav,
    temple.ogg,
    tfall.wav,
    throw.wav,
    thud.wav,
    thump.wav,
    title.ogg,
    trap.wav,
    victory.ogg,
    whip.wav,
    yetiyell.wav,
    zombie.wav,
];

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

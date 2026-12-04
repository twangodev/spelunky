//! Run globals cleared by campaign resets and hub returns.

pub(crate) const RESET_FLAGS: &[&str] = &[
    "cityOfGold",
    "city_of_gold",
    "damsel_rescued",
    "genBlackMarket",
    "genGoldEntrance",
    "genMarketEntrance",
    "genUdjatEye",
    "ghost_exists",
    "ghost_warning",
    "goldEntrance",
    "made_black_market",
    "made_gold_entrance",
    "made_market_entrance",
    "made_moai",
    "made_udjat_eye",
    "marketEntrance",
    "murderer",
    "sacrificed_damsel",
    "shopkeepers_angry",
    "udjat_blink",
    "wanted",
];

const OTHER_RESET_COUNTERS: &[&str] = &[
    "arrows",
    "bloodLevel",
    "collect",
    "collectCounter",
    "collect_counter",
    "crapsPoint",
    "damsels",
    "favor",
    "kaliGift",
    "kaliPunish",
    "kali_gift",
    "kali_punish",
    "kills",
    "pending_damsel_kisses",
    "thiefLevel",
    "time",
    "xmoney",
    "xtime",
];

// Each row pairs a source counter with its icon in transition reveal order.
pub(crate) const TALLY_LOOT: &[(&str, &str)] = &[
    ("gold", "sGoldChunk"),
    ("emeralds", "sEmerald"),
    ("sapphires", "sSapphire"),
    ("rubies", "sRuby"),
    ("nuggets", "sGoldNugget"),
    ("goldbar", "sGoldBarDraw"),
    ("goldbars", "sGoldBarsDraw"),
    ("bigemeralds", "sEmeraldBig"),
    ("bigsapphires", "sSapphireBig"),
    ("bigrubies", "sRubyBig"),
    ("diamonds", "sDiamond"),
    ("xdamsels", "sDamselLeft"),
    ("scarabs", "sScarabDisp"),
    ("idols", "sGoldIdolIco"),
    ("skulls", "sCrystalSkullIco"),
];

pub(crate) const TALLY_KILLS: &[(&str, &str)] = &[
    ("bats", "sBatLeft"),
    ("snakes", "sSnakeLeft"),
    ("spiders", "sSpider"),
    ("deadfish", "sDeadFishLeftIco"),
    ("piranhas", "sPiranhaLeftIco"),
    ("skeletons", "sSkeletonLeft"),
    ("zombies", "sZombieLeft"),
    ("vampires", "sVampireLeft"),
    ("frogs", "sFrogLeft"),
    ("firefrogs", "sFireFrogLeft"),
    ("monkeys", "sMonkeyLeft"),
    ("mantraps", "sManTrapLeft"),
    ("yetis", "sYetiLeft"),
    ("ufos", "sUFO"),
    ("aliens", "sAlien"),
    ("alienbosses", "sAlienBossDisp"),
    ("cavemen", "sCavemanLeft"),
    ("hawkmen", "sHawkLeft"),
    ("giantspiders", "sGiantSpiderDisp"),
    ("megamouths", "sMegaMouth"),
    ("yetikings", "sYetiKingDisp"),
    ("tomblords", "sTombLordDisp"),
    ("damselsKilled", "sDamselLeftIco"),
    ("shopkeepers", "sShopLeftIco"),
];

pub(crate) fn reset_counters() -> impl Iterator<Item = &'static str> {
    let tally_counters = TALLY_LOOT.iter().chain(TALLY_KILLS).map(|&(key, _)| key);
    OTHER_RESET_COUNTERS.iter().copied().chain(tally_counters)
}

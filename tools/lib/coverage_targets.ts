export type ReviewedBehavior = {
  module: string;
  objects: string[];
  target?: { literal: string } | { symbol: string; requireObjectLiteral?: boolean };
};

export const reviewedBehaviors: ReviewedBehavior[] = [
  { module: 'crates/core/src/level.rs', objects: ['oEntrance'], target: { symbol: 'linked_entrance' } },
  { module: 'crates/core/src/enemies/jungle/aquatic.rs', objects: ['oJaws'], target: { symbol: 'jaws_animation_end' } },
  { module: 'crates/core/src/enemies/jungle/mantrap.rs', objects: ['oManTrap'], target: { symbol: 'animation_end' } },
  { module: 'crates/core/src/enemies/temple/olmec.rs', objects: ['oOlmec'], target: { symbol: 'create' } },
  { module: 'crates/core/src/enemies/temple/olmec.rs', objects: ['oHawkmanWorship'], target: { symbol: 'intro_alarm' } },
  { module: 'crates/core/src/progression/exits.rs', objects: ['oExit', 'oXMarket'] },
  { module: 'crates/core/src/progression/exits.rs', objects: ['oXGold'], target: { symbol: 'complete_exit' } },
  { module: 'crates/core/src/progression/door_unlocks.rs', objects: ['oGoldDoor'] },
  { module: 'crates/core/src/progression/door_unlocks.rs', objects: ['oFinalBoss'], target: { symbol: 'final_boss_step' } },
  { module: 'crates/core/src/progression/tunnels.rs', objects: ['oTunnelMan'] },
  { module: 'crates/core/src/progression/revival.rs', objects: ['oMoaiInside'] },
  { module: 'crates/core/src/items.rs', objects: ['oWhip', 'oWhipPre'], target: { symbol: 'step_instance', requireObjectLiteral: true } },
  { module: 'crates/core/src/world_events/messages.rs', objects: ['oMsgSign'], target: { symbol: 'sign' } },
  { module: 'crates/app/src/scene.rs', objects: ['oHintHand'] },
  { module: 'crates/app/src/scene/lighting.rs', objects: ['oLamp', 'oLampRed', 'oTikiTorch'] },
  { module: 'crates/core/src/generation/terrain.rs', objects: ['oGold'], target: { literal: 'gold_chunks' } },
  { module: 'crates/core/src/generation/terrain.rs', objects: ['oGoldBig'], target: { literal: 'gold_nuggets' } },
  { module: 'crates/core/src/generation/terrain.rs', objects: ['oFrozenCaveman'], target: { literal: 'frozen_caveman' } },
  { module: 'crates/core/src/generation.rs', objects: ['oBricks'], target: { symbol: 'setup_authored_walls' } },
  { module: 'crates/core/src/traps/curses.rs', objects: ['oBall', 'oBall2'], target: { symbol: 'step_instance' } },
  { module: 'crates/core/src/traps/curses.rs', objects: ['oChain', 'oChain2'], target: { symbol: 'chain_step' } },
  { module: 'crates/core/src/traps.rs', objects: ['oGiantTikiHead'], target: { symbol: 'alarm' } },
  { module: 'crates/core/src/hub/challenges/moon.rs', objects: ['oBatTarget'], target: { symbol: 'bat_target_step' } },
  { module: 'crates/core/src/hub/challenges/moon.rs', objects: ['oTarget'], target: { symbol: 'target_step' } },
  { module: 'crates/core/src/hub/challenges/moon.rs', objects: ['oBasket', 'oRim', 'oRimDeflect'], target: { symbol: 'basketball', requireObjectLiteral: true } },
  { module: 'crates/core/src/player/injury.rs', objects: ['oParachute', 'oParaUsed'], target: { literal: 'Parachute' } },
  { module: 'crates/core/src/player/injury.rs', objects: ['oCape'], target: { literal: 'Cape' } },
  { module: 'crates/core/src/player/probes.rs', objects: ['oTreeBranchTile'], target: { literal: 'oPlatform' } },
  {
    module: 'crates/core/src/items/explosives.rs',
    objects: ['oAlienShip', 'oAlienShipFloor'],
    target: { symbol: 'solid_destroy_family', requireObjectLiteral: true },
  },
];

type ReviewedCallback = {
  module: string;
  symbol: string;
  objects: string[];
  kind: 'manually_reviewed_state_adapter' | 'manually_reviewed_source_adapter' | 'generic_entity_sprite_renderer';
};

const stateAdapter = 'manually_reviewed_state_adapter';
const sourceAdapter = 'manually_reviewed_source_adapter';

export const reviewedCallbacks: ReviewedCallback[] = [
  { module: 'crates/core/src/opening/intro.rs', symbol: 'begin_intro', objects: ['oIntro'], kind: stateAdapter },
  { module: 'crates/core/src/opening/title.rs', symbol: 'begin_title', objects: ['oTitle'], kind: stateAdapter },
  { module: 'crates/core/src/opening/intro.rs', symbol: 'step_dummy', objects: ['oPDummy3'], kind: stateAdapter },
  { module: 'crates/core/src/opening/title.rs', symbol: 'step_dummy', objects: ['oPDummy4'], kind: stateAdapter },
  {
    module: 'crates/core/src/hub/portals.rs',
    symbol: 'activate_portal',
    objects: ['oXStart', 'oXScores', 'oXTutorial', 'oXTitle', 'oXEnd', 'oXShortcut5', 'oXShortcut9', 'oXShortcut13', 'oXSun', 'oXMoon', 'oXStars', 'oXChange', 'oXChange2'],
    kind: stateAdapter,
  },
  { module: 'crates/core/src/hub/scores.rs', symbol: 'scores_step', objects: ['oHighscores', 'oButtonHighscore'], kind: stateAdapter },
  { module: 'crates/core/src/hub/authored.rs', symbol: 'world', objects: ['oLevel9Sign', 'oLevel13Sign', 'oMultiTrophy'], kind: stateAdapter },
  { module: 'crates/core/src/hub/scores.rs', symbol: 'add_record_displays', objects: ['oNew', 'oTrophy'], kind: stateAdapter },
  { module: 'crates/core/src/dispatcher.rs', symbol: 'level_step', objects: ['oLevel'], kind: stateAdapter },
  { module: 'crates/core/src/hub/challenges.rs', symbol: 'challenge_alarm', objects: ['oMoonRoom', 'oSunRoom', 'oStarsRoom'], kind: stateAdapter },
  {
    module: 'crates/app/src/scene.rs',
    symbol: 'entity_sprite',
    objects: ['oBlack', 'oCaveBG2', 'oCaveBGEntrance', 'oEnd2BG', 'oEndWall', 'oLevel9Sign', 'oLevel13Sign', 'oMultiTrophy', 'oNew', 'oPalmTree', 'oPalmTreeDark', 'oShrub', 'oShrubDark', 'oTrophy'],
    kind: 'generic_entity_sprite_renderer',
  },
  { module: 'crates/app/src/scene.rs', symbol: 'background_in_view', objects: ['oBlackBG', 'oBlackFadeUp'], kind: sourceAdapter },
  { module: 'crates/core/src/ending/actors.rs', symbol: 'actor_alarm', objects: ['oBigChest'], kind: sourceAdapter },
  { module: 'crates/core/src/generation/terrain.rs', symbol: 'edge_sprite', objects: ['oCaveUp'], kind: sourceAdapter },
];

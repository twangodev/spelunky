#!/usr/bin/env bun
/** Conservative static object coverage; handler evidence does not establish parity. */
import { readFileSync, writeFileSync, existsSync, statSync } from 'node:fs';
import { dirname, resolve, relative, basename, join, sep } from 'node:path';
import { fileURLToPath } from 'node:url';
import assert from 'node:assert/strict';
import { parseArgs } from 'node:util';

const root = resolve(dirname(fileURLToPath(import.meta.url)), '..');
const blank = (text: string) => text.replace(/[^\n]/g, ' ');

export function lexicalShadow(text: string, hideLiterals = true): string {
  const { code, syntax } = lexicalViews(text);
  return hideLiterals ? syntax : code;
}

function lexicalViews(text: string) {
  const syntax = text.split('');
  const code = syntax.slice();
  const rawString = /(?:br|r)(#*)"/y;
  const character = /'(?:\\.|[^'\\\n])'/y;
  let cursor = 0;
  while (cursor < text.length) {
    const start = cursor;
    let comment = false;
    if (text.startsWith('//', cursor)) {
      comment = true;
      const newline = text.indexOf('\n', cursor);
      cursor = newline < 0 ? text.length : newline;
    } else if (text.startsWith('/*', cursor)) {
      comment = true;
      let depth = 1;
      cursor += 2;
      while (cursor < text.length && depth) {
        if (text.startsWith('/*', cursor)) {
          depth++;
          cursor += 2;
        } else if (text.startsWith('*/', cursor)) {
          depth--;
          cursor += 2;
        } else cursor++;
      }
      assert.equal(depth, 0, 'Unterminated Rust comment');
    } else {
      rawString.lastIndex = cursor;
      const raw = rawString.exec(text);
      if (raw) {
        const terminator = '"' + raw[1];
        const end = text.indexOf(terminator, cursor + raw[0].length);
        assert(end >= 0, 'Unterminated Rust raw string');
        cursor = end + terminator.length;
      } else if (text[cursor] === '"') {
        cursor++;
        while (cursor < text.length) {
          const char = text[cursor++];
          if (char === '\\') cursor++;
          else if (char === '"') break;
        }
      } else if (text[cursor] === "'") {
        character.lastIndex = cursor;
        const literal = character.exec(text);
        if (!literal) {
          cursor++;
          continue;
        }
        cursor += literal[0].length;
      } else {
        cursor++;
        continue;
      }
    }
    for (let offset = start; offset < cursor; offset++) {
      const replacement = text[offset] === '\n' ? '\n' : ' ';
      syntax[offset] = replacement;
      if (comment) code[offset] = replacement;
    }
  }
  return { code: code.join(''), syntax: syntax.join('') };
}

type TextRange = [start: number, end: number];

function bracedBlockEnd(syntax: string, opening: number, error: string): number {
 let end = opening + 1;
 let depth = 1;
 while (end < syntax.length && depth) {
  if (syntax[end] === '{') depth++;
  else if (syntax[end] === '}') depth--;
  end++;
 }
 assert.equal(depth, 0, error);
 return end;
}

function cfgTestRanges(shadow: string): TextRange[] {
  const ranges: TextRange[] = [];
  const attributes = /(?:#\s*\[[^\]]*\]\s*)+/g;
  const testOnly = /#\s*\[\s*(?:cfg\s*\(\s*test\s*\)|test)\s*\]/;
  for (const match of shadow.matchAll(attributes)) {
    if (match.index < (ranges.at(-1)?.[1] ?? 0) || !testOnly.test(match[0])) continue;
    const itemStart = match.index + match[0].length;
    const boundary = /[;{]/.exec(shadow.slice(itemStart));
    assert(boundary, 'Test item has no boundary');
    const opening = itemStart + boundary.index;
    const end = shadow[opening] === ';' ? opening + 1 : bracedBlockEnd(shadow, opening, 'Unbalanced test item');
    ranges.push([match.index, end]);
  }
  return ranges;
}

function maskRanges(text: string, ranges: TextRange[]): string {
  if (!ranges.length) return text;
  const parts: string[] = [];
  let previousEnd = 0;
  for (const [start, end] of ranges) {
    parts.push(text.slice(previousEnd, start), blank(text.slice(start, end)));
    previousEnd = end;
  }
  parts.push(text.slice(previousEnd));
  return parts.join('');
}

export function productionText(text: string): [string, TextRange[]] {
 const ranges = cfgTestRanges(lexicalShadow(text));
 text = maskRanges(text, ranges);
 return [text, ranges];
}

type RustSource = {
 original: string;
 testRanges: TextRange[];
 code: string;
 syntax: string;
};

function rustSource(input: string | RustSource): RustSource {
 if (typeof input !== 'string') return input;

 const { code, syntax } = lexicalViews(input);
 const testRanges = cfgTestRanges(syntax);
 return {
  original: input,
  testRanges,
  code: maskRanges(code, testRanges),
  syntax: maskRanges(syntax, testRanges),
 };
}

const escapeRegex = (name: string) => name.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
const definitions = (shadow: string, name: string) => [...shadow.matchAll(new RegExp('^[ \\t]*(?:pub(?:\\([^)]*\\))?\\s+)?fn\\s+' + escapeRegex(name) + '\\s*(?:<[^;{]*?>\\s*)?\\(', 'gm'))];
const lineAt = (text: string, offset: number) => text.slice(0, offset).split('\n').length;

function functionDefinition(syntax: string, name: string): RegExpMatchArray | undefined {
 const matches = definitions(syntax, name);
 if (matches.length === 0) return undefined;
 assert.equal(matches.length, 1, `Expected one production definition of ${name}`);
 return matches[0];
}

export function functionLine(input: string | RustSource, name: string): number {
 const { syntax } = rustSource(input);
 const definition = functionDefinition(syntax, name);
 assert(definition, `Expected one production definition of ${name}`);
 return lineAt(syntax, definition.index!);
}

function functionRange(syntax: string, name: string): TextRange | null {
 const definition = functionDefinition(syntax, name);
 if (!definition) return null;
 const start = definition.index!;
 const opening = syntax.indexOf('{', start + definition[0].length);
 assert(opening >= 0);
 return [start, bracedBlockEnd(syntax, opening, `Unbalanced function ${name}`)];
}

export function functionBody(input: string | RustSource, name: string): [number, string] | null {
 const { code, syntax } = rustSource(input);
 const range = functionRange(syntax, name);
 return range && [range[0], code.slice(...range)];
}

type ObjectAnchor = [name: string, line: number];

function patternEndBeforeGuard(syntax: string, start: number, end: number, guardRanges: TextRange[]): number {
  const guard = /\bif\b/.exec(syntax.slice(start, end));
  if (!guard) return end;
  const guardStart = start + guard.index;
  guardRanges.push([guardStart, end]);
  return guardStart;
}

const objectNames = String.raw`"o[A-Za-z0-9]+"(?:\s*\|\s*"o[A-Za-z0-9]+")*`;
const numberedObject = String.raw`\(\s*${objectNames}\s*,\s*\d+\s*,?\s*\)`;
const directPattern = new RegExp(String.raw`^\s*${objectNames}\s*$`);
const numberedPattern = new RegExp(String.raw`^\s*${numberedObject}(?:\s*\|\s*${numberedObject})*\s*$`);

function appendObjectAlternatives(result: ObjectAnchor[], pattern: string, original: string, offset: number, shape = directPattern): void {
  if (!shape.test(pattern)) return;
  for (const literal of pattern.matchAll(/"(o[A-Za-z0-9]+)"/g)) {
    result.push([literal[1], lineAt(original, offset + literal.index!)]);
  }
}

export function registeredObjects(input: string | RustSource, name: string): ObjectAnchor[] {
  // Positive matches! eligibility patterns only, never negation/body/guard strings.
  const source = rustSource(input);
  const range = functionRange(source.syntax, name);
  if (!range) return [];
  const [functionStart] = range;
  const code = source.code.slice(...range);
  const shadow = source.syntax.slice(...range);
  const result: ObjectAnchor[] = [];
  const { guardRanges } = matchPatterns(code, shadow);
  for (const match of shadow.matchAll(/\bmatches\s*!\s*\(/g)) {
    const macroStart = match.index!;
    if (guardRanges.some(([start, end]) => start <= macroStart && macroStart < end)) continue;
    const prefix = /[!\s(]*$/.exec(shadow.slice(0, macroStart))![0];
    let depth = 1;
    let end = macroStart + match[0].length;
    let comma: number | null = null;
    while (end < shadow.length && depth) {
      const char = shadow[end];
      if ('([{'.includes(char)) depth++;
      else if (')]}'.includes(char)) depth--;
      else if (char === ',' && depth === 1 && comma === null) comma = end;
      end++;
    }
    if (depth || comma === null) continue;
    const patternStart = comma + 1;
    const patternEnd = patternEndBeforeGuard(shadow, patternStart, end - 1, guardRanges);
    if (prefix.includes('!')) continue;
    const pattern = code.slice(patternStart, patternEnd).replace(/,\s*$/, '');
    appendObjectAlternatives(result, pattern, source.original, functionStart + patternStart);
  }
  return result;
}

export function objectMatchArms(input: string | RustSource): ObjectAnchor[] {
  return dispatchArms(input).anchors;
}

export function dispatchArms(input: string | RustSource, table?: string) {
  const { code, syntax } = rustSource(input);
  if (!table) return matchPatterns(code, syntax);
  const range = functionRange(syntax, table);
  assert(range, `Missing dispatch table ${table}`);
  const receiver = /\bmatch\s+object\s*\{/.exec(syntax.slice(...range));
  assert(receiver, `Missing object match in ${table}`);
  return matchPatterns(code, syntax, range[0] + receiver.index);
}

function matchPatterns(code: string, shadow: string, tableStart?: number) {
  const result: ObjectAnchor[] = [];
  const registrations: ObjectAnchor[] = [];
  const guardRanges: TextRange[] = [];
  for (const match of shadow.matchAll(/\bmatch\b/g)) {
    const matchStart = match.index!;
    if (guardRanges.some(([start, end]) => start <= matchStart && matchStart < end)) continue;
    const arms = matchStart === tableStart ? registrations : result;
    const expressionStart = matchStart + match[0].length;
    const opening = shadow.indexOf('{', expressionStart);
    if (opening < 0) continue;
    const expression = shadow.slice(expressionStart, opening);
    if (expression.includes(';')) continue;
    const shape = /^\s*\(\s*\w+\.object\.as_str\(\)\s*,\s*\w+\s*,?\s*\)\s*$/.test(expression)
      ? numberedPattern : directPattern;
    let braces = 1;
    let parens = 0;
    let brackets = 0;
    let angles = 0;
    let cursor = opening + 1;
    let armStart = cursor;
    let inArmBody = false;
    while (cursor < shadow.length && braces) {
      const char = shadow[cursor];
      const atArmLevel = braces === 1 && parens === 0 && brackets === 0 && angles === 0;
      if (atArmLevel && shadow.startsWith('=>', cursor)) {
        const patternEnd = patternEndBeforeGuard(shadow, armStart, cursor, guardRanges);
        appendObjectAlternatives(arms, code.slice(armStart, patternEnd), code, armStart, shape);
        inArmBody = true;
        cursor += 2;
        continue;
      }
      if (char === '{') braces++;
      else if (char === '}') {
        braces--;
        if (braces === 1 && inArmBody && parens === 0 && brackets === 0) {
          armStart = cursor + 1;
          inArmBody = false;
        }
      } else if (char === '(') parens++;
      else if (char === ')') parens--;
      else if (char === '[') brackets++;
      else if (char === ']') brackets--;
      else if (char === '<' && (angles || shadow.slice(Math.max(opening, cursor - 2), cursor) === '::')) angles++;
      else if (char === '>' && angles) angles--;
      else if (char === ',' && atArmLevel) {
        armStart = cursor + 1;
        inArmBody = false;
      }
      cursor++;
    }
  }
  const unique = new Map(result.map(anchor => [JSON.stringify(anchor), anchor]));
  const anchors = [...unique.values()].sort((a, b) => a[1] - b[1] || (a[0] < b[0] ? -1 : a[0] > b[0] ? 1 : 0));
  return { anchors, registrations, guardRanges };
}

export function itemBodyRule(input: string | RustSource) {
  const source = rustSource(input);
  const definition = functionBody(source, 'is_item');
  assert(definition, 'Missing item body predicate');
  const [start, body] = definition;
  const expression = body.slice(body.indexOf('{') + 1, -1);
  const [single, or, exclusions, and, family, rest] = expression.split(/(\|\||&&)/);
  const direct = /^\s*name\s*==\s*"(o\w+)"\s*$/.exec(single);
  const except = /^\s*\(\s*!matches!\(\s*name\s*,(\s*"o\w+"(?:\s*\|\s*"o\w+")*\s*)\)\s*$/.exec(exclusions);
  const parents = /^\s*crate::catalog::is_any_a\(\s*name\s*,\s*&\[(\s*"o\w+"(?:\s*,\s*"o\w+")*\s*,?\s*)\]\s*\)\s*\)\s*$/.exec(family);
  assert(direct && or === '||' && except && and === '&&' && parents && rest === undefined, 'Review changed item body eligibility');
  const names = (pattern: string) => [...pattern.matchAll(/"(o\w+)"/g)].map(match => match[1]);
  return {
    direct: direct[1],
    directLine: lineAt(source.original, start + body.indexOf('"' + direct[1] + '"')),
    excluded: new Set(names(except[1])),
    families: names(parents[1]),
    familyLine: lineAt(source.original, start + body.indexOf('catalog::is_any_a')),
  };
}

function inheritedRubbleLine(input: string | RustSource): number | null {
 const { code } = rustSource(input);
 const match = /_\s+if\s+catalog::is_a\([^,\n]+,\s*"oRubblePiece"\)/.exec(code);
 return match ? lineAt(code, match.index) : null;
}

export function withoutFunctionDispatch(text: string, name: string): string {
 return withoutDispatch(rustSource(text), name).original;
}

function withoutDispatch(source: RustSource, name: string): RustSource {
 const range = functionRange(source.syntax, name);
 return range ? {
  ...source,
  original: maskRanges(source.original, [range]),
  code: maskRanges(source.code, [range]),
  syntax: maskRanges(source.syntax, [range]),
 } : source;
}

export function productionModules(entry: string) {
  const sources = new Map<string, RustSource>();
  function visit(file: string, moduleDir = dirname(file)) {
    if (sources.has(file)) return;
    const source = rustSource(readFileSync(file, 'utf8'));
    sources.set(file, source);
    const scopes = [{ end: source.syntax.length, moduleDir, pathDir: dirname(file) }];
    const declarations = /(?:#\s*\[[^\]]*\]\s*)*(?:pub(?:\([^)]*\))?\s+)?\bmod\s+(\w+)\s*([;{])|\binclude\s*!\s*\(\s*\)/g;
    for (const item of source.syntax.matchAll(declarations)) {
      const [declaration, name, boundary] = item;
      const start = item.index!;
      const code = source.code.slice(start, start + declaration.length);
      if (!name) {
        const included = /"([^"]+)"/.exec(code)?.[1];
        if (included) visit(resolve(dirname(file), included));
        continue;
      }
      while (scopes.at(-1)!.end <= start) scopes.pop();
      const scope = scopes.at(-1)!;
      const path = /#\s*\[\s*path\s*=\s*"([^"]+)"\s*\]/.exec(code)?.[1];
      const child = path ? resolve(scope.pathDir, path) : join(scope.moduleDir, name);
      if (boundary === '{') {
        const end = bracedBlockEnd(source.syntax, start + declaration.length - 1, 'Unclosed inline module');
        scopes.push({ end, moduleDir: child, pathDir: child });
      } else if (path) visit(child);
      else {
        const files = [child + '.rs', join(child, 'mod.rs')].filter(existsSync);
        assert.equal(files.length, 1, 'Expected one module file for ' + child);
        visit(files[0], child);
      }
    }
  }
  visit(entry);
  return sources;
}

if (import.meta.main) {
const { values } = parseArgs({
  options: {
    check: { type: 'boolean' },
    output: { type: 'string' },
    inventory: { type: 'string' },
    help: { type: 'boolean', short: 'h' },
  },
});
if (values.help) {
  console.log('Usage: bun tools/audit_coverage.ts [--check] [--inventory PATH | --output PATH]\nDefault: stable inventory (v2). --output exports numbered handlers (v1).');
  process.exit(0);
}
assert(values.output === undefined || values.inventory === undefined, 'Choose either --output or --inventory');
const target = values.output ?? values.inventory ?? join(root, 'assets/coverage.json');
assert(target, 'Expected a coverage output path');
const { jsonDocument } = await import('./lib/python_json.ts');

// Keep scanner cases not covered by the dedicated parser controls.
const fixture = '#[cfg(test)]\nfn helper() { let s = r#"}"#; /* { */ }\n#[cfg(test)]\n#[path = "traversal.rs"]\nmod traversal;\nfn live() { match x { "oLive" => {} } }\n#[cfg(test)]\nmod tests { fn t() { match x { "oTest" => {} } } }\n';
const [filtered, fixtureRanges] = productionText(fixture);
assert(filtered.includes('"oLive"') && !filtered.includes('"oTest"') && !filtered.includes('fn helper'));
assert.equal(filtered.length, fixture.length); assert.equal(filtered.split('\n').length, fixture.split('\n').length); assert.equal(fixtureRanges.length, 3);
const prefix = '// Unrelated preceding change\nfn another_helper() {}\n\n';
const rubbleFixture = '// _ if catalog::is_a(&fake, "oRubblePiece")\nfn live() { match object {\n _ if catalog::is_a(&object, "oRubblePiece") => rubble(), _ => {}\n} }\n';
assert.equal(inheritedRubbleLine(rubbleFixture), 3); assert.equal(inheritedRubbleLine(prefix + rubbleFixture.replace('&object,', '&e.object,')), 6);
const labelFixture = 'fn source_type() { let brace = r#"}"#; /* { */ match x { "oLabelOnly" => Some("Label"), "oDual" => Some("Dual"), _ => None } }\nfn live() { match x { "oDual" => tick(), _ => {} } }\n';
const labelShadow = lexicalShadow(labelFixture, false), labelDispatch = withoutFunctionDispatch(labelShadow, 'source_type');
assert.equal(labelDispatch.length, labelShadow.length); assert.equal(labelDispatch.split('\n').length, labelShadow.split('\n').length);
assert(!labelDispatch.includes('"oLabelOnly"') && labelDispatch.match(/"oDual"/g)?.length === 1); assert.equal(labelDispatch.indexOf('"oDual"'), labelShadow.lastIndexOf('"oDual"')); assert.equal(withoutFunctionDispatch(labelShadow, 'absent'), labelShadow);

const pathCompare = (a: string, b: string) => { const aa = a.split(sep), bb = b.split(sep); for (let i = 0; i < Math.min(aa.length, bb.length); i++) if (aa[i] !== bb[i]) return aa[i] < bb[i] ? -1 : 1; return aa.length - bb.length; };
const sources = productionModules(join(root, 'crates/core/src/lib.rs'));
let appSources: Map<string, RustSource> | undefined;
function readSource(path: string): RustSource {
  const source = sources.get(path) ?? (appSources ??= productionModules(join(root, 'crates/app/src/lib.rs'))).get(path);
  assert(source, 'Unreachable production source ' + path);
  return source;
}
const index = JSON.parse(readFileSync(join(root, 'references/source-index.json'), 'utf8'));
const classificationTables = new Map([
  ['crates/core/src/statistics.rs', 'counters'],
  ['crates/core/src/items/inventory.rs', 'source_type_for_object'],
  ['crates/core/src/items/explosives.rs', 'solid_destroy_family'],
  ['crates/core/src/enemies/shop_dialogue.rs', 'scaled_shop_description'],
]);
const eventFamily = 'instance_event_family_registration';
const registrationTables = new Map([
  ['crates/core/src/enemies.rs', { symbol: 'actor_group', kind: 'enemy_dispatch_registration' }],
  ['crates/core/src/traps/detectors.rs', { symbol: 'trigger', kind: eventFamily }],
  ['crates/core/src/traps/moving.rs', { symbol: 'step_handler', kind: eventFamily }],
  ['crates/core/src/world_events.rs', { symbol: 'behavior', kind: eventFamily }],
]);
type Handler = { module: string; line: number; kind: string };
const handlers = new Map<string, Handler[]>();
const add = (name: string, handler: Handler) => { if (!handlers.has(name)) handlers.set(name, []); handlers.get(name)!.push(handler); };
for (const p of [...sources.keys()].sort(pathCompare)) {
 const source = sources.get(p)!;
 const module = relative(root, p).split(sep).join('/');
 const classifier = classificationTables.get(module);
 const dispatch = classifier ? withoutDispatch(source, classifier) : source;
 const table = registrationTables.get(module);
 const { anchors, registrations } = dispatchArms(dispatch, table?.symbol);
 for (const [name, line] of anchors) add(name, { module, line, kind: 'explicit_object_match_arm' });
 if (table) for (const [name, line] of registrations) add(name, { module, line, kind: table.kind });
 if (['items.rs','traps.rs'].includes(basename(p)) || module.includes('/items/') || module.includes('/traps/')) {
  for (const [name, line] of registeredObjects(source, 'handles')) add(name, { module, line, kind: eventFamily });
 }

}
const { reviewedBehaviors, reviewedCallbacks } = await import('./lib/coverage_targets.ts');

for (const { module, objects, target } of reviewedBehaviors) {
 const source = readSource(join(root, module));
 const text = source.code;
 for (const name of objects) {
  let line: number;
  if (target && 'symbol' in target) {
   const body = functionBody(source, target.symbol);
   assert(body, 'Missing reviewed behavior ' + target.symbol + ' in ' + module);
   if (target.requireObjectLiteral) assert(body[1].includes('"' + name + '"'), 'Missing ' + name + ' in ' + target.symbol);
   line = lineAt(text, body[0]);
  } else {
   const offset = text.indexOf('"' + (target?.literal ?? name) + '"');
   assert(offset !== -1, 'Missing reviewed behavior for ' + name + ' in ' + module);
   line = lineAt(text, offset);
  }
  add(name, { module, line, kind: 'manually_reviewed_shared_behavior' });
 }
}

for (const { module, symbol, objects, kind } of reviewedCallbacks) {
 const line = functionLine(readSource(join(root, module)), symbol);
 for (const name of objects) add(name, { module, line, kind });
}

const objects = new Map<string, any>(index.objects.map((o: any) => [o.name, o]));
function isa(name: string, parent: string): boolean { for (let i = 0; i < 453; i++) { if (name === parent) return true; if (!objects.has(name)) return false; name = objects.get(name).parent; } return false; }
const abstract = new Set('oBackdrop oCharacter oDetritus oDrawnSprite oEnemy oForeground oFrill oItem oLadder oMenu oMoveableSolid oMovingSolid oPlatform oRubblePiece oSolid oTreasure oWater'.split(' '));
const rootHost = new Set('oCredits1 oCredits2 oCursObj oEnd oEnd2 oEnd3 oEndCustom oGame oGamepad oGlobals oHighscores oIntro oJoyConfig oKeyConfig oLevelEditor oLoadLevel oMusic oRoom oScreen oTitle oTransition'.split(' '));
const itemModule = 'crates/core/src/items.rs';
const itemRule = itemBodyRule(readSource(join(root, itemModule)));
add(itemRule.direct, { module: itemModule, line: itemRule.directLine, kind: 'generic_item_body_registration' });
for (const name of objects.keys()) {
 if (!itemRule.excluded.has(name) && itemRule.families.some(parent => isa(name, parent))) {
  add(name, { module: itemModule, line: itemRule.familyLine, kind: 'inherited_item_body_registration' });
 }
}
const rubbleModule = 'crates/core/src/world_events.rs', rubbleLine = inheritedRubbleLine(readSource(join(root, rubbleModule)));
if (rubbleLine) for (const name of objects.keys()) if (isa(name, 'oRubblePiece')) add(name, { module:rubbleModule, line:rubbleLine, kind:'inherited_rubble_family_handler' });
const records: any[] = [], terrainAdapterLine = functionLine(readSource(join(root, 'crates/core/src/catalog.rs')), 'is_solid');
for (const o of [...index.objects].sort((a: any,b: any) => a.name < b.name ? -1 : a.name > b.name ? 1 : 0)) {
 const n = o.name, path = o.path; let ev = handlers.get(n) ?? [], category = 'gameplay';
 if (path.includes('/Init/') || path.includes('/Level Editor/') || path.includes('/Other/Title/') || rootHost.has(n)) category = 'ui';
 if (['oLevel9Sign','oLevel13Sign','oMultiTrophy','oNew','oTrophy'].includes(n)) category = 'visual';
 if (['oBatTarget','oBasket','oTarget','oRim','oRimDeflect'].includes(n)) category = 'gameplay';
 else if (path.includes('/Other/Intro/') || path.includes('/Other/End/') || path.includes('/supersound/')) category = 'visual';
 else if (path.includes('/Effects/') && !ev.length) category = 'visual';
 else if (['oBlack','oBlackBG','oBlackFadeUp','oCaveBG','oCaveBG2','oCaveBGEntrance','oCaveUp','oLeaves','oLeavesTile','oSplash','oSprite','oYellHelp','oDamselKiss','oMattockHead'].includes(n)) category = 'visual';
 else if (n.startsWith('oMenu') || ['oPageDown','oPageUp','oWalDamsel'].includes(n) || n.startsWith('oPDummy')) category = 'ui';
 else if (path.includes('/Basis/') || ['oSprite','oBricks'].includes(n)) category = 'behavior';
 if (n === 'oPlayer1') ev = [['crates/core/src/player.rs','tick','player_tick_replacement'],['crates/core/src/dispatcher.rs','player_step','source_player_phase_adapter']].map(([module,fn,kind]) => ({module,line:functionLine(readSource(join(root,module)),fn),kind}));
 let status: string, reason: string;
 if (ev.length) { status = 'partial_handler_present'; reason = 'Direct dispatch or registered generic handler exists; source behavior and runtime acceptance are not complete.'; }
 else if (abstract.has(n)) { status = 'source_abstraction'; reason = 'Source parent/group; requires inherited behavior coverage in concrete descendants.'; }
 else if (category === 'ui') { status = 'host_replacement_unverified'; reason = 'Original object is not directly dispatched; host editor/menu/profile behavior needs separate acceptance.'; }
 else if (category === 'visual') { status = 'asset_only_unverified'; reason = 'Original asset is catalogued; dynamic event/draw behavior has no direct audited handler.'; }
 else if (isa(n,'oSolid') || isa(n,'oLadder') || ['oVine','oVineTop','oLadderTop','oTreeBranch'].includes(n)) { status = 'partial_static_tile_adapter'; reason = 'Generic terrain/ladder collision exists; object-specific source events remain unverified.'; ev = [{module:'crates/core/src/catalog.rs',line:terrainAdapterLine,kind:'source_hierarchy_terrain_adapter'}]; }
 else { status = 'no_direct_handler_found'; reason = 'No audited object dispatch exists; source gameplay behavior needs implementation or documented equivalent.'; }
 if (status === 'no_direct_handler_found' && ['oEntranceCheck','oRopeBag'].includes(n)) reason += ' Preserved Objects/Scripts contain this name only in resource lists, with no producer references; the unused source resource remains unverified.';
 if (status === 'host_replacement_unverified') { const module = path.includes('/Level Editor/') ? 'crates/app/src/editor_ui.rs' : path.includes('/Init/') || ['oJoyConfig','oKeyConfig','oGamepad'].includes(n) ? 'crates/app/src/settings_ui.rs' : 'crates/app/src/host.rs'; ev = [{module,line:1,kind:'host_equivalent_requires_behavior_acceptance'}]; }
 records.push({object:n,source_id:o.id,source_path:path,source_events:o.events,category,status,parity_verified:false,handlers:ev,note:reason});
}
const count = (key: string) => { const counts: Record<string,number> = {}; for (const record of records) counts[record[key]] = (counts[record[key]] ?? 0) + 1; return counts; };
const result = {schema_version:1,reference:'Official Classic 1.1, 453 original objects',review:'Static coverage inventory; handler presence is not feature completion or executable parity. Snapshot of checked-in implementation; regenerate after dispatch changes.',method:'Direct Rust object match arms, explicit enemy/item/hazard/event-family registration, inherited rubble dispatch and manually reviewed room/state adapters; excludes comments, test code, spawn-only strings and arbitrary object mentions. Source Collision declarations establish event selection only and are not implementation evidence. Host replacements and source abstractions are separately classified. Generic callbacks and indirect behavior can require manual follow-up.',counts:{total:records.length,by_status:count('status'),by_category:count('category')},objects:records};
assert.equal(records.length, 453); assert.equal(new Set(records.map(r => r.object)).size, records.length); assert.equal(new Set(records.map(r => r.source_id)).size, records.length);
const lineCounts = new Map<string, number>();
for (const record of records) for (const handler of record.handlers) {
 let lineCount = lineCounts.get(handler.module);
 if (lineCount === undefined) {
  const path = join(root, handler.module);
  assert(statSync(path).isFile(), JSON.stringify(handler));
  const lines = readSource(path).original.split(/\r\n|[\n\r\v\f\x1c-\x1e\u0085\u2028\u2029]/);
  lineCount = lines.length - Number(lines.at(-1) === '');
  lineCounts.set(handler.module, lineCount);
 }
 assert(handler.line > 0 && handler.line <= lineCount, JSON.stringify(handler));
}
const report = values.output ? result : {
  ...result,
  schema_version: 2,
  objects: records.map(({ handlers, ...record }) => ({
    ...record,
    handlers: handlers.map(({ line, ...handler }: Handler) => handler),
  })),
};
const encoded = jsonDocument(report, { sortKeys: true });
if (values.check) {
  if (!existsSync(target) || readFileSync(target, 'utf8') !== encoded) {
    console.error(target + ' is stale. Rerun the audit without --check and review the changes.');
    process.exitCode = 1;
  } else console.log('Coverage inventory matches source: 453 unique source objects; handler anchors valid.');
} else {
  writeFileSync(target, encoded);
  console.log(result.counts);
}
}

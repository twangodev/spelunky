import { test, expect } from 'bun:test';
import { mkdtempSync, rmSync, writeFileSync, mkdirSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, relative } from 'node:path';
import { productionModules, objectMatchArms, registeredObjects, dispatchArms, itemBodyRule } from './audit_coverage.ts';

test('scan only sources reached through production modules and literal includes', () => {
  const dir = mkdtempSync(join(tmpdir(), 'spelunky-coverage-'));
  try {
    const live = 'fn dispatch() { match object { "oLive" => run(), _ => () } }';
    const testOnly = live.replace('oLive', 'oTestOnly');
    const put = (path: string, source: string) => writeFileSync(join(dir, path), source);
    mkdirSync(join(dir, 'outer'));
    put('lib.rs', `
      #[path = "real.rs"] #[allow(dead_code)] pub mod renamed;
      mod outer { pub mod child; }
      #[cfg(test)]
      #[path = "tests.rs"]
      mod test_helpers;
      #[cfg(test)]
      mod inline_tests { mod another_child; }
      #[path = "orphan.rs"] #[cfg(test)] mod skipped;
      mod ordinary;
      include!("included.rs");
    `);
    put('tests.rs', '#[path = "nested.rs"] mod nested;');
    put('nested.rs', testOnly);
    put('orphan.rs', testOnly);
    put('ordinary.rs', 'pub fn run() {}');
    put('included.rs', live);
    put('outer/child.rs', live);
    put('real.rs', 'mod sibling; fn pick(n: u32) -> u32 { match n { ..20 => 0, _ => 1 } }');
    put('sibling.rs', live);
    const sources = productionModules(join(dir, 'lib.rs'));
    expect([...sources.keys()].map(p => relative(dir, p).replaceAll('\\', '/')).sort())
      .toEqual(['included.rs', 'lib.rs', 'ordinary.rs', 'outer/child.rs', 'real.rs', 'sibling.rs']);
    expect([...sources.values()].flatMap(objectMatchArms))
      .toEqual([['oLive', 1], ['oLive', 1], ['oLive', 1]]);
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
});

test('registered dispatch skips test functions and nested conditions', () => {
  const source = `// 💡
#[test] fn check() { match thing { "oTest" => run(), _ => () } }
fn handles(x: &str) -> bool {
  match x {
    "oLive" if matches!(x, "oGuard") => true,
    _ => matches!(x, "oRegistered"),
  }
}`;
  expect(objectMatchArms(source)).toEqual([['oLive', 5]]);
  expect(registeredObjects(source, 'handles')).toEqual([['oRegistered', 6]]);
});

test('dispatch tables register receiver patterns once and keep nested behavior separate', () => {
  const source = `#[cfg(test)]
fn behavior() { match object { "oTest" => (), _ => () } }
fn behavior(object: &str) -> Option<Behavior> {
    Some(match object {
        "oFirst" |
        "oSecond" if other == "oGuard" => InPlace(|other| {
            match other { "oNested" => run(), _ => () }
        }),
        "oPassive" => NoStep,
        _ => return None,
    })
}
fn create(object: &str) { match object { "oFirst" => init(), _ => () } }`;
  const { anchors, registrations } = dispatchArms(source, 'behavior');
  expect(registrations).toEqual([['oFirst', 5], ['oSecond', 6], ['oPassive', 9]]);
  expect(anchors).toEqual([['oNested', 7], ['oFirst', 13]]);
  expect(() => dispatchArms(source, 'renamed')).toThrow('Missing dispatch table');
});

test('numbered alarm arms anchor the receiver literals only', () => {
  const source = `fn alarm(actor: &Entity, slot: usize) {
    match (actor.object.as_str(), slot) {
        ("oFirst" |
         "oSecond", 0) if target == "oGuard" => spawn("oEffect"),
        ("oThird", 1) | ("oFourth", 11) => {}
        (_, _) => {}
    }
}`;
  expect(objectMatchArms(source)).toEqual([
    ['oFirst', 3], ['oSecond', 4], ['oFourth', 5], ['oThird', 5],
  ]);
  expect(objectMatchArms(source.replace('actor.object.as_str()', 'label'))).toEqual([]);
  expect(objectMatchArms('match (actor.object.as_str(), target) { (_, "oOther") => hit() }')).toEqual([]);
});

test('item registration separates direct inclusion, excluded classes and inherited families', () => {
  const source = `// "oFake"
pub fn is_item(name: &str) -> bool {
    name == "oSpecial"
        || (!matches!(name, "oExcept" | "oParent" | "oOther")
            && crate::catalog::is_any_a(name, &["oParent", "oOther"]))
}`;
  expect(itemBodyRule(source)).toEqual({
    direct: 'oSpecial',
    directLine: 3,
    excluded: new Set(['oExcept', 'oParent', 'oOther']),
    families: ['oParent', 'oOther'],
    familyLine: 5,
  });
  expect(() => itemBodyRule(source.replace('!matches!', 'matches!'))).toThrow('Review changed');
  expect(() => itemBodyRule(source.replace('&&', '||'))).toThrow('Review changed');
});

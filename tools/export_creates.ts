#!/usr/bin/env bun
import { join } from "node:path";
import { integer, parseExportArgs, writeJsonArtifact } from "./lib/common.ts";
import { readJson } from "./lib/files.ts";
import { readXml } from "./lib/xml.ts";

type ObjectEntry = { name: string; events: string[]; path: string };

function staticPrice(name: string, code: string): number {
  const cost = code.match(/^\s*cost\s*=\s*([^;\n]+)\s*;?\s*$/m)?.[1].trim();
  if (cost === undefined || (name === "oDamsel" && cost === "getKissValue() * 3")) return 0;
  if (!/^\d+$/.test(cost)) throw new Error(`Unsupported price: ${name} ${cost}`);
  return integer(cost);
}

export function exportCreates(source: string, indexPath: string, catalogPath: string) {
  const { objects } = readJson<{ objects: ObjectEntry[] }>(indexPath);
  const { objects: classes } = readJson<{ objects: Record<string, { parent: string }> }>(catalogPath);
  const events = new Map<string, { callsParent: boolean; code: string }>();
  for (const { name, events: files, path } of objects) {
    if (!files.includes("Create.xml")) continue;
    const xml = readXml(join(source, path.replace(/\.xml$/, ".events/Create.xml")));
    const actions = xml.findAll("actions/action");
    const callsParent = actions.some(action => action.findText("functionName") === "action_inherited");
    const code = actions
      .filter(action => action.findText("kind") === "CODE")
      .map(action => action.findText("arguments/argument", ""))
      .join("\n")
      .replace(/\/\/[^\n]*|\/\*[\s\S]*?\*\//g, "");
    events.set(name, { callsParent, code });
  }

  function createLineage(name: string) {
    const chain: string[] = [];
    for (let key = name; key; key = classes[key].parent) {
      if (chain.includes(key)) throw new Error(`Cyclic Create inheritance at ${key}`);
      chain.push(key);
      if (events.get(key)?.callsParent === false) break;
    }
    return chain;
  }

  return Object.fromEntries(Object.keys(classes).map(name => {
    const chain = createLineage(name);
    const createCode = chain.map(key => events.get(key)?.code ?? "").join("\n");
    const ownCode = events.get(name)?.code ?? "";
    const actor = chain.includes("oItem") || chain.includes("oEnemy");
    return [name, {
      drawn_sprite: chain.includes("oDrawnSprite"),
      solid: chain.includes("oSolid"),
      active: /^\s*makeActive\(\)\s*;?\s*$/m.test(createCode),
      item_type: actor ? createCode.match(/^\s*type\s*=\s*"([^"]*)"\s*;?\s*$/m)?.[1] ?? null : null,
      price: staticPrice(name, ownCode),
      description: ownCode.match(/^\s*buyMessage\s*=\s*"([^"]+) FOR \$" \+ string\(cost\) \+ "\."\s*;?\s*$/m)?.[1] ?? null,
    }] as const;
  }));
}

if (import.meta.main) {
  const args = parseExportArgs({ source: "references/classic-1.1", index: "references/source-index.json", catalog: "assets/catalog.json", output: "assets/create-events.json" }, "Export Classic Create defaults.");
  const classes = exportCreates(args.source, args.index, args.catalog);
  writeJsonArtifact(args.output, classes, args.check, { sortKeys: true });
  console.log(`${Object.keys(classes).length} classes: ${args.output}`);
}

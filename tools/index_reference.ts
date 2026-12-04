#!/usr/bin/env bun
/** Produce a deterministic index of the untouched Classic export. */
import { existsSync, readFileSync, readdirSync } from "node:fs";
import { dirname, join, parse } from "node:path";
import { fileURLToPath } from "node:url";
import { integer, parseExportArgs, writeJsonArtifact } from "./lib/common.ts";
import { relativeResourcePath, walkFiles } from "./lib/files.ts";
import { readXml, serializeXml, type XmlElement } from "./lib/xml.ts";

const ROOT = dirname(dirname(fileURLToPath(import.meta.url)));
const SOURCE = join(ROOT, "references/classic-1.1");

function indexResources<Metadata extends object>(
  directory: string,
  tag: string,
  describe: (node: XmlElement, path: string) => Metadata,
) {
  const resources = [];
  for (const path of walkFiles(join(SOURCE, directory), ".xml")) {
    const node = readXml(path);
    if (node.tag !== tag) continue;
    resources.push({
      name: parse(path).name,
      id: integer(node.get("id")),
      path: relativeResourcePath(SOURCE, path),
      ...describe(node, path),
    });
  }
  return resources;
}

function indexSprite(node: XmlElement, path: string) {
  const directory = path.slice(0, -4) + ".images";
  return {
    origin: node.find("origin")!.attrib,
    mask: serializeXml(node.find("mask")!).trim(),
    frames: existsSync(directory) ? readdirSync(directory).filter(name => name.endsWith(".png")).length : 0,
  };
}

function indexObject(node: XmlElement, path: string) {
  const directory = path.slice(0, -4) + ".events";
  return {
    parent: node.findText("parent"),
    sprite: node.findText("sprite"),
    mask: node.findText("mask"),
    depth: node.findText("depth"),
    events: existsSync(directory) ? readdirSync(directory).filter(name => name.endsWith(".xml")).sort() : [],
  };
}

function indexRoom(node: XmlElement) {
  return {
    speed: integer(node.findText("speed")),
    size: node.find("size")!.attrib,
    view: node.find("views/view/viewInRoom")?.attrib ?? null,
    instances: node.findAll("instances/instance").length,
  };
}

function indexScript(path: string) {
  const source = readFileSync(path, "utf8");
  if (!source.length) throw new Error(`Empty script: ${path}`);
  const firstLine = source.split(/\r\n|\n|\r/, 1)[0];
  return {
    name: parse(path).name,
    path: relativeResourcePath(SOURCE, path),
    id: firstLine.includes("!scriptId=") ? integer(firstLine.split("=")[1].trim().split(/\s+/)[0]) : null,
  };
}

function indexAudio(): string[] {
  const references = join(ROOT, "references");
  const soundDirectory = join(references, "original/game/sound");
  if (!existsSync(soundDirectory)) return [];
  return readdirSync(soundDirectory).sort()
    .map(name => relativeResourcePath(references, join(soundDirectory, name)));
}

export function indexReference() {
  const resources = {
    sprites: indexResources("Sprites", "sprite", indexSprite),
    objects: indexResources("Objects", "object", indexObject),
    rooms: indexResources("Rooms", "room", indexRoom),
    backgrounds: indexResources("Backgrounds", "background", () => ({})),
    scripts: walkFiles(join(SOURCE, "Scripts"), ".gml").map(indexScript),
    audio: indexAudio(),
  };
  const counts = Object.fromEntries(Object.entries(resources).map(([key, value]) => [key, value.length]));
  return { source: "Official Spelunky Classic 1.1 spelunky.gmk", ...resources, counts };
}

if (import.meta.main) {
  const args = parseExportArgs({ output: join(ROOT, "references/source-index.json") }, "Produce a deterministic machine-readable index of the untouched Classic export.");
  writeJsonArtifact(args.output, indexReference(), args.check, { sortKeys: true });
  console.log(args.output);
}

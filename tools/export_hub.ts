#!/usr/bin/env bun
/** Export authored Classic rooms as data; creation code is never executed. */
import { join } from "node:path";
import { readAuthoredRoom } from "./lib/authored_rooms.ts";
import { parseArgs, writeOrCheck } from "./lib/common.ts";
import { pythonJson } from "./lib/python_json.ts";

export const ROOM_NAMES = ["rIntro", "rTitle", "rHighscores", "rSun", "rMoon", "rStars"];

export function exportHub(source: string) {
  return {
    version: 1,
    rooms: Object.fromEntries(ROOM_NAMES.map(name => [name, readAuthoredRoom(join(source, "Rooms", `${name}.xml`))])),
  };
}

if (import.meta.main) {
  try {
    const args = parseArgs({ source: "references/classic-1.1", output: "assets/hub.json" }, "Export authored Classic rooms");
    const data = exportHub(String(args.source));
    writeOrCheck(String(args.output), pythonJson(data, { sortKeys: true }) + "\n", Boolean(args.check));
    const count = Object.values(data.rooms).reduce((sum, value) => sum + value.instances.length, 0);
    console.log(`${ROOM_NAMES.length} rooms, ${count} instances: ${args.output}`);
  } catch (error) {
    console.error(error instanceof Error ? error.message : error);
    process.exitCode = 1;
  }
}

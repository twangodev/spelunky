#!/usr/bin/env bun
/** Export authored Classic rooms as data; creation code is never executed. */
import { readAuthoredRooms } from "./lib/authored_rooms.ts";
import { parseExportArgs, writeJsonArtifact } from "./lib/common.ts";

export const ROOM_NAMES = ["rIntro", "rTitle", "rHighscores", "rSun", "rMoon", "rStars"];

export function exportHub(source: string) {
  return {
    version: 1,
    rooms: readAuthoredRooms(source, ROOM_NAMES),
    special: readAuthoredRooms(source, ["rTutorial", "rOlmec"]),
  };
}

if (import.meta.main) {
  try {
    const args = parseExportArgs({ source: "references/classic-1.1", output: "assets/hub.json" }, "Export authored Classic rooms");
    const data = exportHub(args.source);
    writeJsonArtifact(args.output, data, args.check, { sortKeys: true });
    const rooms = Object.values({ ...data.rooms, ...data.special });
    const count = rooms.reduce((sum, room) => sum + room.instances.length, 0);
    console.log(`${rooms.length} rooms, ${count} instances: ${args.output}`);
  } catch (error) {
    console.error(error instanceof Error ? error.message : error);
    process.exitCode = 1;
  }
}

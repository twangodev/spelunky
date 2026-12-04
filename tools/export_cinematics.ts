#!/usr/bin/env bun
/** Export authored Classic ending, credits, and transition rooms exactly. */
import { readAuthoredRooms } from "./lib/authored_rooms.ts";
import { parseExportArgs, writeJsonArtifact } from "./lib/common.ts";

export const ROOM_NAMES = ["rEnd", "rEnd2", "rEnd3", "rEndCustom", "rCredits1", "rCredits2",
  "rTransition1", "rTransition1x", "rTransition2", "rTransition2x", "rTransition3", "rTransition3x", "rTransition4"];

export function exportCinematics(source: string) {
  return { version: 1, rooms: readAuthoredRooms(source, ROOM_NAMES) };
}

if (import.meta.main) {
  const args = parseExportArgs({ source: "references/classic-1.1", output: "assets/cinematics.json" }, "Export authored Classic ending, credits, and transition rooms exactly.");
  const data = exportCinematics(args.source);
  writeJsonArtifact(args.output, data, args.check, { sortKeys: true });
  const count = Object.values(data.rooms).reduce((sum, value) => sum + value.instances.length, 0);
  console.log(`${Object.keys(data.rooms).length} rooms, ${count} instances: ${args.output}`);
}

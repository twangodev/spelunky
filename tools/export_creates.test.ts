import { expect, test } from "bun:test";
import { createHash } from "node:crypto";
import { join } from "node:path";
import { exportCreates } from "./export_creates.ts";

test("Classic Create fields match all pre-export adapters", () => {
  const root = join(import.meta.dir, "..");
  const rows = exportCreates(join(root, "references/classic-1.1"), join(root, "references/source-index.json"), join(root, "assets/catalog.json"));
  const entries = Object.keys(rows).sort().map(name => {
    const e = rows[name];
    return [name, e.drawn_sprite, e.solid, e.active, e.item_type, e.price, e.description];
  });
  expect(entries).toHaveLength(453);
  // Frozen independently from the hand-written Rust tables at 9017b5de.
  expect(createHash("sha256").update(JSON.stringify(entries)).digest("hex"))
    .toBe("593642f348a9faaae329920e82dfc5ad92f2aa1e68240a2966bd5b401fde6275");
});

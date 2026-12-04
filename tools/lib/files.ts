import { createHash } from "node:crypto";
import { existsSync, readdirSync, readFileSync } from "node:fs";
import { join, relative, sep } from "node:path";

export function listFiles(directory: string, recursive = false): string[] {
  const files: string[] = [];
  function collect(path: string): void {
    for (const entry of readdirSync(path, { withFileTypes: true })) {
      const child = join(path, entry.name);
      if (entry.isFile()) files.push(child);
      else if (recursive && entry.isDirectory()) collect(child);
    }
  }
  collect(directory);
  return files.sort();
}

/** Match the resource index's sorted rglob, including an absent resource directory. */
export function walkFiles(directory: string, suffix: string): string[] {
  return existsSync(directory) ? listFiles(directory, true).filter(path => path.endsWith(suffix)) : [];
}

export function relativeResourcePath(base: string, path: string): string {
  return relative(base, path).split(sep).join("/");
}

export function sha256Bytes(bytes: Uint8Array): string {
  return createHash("sha256").update(bytes).digest("hex");
}

export function sha256File(path: string): string {
  return sha256Bytes(readFileSync(path));
}

export function readJson<T>(path: string, read: (path: string) => Buffer = readFileSync): T {
  return JSON.parse(read(path).toString("utf8"));
}

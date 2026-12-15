import { expect, test } from 'bun:test';
import { mkdtempSync, readFileSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';

test('numbered exports and stable inventories use explicit formats regardless of filename', () => {
  const dir = mkdtempSync(join(tmpdir(), 'spelunky-coverage-'));
  try {
    const file = join(dir, 'coverage.json');
    const scanner = fileURLToPath(new URL('./audit_coverage.ts', import.meta.url));
    function audit(...args: string[]) {
      return Bun.spawnSync([process.execPath, scanner, ...args]);
    }
    function generate(flag: string) {
      const run = audit(flag, file);
      expect(run.exitCode, run.stderr.toString()).toBe(0);
      return JSON.parse(readFileSync(file, 'utf8'));
    }
    const full = generate('--output');
    expect(full.schema_version).toBe(1);
    expect(audit('--output', file, '--check').exitCode).toBe(0);
    expect(audit('--inventory', file, '--check').exitCode).toBe(1);
    expect(audit('--inventory', file, '--output', file).exitCode).toBe(1);
    expect(JSON.parse(readFileSync(file, 'utf8'))).toEqual(full);
    for (const object of full.objects) for (const handler of object.handlers) {
      expect(handler.line).toBeGreaterThan(0);
      delete handler.line;
    }
    expect(generate('--inventory')).toEqual({ ...full, schema_version: 2 });
    expect(audit('--inventory', file, '--check').exitCode).toBe(0);
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
}, 30_000);

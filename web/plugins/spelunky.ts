import { copyFileSync, mkdirSync } from 'node:fs';
import { spawn } from 'node:child_process';
import { fileURLToPath } from 'node:url';
import { normalizePath, type Plugin, type ResolvedConfig } from 'vite';

const root = normalizePath(fileURLToPath(new URL('../../', import.meta.url))).replace(/\/$/, '');
const wasmPackage = `${root}/target/web-pkg`;
const sourceDirectories = [`${root}/crates`, `${root}/assets`];
const cargoFiles = [`${root}/Cargo.toml`, `${root}/Cargo.lock`];
const virtualId = 'virtual:spelunky';
const resolvedId = `\0${virtualId}`;

function isWasmInput(path: string): boolean {
  return cargoFiles.includes(path) || sourceDirectories.some((directory) => path.startsWith(`${directory}/`));
}

export function spelunky(): Plugin {
  let config: ResolvedConfig;
  let wasmBuild: Promise<void> | undefined;

  function buildWasm(): Promise<void> {
    const profile = config.command === 'build' ? 'release' : 'dev';
    config.logger.info(`[spelunky] Building Wasm (${profile})`);
    return new Promise((resolve, reject) => {
      const child = spawn('wasm-pack', [
        'build', 'crates/app', '--target', 'web', '--no-pack', '--out-dir', wasmPackage,
        '--out-name', 'spelunky', `--${profile}`, '--', '--locked',
      ], { cwd: root, stdio: 'inherit' });
      child.once('error', reject);
      child.once('exit', (code, signal) => {
        if (code === 0) resolve();
        else reject(new Error(`wasm-pack failed (${signal ?? code}); install wasm-pack and the wasm32-unknown-unknown Rust target`));
      });
    });
  }

  return {
    name: 'spelunky',
    enforce: 'pre',
    config() {
      // SvelteKit must discover these public files before its prerender crawl.
      const notices = `${root}/web/public/assets`;
      mkdirSync(notices, { recursive: true });
      for (const name of ['LICENSE', 'ORIGINAL_README.txt']) {
        copyFileSync(`${root}/assets/${name}`, `${notices}/${name}`);
      }
    },
    configResolved(resolved) { config = resolved; },
    async buildStart() {
      // SvelteKit builds the server first, then reuses its Wasm for the client.
      if (config.command === 'serve' || config.build.ssr) await (wasmBuild ??= buildWasm());
    },
    resolveId(id) { if (id === virtualId) return resolvedId; },
    async load(id) {
      if (id !== resolvedId) return;
      await wasmBuild;
      return `
        import init, { start } from ${JSON.stringify(`${wasmPackage}/spelunky.js`)};
        import wasmUrl from ${JSON.stringify(`${wasmPackage}/spelunky_bg.wasm?url`)};
        export { start };
        export default () => init({ module_or_path: wasmUrl });
      `;
    },
    configureServer(server) {
      server.watcher.add([...sourceDirectories, ...cargoFiles]);
    },
    async handleHotUpdate({ file, server }) {
      const path = normalizePath(file);
      // Generated modules are invalidated together after compilation, never hot-swapped.
      if (path.startsWith(`${wasmPackage}/`)) return [];
      if (isWasmInput(path)) {
        // Serialize edits so a change arriving during compilation is not missed.
        wasmBuild = Promise.resolve(wasmBuild).catch(() => undefined).then(buildWasm);
        await wasmBuild;
        server.moduleGraph.invalidateAll();
      }
      // The Rust event loop owns its canvas for the lifetime of the page.
      server.ws.send({ type: 'full-reload' });
      return [];
    },
  };
}

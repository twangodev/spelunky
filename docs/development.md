# Development

Run commands from the repository root. CI uses Rust 1.98.0, Node.js 24, Bun 1.4.0, and wasm-pack 0.15.0.

## Code map

| Path | Owns |
| --- | --- |
| [crates/core](../crates/core) | The 30 Hz simulation, procedural generation, custom level format, editor state, and deterministic replays. `Game::step` advances one tick. |
| [crates/app](../crates/app) | Native and browser hosts, including input, audio, storage, editor UI, frame timing, and rendering. |
| [crates/tools](../crates/tools) | CLI for replaying inputs, inspecting generated rooms, and validating levels. |
| [web](../web) | SvelteKit page, Wasm build integration, and Cloudflare configuration. |
| [tools](../tools) | Bun scripts for exporting Classic resources and auditing source coverage. |

For tick order, room transitions, and compatibility requirements, see [Runtime and data formats](runtime.md).

## Run

On Ubuntu or Debian, install the development libraries and run from a graphical session.

```sh
sudo apt-get install libasound2-dev libudev-dev pkg-config libxkbcommon-dev libwayland-dev libx11-dev libxrandr-dev libxi-dev
cargo run -p spelunky --locked
```

For a browser build, install Node.js and Bun first.

```sh
rustup target add wasm32-unknown-unknown
cargo install wasm-pack --version 0.15.0 --locked
bun install --frozen-lockfile
bun run dev
```

The dev server listens on `http://127.0.0.1:5173` by default. `bun run build` verifies assets, runs web tests and type checks, then writes the static site to `web/dist/`. Vite invokes wasm-pack and places its intermediate output in `target/web-pkg/`.

## Verify changes

```sh
cargo fmt --all -- --check
cargo test --workspace --locked
bun run test:tools
bun run coverage:check
cargo check -p spelunky --lib --target wasm32-unknown-unknown --locked
bun run build
```

CI runs the core and tools tests in 16 shards. On pushes to `main`, it deploys to Cloudflare after the native and web jobs pass. The workflow also uploads the Linux build and static web output. [GitHub Actions workflow](../.github/workflows/ci.yml)

After moving or changing gameplay handlers, regenerate the source inventory with `bun tools/audit_coverage.ts`. It records the handler and source locations used in audits. Gameplay tests check runtime behavior. For original asset provenance and source extraction, see the [Classic reference](../references/README.md).

## Diagnostics

```sh
cargo run -p spelunky-tools --locked -- generate 42 5 black_market
cargo run -p spelunky-tools --locked -- replay 42 600 classic
```

Replays report the final simulation state hash. Compare results from the same revision, seed, rules, and inputs. `replay-file` accepts recorded tick inputs.

The browser smoke suite runs separately from CI. It needs Playwright and browser binaries, a fresh `bun run build` output, and `cargo build -p spelunky-tools --locked`. Point `PLAYWRIGHT_MODULE` at the installed Playwright `index.mjs` and run `node tests/browser/smoke.mjs`. By default, it runs Chromium, Firefox, and WebKit and writes results under `artifacts/browser/`. [Browser smoke suite](../tests/browser/smoke.mjs)

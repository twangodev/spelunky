# Development

Run commands from the repository root. See [CI](../.github/workflows/ci.yml) for toolchain versions.

## Run

Install Rust and run from a graphical session. The package command applies to Ubuntu and Debian.

```sh
sudo apt-get install libasound2-dev libudev-dev pkg-config libxkbcommon-dev libwayland-dev libx11-dev libxrandr-dev libxi-dev
cargo run -p spelunky --locked
```

For the browser, install Rust, Node.js, and Bun.

```sh
rustup target add wasm32-unknown-unknown
cargo install wasm-pack --version 0.15.0 --locked
bun install --frozen-lockfile
bun run dev
```

Open <http://127.0.0.1:5173>. `bun run build` writes the static site to `web/dist/`.

## Verify changes

```sh
cargo fmt --all -- --check
cargo check --workspace --all-targets --locked
cargo check -p spelunky --lib --target wasm32-unknown-unknown --locked
bun install --frozen-lockfile
bun run assets:verify
bun run coverage:check
```

Run `cargo test --workspace --locked` and `bun run test:tools` for the test suites. The production web build (`bun run build`) also runs the web tests.

Core integration tests share a binary per gameplay area. Register each new module in its suite’s `main.rs`. To run just the action gating cases, use `cargo test --locked -p spelunky-core --test controls action_gating::`.

Run `bun tools/audit_coverage.ts` after changing handler registrations. The checked-in inventory uses schema 2 and preserves handler modules, kinds, order and multiplicity. Every run validates the current source lines.

For a numbered report in schema 1, run `bun tools/audit_coverage.ts --output /tmp/coverage.json`. Use `--inventory PATH` for a separate schema 2 snapshot. Add `--check` to either command to verify that exact file.

[Classic source and assets](../references/README.md)

## Diagnostics

```sh
cargo run -p spelunky-tools --locked -- generate 42 5 black_market
cargo run -p spelunky-tools --locked -- replay 42 600 classic
```

Compare replay hashes with the same revision, seed, rules, view extent, and inputs. `replay-file` reads recorded ticks.

Install Playwright and its browsers for smoke tests. From the same revision, run `bun run build`, `cargo build -p spelunky-tools --locked`, then `node tests/browser/smoke.mjs`. Set `PLAYWRIGHT_MODULE` to Playwright's `index.mjs` if Node needs the module path. [Smoke runner](../tests/browser/smoke.mjs)

## Compatibility

- Keep input edges on the 30 Hz simulation tick and preserve Classic's callback order. Callbacks change which instances later phases can see. Draw snapshots precede Animation, and interpolation stays in presentation. [Dispatcher](../crates/core/src/dispatcher.rs) · [Input](../crates/app/src/input.rs)
- Use the room-entry method for the intended transition. Linked levels retain carry state and reset dispatch and render history. [Room entry](../crates/core/src/game/rooms.rs)
- Keep legacy flat level keys and deliberately unbound actions when migrating profiles. Unreadable profiles stay write-protected. [Profile storage](../crates/app/src/storage.rs)
- Unversioned replays use SplitMix and numeric seeds. Versioned replays preserve full seeds as decimal strings, and version 2 records view changes that affect instance activation. [Replay format](../crates/core/src/replay.rs)

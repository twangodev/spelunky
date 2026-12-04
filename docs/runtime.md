# Runtime and data formats

## One tick

Native `run()` and Wasm `start()` enter the same app host. The host handles the window, focus, pause, and input devices. Its fixed clock determines how many 30 Hz simulation ticks are due on each frame. Input tracks held controls and consumes press and release edges on simulation ticks. Keep that distinction when changing focus, pause, or controller routing. [App entry points](../crates/app/src/lib.rs) · [Host](../crates/app/src/host.rs) · [Clock](../crates/app/src/timing.rs) · [Input](../crates/app/src/input.rs)

`Game::step` normalizes input and handles the opening and ending state machines. The dispatcher runs the live room through Begin Step, alarms, keyboard events, Step, motion, Outside Room, collisions, End Step, Draw, and Animation. The order matters. A callback can create, destroy, or deactivate an instance that a later callback would otherwise find. [Simulation](../crates/core/src/game.rs) · [Dispatcher](../crates/core/src/dispatcher.rs)

The Draw phase captures the state visible before Animation callbacks. The scene reads that snapshot through `Game::presentation()` and interpolates between ticks. When fixing a visual defect, check the snapshot and interpolation before moving a gameplay update into rendering. [Presentation state](../crates/core/src/model.rs) · [Scene](../crates/app/src/scene.rs)

## Room changes

Campaign progression and room installation live in the core. `Game::next_level` advances the campaign. `load_custom` starts a custom run, `continue_custom` follows a level link, and `load_custom_editor_test` handles the editor's test run. The host resolves files, loads profile state, and switches screens. Use the entry point that owns the transition so linked levels keep their intended carry state and a newly entered room starts with its own dispatch and rendering history. [Room entry points](../crates/core/src/game.rs) · [Progression](../crates/core/src/progression.rs) · [Custom level I/O](../crates/app/src/editor_io.rs)

## Compatibility

- **Profiles.** `SaveData::from_json` migrates older saves and keeps existing remaps, including deliberately unbound actions. Native saves use a temporary file and rename. Browser saves use local storage. A save that fails to load is protected from replacement until the player explicitly resets it. Exercise loading and rewriting older data when changing settings, records, or catalog keys. [Profile storage](../crates/app/src/storage.rs)
- **Levels.** The codec handles Classic's Windows-1252 text, legacy count fields, and door and sign record order. The app owns filenames, catalog lookup, and storage. Version 2 profiles support nested level keys. Keep the decoder's flat-key migration for older profiles. [Level codec](../crates/core/src/level/codec.rs) · [Level editor](editor.md)
- **Replays.** Replaying a run requires the RNG algorithm, simulation version, seed, rules, and exact tick inputs. Version 2 recordings also store the logical view extent and changes before specific frames, since the view affects instance activation. Unversioned recordings use a numeric seed with SplitMix. Versioned recordings use decimal strings to preserve the full seed in JavaScript. [Replay parser and runner](../crates/core/src/replay.rs)

## Reproduce a change

Replay the same inputs on the same revision to compare simulation state. For room generation or lifecycle changes, exercise the actual entry and tick sequence, since a direct edit to the final state skips dispatcher order, RNG consumption, and carry-over. Keep the seed and rules with any regression fixture. The campaign suite includes input-driven segments and positioned transitions that cover different parts of the runtime. [Campaign tests](../crates/core/tests/campaign.rs)

Use the browser smoke suite when the change depends on browser event delivery, persistence, audio, or rendering. It compares the Wasm bytes loaded by replay diagnostics with the Wasm bytes served by the site bundle. Build both from the revision under review. [Smoke suite](../tests/browser/smoke.mjs) · [Build and test commands](development.md)

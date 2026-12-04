# Level editor

Press **F2** from the title and enter a level name. An existing name opens that level. A new name starts an empty level.

| Action | Control |
| --- | --- |
| Paint or erase | Left or right mouse button |
| Pan | Arrow keys |
| Pick a palette | **1** Blocks, **2** Enemies, **3** Traps, **4** Items |
| Cycle palette entries | **A** / **S** or mouse wheel |
| Edit level metadata | **M**, then **Tab** to move between fields |
| Edit a sign or door target | **E** over the tile |
| Undo or redo | **Ctrl+Z** / **Ctrl+Y** |
| Test the current level | **F5** or **TEST** |
| Import a `.lvl` | Drop the file on Linux or press **Ctrl+I** in the browser |
| Export a `.lvl` | **Ctrl+E** |
| Save edits | **Ctrl+S** |

On Linux, Save writes to `levels/` and Export creates a new file in the working directory. In the browser, Save updates the site's local catalog and Export downloads a file. Press **F3** from the title to open the custom level list.

## Classic files

A Classic `.lvl` stores a 40 × 32 map in Windows-1252. Entrances (`@`) and exits (`X`) share one sequence of door records in row order. Signs (`I`) have their own sequence. Import also accepts a UTF-8 BOM, and export uses Classic's format. [Level codec](../crates/core/src/level/codec.rs)

```sh
cargo run -p spelunky-tools --locked -- validate-level levels/example.lvl
```

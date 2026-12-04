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
| Import or export a `.lvl` | **Ctrl+I** / **Ctrl+E** |
| Save edits | **Ctrl+S** |

On Linux, Save writes to the `levels/` catalog and Export creates a file in the working directory. In the browser, Save updates that site's local catalog and Export downloads a file. Use Export to share a level. Press **F3** from the title to open the custom level list.

## Classic files

A `.lvl` stores a 40 × 32 map, author, music, starting life, bombs, ropes, and the next level name. Door and sign records follow the metadata. Door records correspond to entrances (`@`) and exits (`X`) together in row order. Sign records follow the same order for `I` tiles.

Classic files use Windows-1252. The importer also accepts files marked with a UTF-8 BOM and handles Classic's old writer quirks. The editor exports Windows-1252 for use in Classic. [Level codec](../crates/core/src/level/codec.rs)

```sh
cargo run -p spelunky-tools --locked -- validate-level levels/example.lvl
```

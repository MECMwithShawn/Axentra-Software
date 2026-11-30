# Axentra Space

A native Linux disk usage viewer for the Axentra suite, built with Rust and egui.

- Parallel scan (rayon) that counts allocated blocks, counts hard links once and stays on one filesystem.
- Size-sorted folder tree with % of parent, a file-type table, and a squarified cushion treemap. Clicking the treemap selects the file in the tree.
- Open, Show folder, Copy path, Move to Trash (`gio trash`, after asking).

The allocated-size card measures the scan target. Filesystem capacity shows the entire volume, including the space available to your user. Drag the dividers to resize the tables and treemap. Select a row or a tile to inspect its path and enable file actions.

Run `axentra-space [PATH]` to scan a path. The default target is your home folder.

Build offline with `cargo build --release --offline` and run the tests with `cargo test --release --offline`. Use `packaging/build-deb.sh 2 ../space-linux` to create the 0.1.1-2 Debian package.

## Cleanup tab (0.1.2)
Lists rebuildable items found in the last scan: Rust build output (`target/` with a valid `CACHEDIR.TAG`), other tagged caches, `node_modules`, `__pycache__`, `~/.cache/pip` and the Trash. Nothing is selected by default; click rows or a category chip, then **Delete**. A confirm dialog lists every item; each is re-checked on disk right before it's deleted (still a real folder, still matches its rule). Deletion is permanent (it frees space; the Trash wouldn't). `~/.cache/axentra` is never offered.

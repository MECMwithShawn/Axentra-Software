<img src="logo.png" alt="Axentra Space logo" width="96" align="right">

# Axentra Space

A WinDirStat-style disk usage viewer for Zorin OS / Linux, written in Rust (eframe/egui). Version **0.1.3** (Linux .deb built locally; no published release).

![Overview](screenshots/overview.png)

- **Fast scan:** parallel walk that counts allocated blocks, counts hard links once and stays on one filesystem. About 3 million files in under 3 seconds with a warm cache.
- **Overview:** size-sorted folder tree, file-type table, and a cushion treemap. Clicking the treemap selects the file in the tree. Open, Show folder, Copy path, and Move to Trash (asks first; uses `gio trash`).
- **Cleanup tab:** lists rebuildable items from the last scan: Rust build output (`target/` with a valid `CACHEDIR.TAG`), other tagged caches, `node_modules`, `__pycache__`, the pip cache and the Trash. Nothing is pre-selected. A confirm dialog lists every item, and each one is re-checked on disk right before it is permanently deleted.

![Cleanup](screenshots/cleanup.png)

## Build

```sh
cd source
cargo test --release
packaging/build-deb.sh <revision> <outdir>   # axentra-space_<version>-<revision>_amd64.deb
```

The package installs to `/opt/axentra/space`, adds a menu entry, and registers with Axentra Command (`space`, accent `#4FC3A1`).

## Testing

Unit tests cover the scan, treemap layout and cleanup rules. GUI checks ran on private X11 and nested Wayland displays with disposable files, and the installed package has been run on Zorin OS GNOME.

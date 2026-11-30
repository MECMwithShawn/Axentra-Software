//! Cleanup tab: rebuildable items found in the finished scan, deleted only after confirmation.
use super::*;
use egui::{Align2, Frame, Id, Rect, RichText, Ui, pos2};
use std::ffi::OsStr;
use std::fs;

const CACHEDIR_SIGNATURE: &[u8] = b"Signature: 8a477f597d28d172789f06886806bc55";
const ROW: f32 = 30.0;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    RustBuild,
    TaggedCache,
    NodeModules,
    PyCache,
    PipCache,
    Trash,
}

impl Kind {
    pub const ALL: [Kind; 6] = [
        Kind::RustBuild,
        Kind::TaggedCache,
        Kind::NodeModules,
        Kind::PyCache,
        Kind::PipCache,
        Kind::Trash,
    ];
    pub fn name(self) -> &'static str {
        match self {
            Kind::RustBuild => "Rust build output",
            Kind::TaggedCache => "Tagged cache",
            Kind::NodeModules => "Node packages",
            Kind::PyCache => "Python bytecode",
            Kind::PipCache => "pip cache",
            Kind::Trash => "Trash",
        }
    }
    pub fn note(self) -> &'static str {
        match self {
            Kind::RustBuild => "Cargo rebuilds it on the next build",
            Kind::TaggedCache => "Marked by its program as safe to delete",
            Kind::NodeModules => "Comes back with npm install",
            Kind::PyCache => "Python recreates it when the code runs",
            Kind::PipCache => "Downloads again when needed",
            Kind::Trash => "Empties the Trash for good",
        }
    }
    fn color(self) -> Color32 {
        match self {
            Kind::RustBuild => Color32::from_rgb(240, 150, 90),
            Kind::TaggedCache => Color32::from_rgb(120, 170, 240),
            Kind::NodeModules => Color32::from_rgb(140, 200, 100),
            Kind::PyCache => Color32::from_rgb(240, 210, 90),
            Kind::PipCache => Color32::from_rgb(190, 140, 240),
            Kind::Trash => Color32::from_rgb(160, 175, 190),
        }
    }
}

fn items(n: usize) -> String {
    if n == 1 { "1 item".into() } else { format!("{n} items") }
}

pub struct Item {
    pub node: u32,
    pub kind: Kind,
    pub path: PathBuf,
    pub size: u64,
    pub picked: bool,
}

/// Folders the user asked to keep, never offered.
fn excluded(path: &Path, home: &Path) -> bool {
    path.starts_with(home.join(".cache/axentra"))
}

fn has_child(tree: &Tree, i: u32, name: &str) -> bool {
    tree.children(i)
        .any(|c| &*tree.nodes[c as usize].name == OsStr::new(name))
}

/// Walks the scan for rebuildable folders; a match is not searched further.
pub fn find(tree: &Tree, home: &Path) -> Vec<Item> {
    let pip = home.join(".cache/pip");
    let trash = home.join(".local/share/Trash");
    let mut out = Vec::new();
    let mut stack: Vec<u32> = tree.children(0).collect();
    while let Some(i) = stack.pop() {
        let n = &tree.nodes[i as usize];
        if !n.is_dir() || n.size == 0 {
            continue;
        }
        let name = &*n.name;
        let path = tree.path(i);
        if excluded(&path, home) {
            continue;
        }
        let kind = if path == pip {
            Some(Kind::PipCache)
        } else if path == trash {
            Some(Kind::Trash)
        } else if has_child(tree, i, "CACHEDIR.TAG") {
            Some(if name == "target" { Kind::RustBuild } else { Kind::TaggedCache })
        } else if name == "node_modules" {
            Some(Kind::NodeModules)
        } else if name == "__pycache__" {
            Some(Kind::PyCache)
        } else {
            None
        };
        match kind {
            Some(kind) => out.push(Item { node: i, kind, path, size: n.size, picked: false }),
            None => stack.extend(tree.children(i)),
        }
    }
    out.sort_by(|a, b| b.size.cmp(&a.size));
    out
}

/// Re-checks an item on disk right before deleting it.
pub fn still_matches(path: &Path, kind: Kind, home: &Path) -> Result<(), String> {
    if path.components().count() < 3 || path == home || excluded(path, home) {
        return Err("refused: protected location".into());
    }
    let md = fs::symlink_metadata(path).map_err(|e| e.to_string())?;
    if !md.is_dir() {
        return Err("no longer a folder".into());
    }
    let name = path.file_name().unwrap_or_default();
    let ok = match kind {
        Kind::RustBuild | Kind::TaggedCache => fs::read(path.join("CACHEDIR.TAG"))
            .map(|b| b.starts_with(CACHEDIR_SIGNATURE))
            .unwrap_or(false),
        Kind::NodeModules => name == "node_modules",
        Kind::PyCache => name == "__pycache__",
        Kind::PipCache => path == home.join(".cache/pip"),
        Kind::Trash => path == home.join(".local/share/Trash"),
    };
    if ok { Ok(()) } else { Err("no longer matches its cleanup rule".into()) }
}

/// Deletes one item. The Trash keeps its folders and loses their contents.
pub fn delete(path: &Path, kind: Kind, home: &Path) -> Result<(), String> {
    still_matches(path, kind, home)?;
    if kind == Kind::Trash {
        for sub in ["files", "info", "expunged"] {
            let Ok(rd) = fs::read_dir(path.join(sub)) else { continue };
            for e in rd.flatten() {
                let p = e.path();
                let r = if e.file_type().is_ok_and(|t| t.is_dir()) {
                    fs::remove_dir_all(&p)
                } else {
                    fs::remove_file(&p)
                };
                r.map_err(|err| format!("{}: {err}", p.display()))?;
            }
        }
        return Ok(());
    }
    // remove_dir_all never follows symlinks inside the folder.
    fs::remove_dir_all(path).map_err(|e| e.to_string())
}

pub struct Deleting {
    pub rx: mpsc::Receiver<(u32, Result<(), String>)>,
    pub total: usize,
    pub done: usize,
    pub freed: u64,
    pub failed: Vec<String>,
}

#[derive(Default)]
pub struct CleanupState {
    pub items: Vec<Item>,
    pub found: bool,
    pub confirm: bool,
    pub deleting: Option<Deleting>,
}

impl App {
    fn ensure_cleanup_list(&mut self) {
        if self.cleanup.found {
            return;
        }
        if let Some(t) = &self.tree {
            self.cleanup.items = find(t, &home_dir());
            self.cleanup.found = true;
        }
    }

    pub(super) fn poll_cleanup(&mut self) {
        let Some(d) = &mut self.cleanup.deleting else { return };
        let mut removed = Vec::new();
        while let Ok((node, result)) = d.rx.try_recv() {
            d.done += 1;
            let item = self.cleanup.items.iter().find(|it| it.node == node);
            match result {
                Ok(()) => {
                    if let Some(it) = item {
                        d.freed += it.size;
                        removed.push((node, it.kind));
                    }
                }
                Err(e) => d.failed.push(format!(
                    "{} — {e}",
                    item.map(|it| display_path(&it.path).into_owned()).unwrap_or_default()
                )),
            }
        }
        if let Some(t) = &mut self.tree {
            for &(node, kind) in &removed {
                if kind == Kind::Trash {
                    let subs: Vec<u32> = t.children(node).collect();
                    for s in subs {
                        let kids: Vec<u32> = t.children(s).collect();
                        for k in kids {
                            t.remove(k);
                        }
                    }
                } else {
                    t.remove(node);
                }
            }
        }
        if !removed.is_empty() {
            self.cleanup.items.retain(|it| !removed.iter().any(|r| r.0 == it.node));
            self.map_dirty = true;
            self.rows_dirty = true;
            self.selected = None;
        }
        let d = self.cleanup.deleting.as_ref().unwrap();
        if d.done >= d.total {
            let d = self.cleanup.deleting.take().unwrap();
            self.toast = Some((format!("Freed {}", human(d.freed)), Instant::now()));
            if !d.failed.is_empty() {
                self.error = Some(format!(
                    "{} not deleted: {}",
                    items(d.failed.len()),
                    d.failed.join("; ")
                ));
            }
        }
    }

    fn start_delete(&mut self) {
        let jobs: Vec<(u32, PathBuf, Kind)> = self
            .cleanup
            .items
            .iter()
            .filter(|it| it.picked)
            .map(|it| (it.node, it.path.clone(), it.kind))
            .collect();
        if jobs.is_empty() {
            return;
        }
        let (tx, rx) = mpsc::channel();
        let home = home_dir();
        let total = jobs.len();
        std::thread::spawn(move || {
            for (node, path, kind) in jobs {
                let _ = tx.send((node, delete(&path, kind, &home)));
            }
        });
        self.cleanup.deleting = Some(Deleting { rx, total, done: 0, freed: 0, failed: Vec::new() });
    }

    pub(super) fn cleanup_view(&mut self, ui: &mut Ui, r: Rect) {
        self.ensure_cleanup_list();
        panel(ui, r);
        let header_y = r.top() + 21.0;
        glyph(ui, Glyph::Broom, pos2(r.left() + 21.0, header_y), ACCENT);
        text(ui, pos2(r.left() + 38.0, header_y), "Cleanup", semibold(15.0), INK);
        let picked: u64 = self.cleanup.items.iter().filter(|i| i.picked).map(|i| i.size).sum();
        let count = self.cleanup.items.iter().filter(|i| i.picked).count();
        let busy = self.cleanup.deleting.is_some();

        // Delete button + progress on the header row.
        let del = Rect::from_min_size(pos2(r.right() - 190.0, r.top() + 8.0), vec2(180.0, 26.0));
        let del_label = if count == 0 { "Delete selected".to_string() } else { format!("Delete {} ({})", count, human(picked)) };
        if button(ui, del, &del_label, Skin::Danger, count > 0 && !busy).clicked() {
            self.cleanup.confirm = true;
        }
        if let Some(d) = &self.cleanup.deleting {
            ui.painter().text(
                pos2(del.left() - 12.0, header_y),
                Align2::RIGHT_CENTER,
                format!("Deleting {}/{} · {} freed", d.done, d.total, human(d.freed)),
                regular(12.0),
                ACCENT,
            );
            ui.ctx().request_repaint_after(Duration::from_millis(100));
        }

        // Category chips: totals, and a click selects/clears that category.
        let mut x = r.left() + 14.0;
        let chip_y = r.top() + 44.0;
        for kind in Kind::ALL {
            let (n, bytes) = self
                .cleanup
                .items
                .iter()
                .filter(|i| i.kind == kind)
                .fold((0, 0u64), |a, i| (a.0 + 1, a.1 + i.size));
            if n == 0 {
                continue;
            }
            let all = self.cleanup.items.iter().filter(|i| i.kind == kind).all(|i| i.picked);
            let label = format!("{}  {}  ·  {}", kind.name(), human(bytes), n);
            let w = ui.painter().layout_no_wrap(label.clone(), semibold(12.0), INK).size().x + 34.0;
            if x + w > r.right() - 14.0 {
                break;
            }
            let chip = Rect::from_min_size(pos2(x, chip_y), vec2(w, 28.0));
            let resp = ui.interact(chip, Id::new(("chip", kind as u8)), Sense::click());
            let fill = if all { TINT } else if resp.hovered() { SURFACE_HOVER } else { SURFACE };
            ui.painter().rect(chip, 14, fill, Stroke::new(1.0, if all { ACCENT } else { LINE }), StrokeKind::Inside);
            ui.painter().circle_filled(pos2(chip.left() + 14.0, chip.center().y), 4.0, kind.color());
            text(ui, pos2(chip.left() + 24.0, chip.center().y), &label, semibold(12.0), INK);
            let resp = resp.on_hover_text(kind.note()).on_hover_cursor(egui::CursorIcon::PointingHand);
            if resp.clicked() && !busy {
                for i in self.cleanup.items.iter_mut().filter(|i| i.kind == kind) {
                    i.picked = !all;
                }
            }
            x = chip.right() + 8.0;
        }

        let list = Rect::from_min_max(pos2(r.left() + 7.0, chip_y + 38.0), r.max - vec2(7.0, 6.0));
        let mut ui = child(ui, "cleanup-list", list);
        if self.cleanup.items.is_empty() {
            ui.painter().text(list.center(), Align2::CENTER_CENTER, "Nothing to clean up in this scan.", semibold(15.0), MUTED);
            return;
        }
        ui.spacing_mut().item_spacing.y = 0.0;
        let w = list.width() - 10.0;
        let mut toggle = None;
        let mut open = None;
        egui::ScrollArea::vertical().id_salt("cleanup").auto_shrink([false, false]).show_rows(
            &mut ui,
            ROW,
            self.cleanup.items.len(),
            |ui, range| {
                for idx in range {
                    let it = &self.cleanup.items[idx];
                    let (row, resp) = ui.allocate_exact_size(vec2(w, ROW), Sense::click());
                    let p = ui.painter();
                    if it.picked {
                        p.rect_filled(row, 4, TINT);
                    } else if resp.hovered() {
                        p.rect_filled(row, 4, SURFACE_HOVER);
                    }
                    let cy = row.center().y;
                    let bx = Rect::from_center_size(pos2(row.left() + 16.0, cy), vec2(14.0, 14.0));
                    p.rect(bx, 3, if it.picked { ACCENT } else { SURFACE }, Stroke::new(1.2, if it.picked { ACCENT } else { DIM }), StrokeKind::Inside);
                    if it.picked {
                        p.line(vec![bx.left_center() + vec2(3.0, 0.0), bx.center_bottom() + vec2(-1.0, -3.5), bx.right_top() + vec2(-3.0, 3.5)], Stroke::new(1.8, CANVAS));
                    }
                    p.circle_filled(pos2(row.left() + 38.0, cy), 4.0, it.kind.color());
                    label(ui, Rect::from_min_size(pos2(row.left() + 50.0, row.top()), vec2(140.0, ROW)), it.kind.name(), regular(12.5), SOFT);
                    let path_r = Rect::from_min_max(pos2(row.left() + 196.0, row.top()), pos2(row.right() - 100.0, row.bottom()));
                    label(ui, path_r, &display_path(&it.path), regular(12.5), INK);
                    ui.painter().text(pos2(row.right() - 10.0, cy), Align2::RIGHT_CENTER, human(it.size), semibold(12.5), INK);
                    let resp = resp.on_hover_text(format!("{}\n{}\nDouble-click to open the folder", display_path(&it.path), it.kind.note()));
                    if resp.double_clicked() {
                        open = Some(it.path.clone());
                    } else if resp.clicked() {
                        toggle = Some(idx);
                    }
                }
            },
        );
        if let Some(i) = toggle
            && !busy
        {
            self.cleanup.items[i].picked ^= true;
        }
        if let Some(p) = open {
            let _ = std::process::Command::new("xdg-open").arg(p).spawn();
        }
    }

    pub(super) fn cleanup_confirm(&mut self, ui: &mut Ui) {
        if !self.cleanup.confirm {
            return;
        }
        let picked: Vec<&Item> = self.cleanup.items.iter().filter(|i| i.picked).collect();
        let bytes: u64 = picked.iter().map(|i| i.size).sum();
        let mut go = false;
        let dialog = egui::Modal::new(Id::new("cleanup-confirm"))
            .frame(Frame::new().fill(SURFACE).stroke(Stroke::new(1.0, LINE)).corner_radius(10).inner_margin(20))
            .show(ui.ctx(), |ui| {
                ui.set_width(440.0);
                ui.label(RichText::new(format!("Permanently delete {}?", items(picked.len()))).font(semibold(20.0)).color(INK));
                ui.add_space(8.0);
                ui.label(RichText::new(format!("Frees about {}. This skips the Trash and can't be undone.", human(bytes))).color(INK));
                ui.add_space(8.0);
                egui::ScrollArea::vertical().max_height(150.0).show(ui, |ui| {
                    for it in &picked {
                        ui.label(RichText::new(format!("{}  ·  {}", display_path(&it.path), human(it.size))).font(regular(12.0)).color(SOFT));
                    }
                });
                ui.add_space(8.0);
                ui.label(RichText::new("Each item is checked again just before it is deleted.").color(MUTED));
                ui.add_space(16.0);
                let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), 31.0), Sense::hover());
                let yes = row.with_min_x(row.right() - 150.0);
                let cancel = Rect::from_min_size(pos2(yes.left() - 78.0, row.top()), vec2(70.0, row.height()));
                if button(ui, cancel, "Cancel", Skin::Plain, true).clicked() {
                    ui.close();
                }
                go = button(ui, yes, "Delete permanently", Skin::Danger, true).clicked();
            });
        if go {
            self.cleanup.confirm = false;
            self.start_delete();
        } else if dialog.should_close() {
            self.cleanup.confirm = false;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_and_deletes_only_matching_folders() {
        let base = std::env::temp_dir().join(format!("axspace-clean-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let home = base.join("home");
        let proj = home.join("proj");
        fs::create_dir_all(proj.join("target/release")).unwrap();
        fs::write(proj.join("target/CACHEDIR.TAG"), [CACHEDIR_SIGNATURE, b"\n"].concat()).unwrap();
        fs::write(proj.join("target/release/app"), vec![1u8; 50_000]).unwrap();
        fs::create_dir_all(proj.join("src/__pycache__")).unwrap();
        fs::write(proj.join("src/__pycache__/m.pyc"), vec![1u8; 9000]).unwrap();
        fs::write(proj.join("src/main.rs"), b"fn main(){}").unwrap();
        fs::create_dir_all(home.join(".cache/axentra/onedrive")).unwrap();
        fs::write(home.join(".cache/axentra/onedrive/CACHEDIR.TAG"), CACHEDIR_SIGNATURE).unwrap();
        fs::write(home.join(".cache/axentra/onedrive/f"), vec![1u8; 9000]).unwrap();
        // A "target" folder without the tag is someone's data, not a build folder.
        fs::create_dir_all(home.join("notes/target")).unwrap();
        fs::write(home.join("notes/target/plan.txt"), vec![1u8; 9000]).unwrap();

        let tree = scan::scan(&home, &Progress::default()).unwrap();
        let items = find(&tree, &home);
        let kinds: Vec<_> = items.iter().map(|i| (i.kind, i.path.clone())).collect();
        assert_eq!(items.len(), 2, "{kinds:?}");
        assert!(kinds.contains(&(Kind::RustBuild, proj.join("target"))));
        assert!(kinds.contains(&(Kind::PyCache, proj.join("src/__pycache__"))));

        // A tag removed after the scan blocks the delete.
        fs::remove_file(proj.join("target/CACHEDIR.TAG")).unwrap();
        assert!(delete(&proj.join("target"), Kind::RustBuild, &home).is_err());
        assert!(proj.join("target/release/app").exists());
        delete(&proj.join("src/__pycache__"), Kind::PyCache, &home).unwrap();
        assert!(!proj.join("src/__pycache__").exists() && proj.join("src/main.rs").exists());
        fs::remove_dir_all(&base).unwrap();
    }
}

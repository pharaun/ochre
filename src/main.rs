use std::collections::HashSet;
use std::ffi::OsStr;
use std::iter;
use std::path::Path;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread::Builder;

use eframe::egui;

use pollster::FutureExt as _;
use rfd::AsyncFileDialog;

pub mod folder;
pub mod folder_ui;
pub mod ui;

use crate::folder::*;
use crate::folder_ui::*;
use crate::ui::*;

const KEY_ROOTS: &str = "roots";

fn main() -> eframe::Result {
    // CLI arg for ochre roots
    let extra_roots: Vec<PathBuf> = std::env::args_os().skip(1).map(PathBuf::from).collect();

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("ochre")
            .with_inner_size([1400.0, 900.0])
            .with_min_inner_size([800.0, 500.0]),
        ..Default::default()
    };

    eframe::run_native(
        "ochre",
        options,
        Box::new(move |cc| {
            let mut app = OchreApp::new(cc, extra_roots);
            app.scan_all(&cc.egui_ctx);
            Ok(Box::new(app))
        }),
    )
}

// The top level App is ran in a few modes:
// Browse - browing through the root to view thumbnails
// Decide - Deciding how to dispose of a image
#[derive(Clone, Copy, PartialEq, Eq)]
enum AppMode {
    Browse,
    Decide,
}

enum RootsAction {
    Refresh,
    // TODO: add what was selected in a rfd picker
    Add,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct Location {
    id: RootId,
    // "" = the root itself
    rel: PathBuf,
}

impl Location {
    fn from_full(roots: &Vec<(RootId, PathBuf)>, full: &Path) -> Option<Self> {
        // We don't know the root assocated, iterate through the roots and find the matching one
        for (id, path) in roots.iter() {
            if let Ok(rel) = full.strip_prefix(path).map(|p| p.to_path_buf()) {
                return Some(Self { id: *id, rel });
            }
        }
        None
    }

    fn full_path(&self, roots: &Vec<(RootId, PathBuf)>) -> Option<PathBuf> {
        let Some(root) = roots.iter().find(|(id, _)| *id == self.id) else {
            eprintln!("Stale id: {:?}", self.id);
            return None;
        };
        if self.rel.as_os_str().is_empty() {
            Some(root.1.clone())
        } else {
            Some(root.1.join(&self.rel))
        }
    }

    // Root first as one piece, rest per folder
    fn crumbs<'a>(&'a self, roots: &'a Vec<(RootId, PathBuf)>) -> impl Iterator<Item = &'a OsStr> {
        let Some((_, root)) = roots.iter().find(|(id, _)| *id == self.id) else {
            panic!("Failable iter here");
        };
        iter::once(root.as_os_str()).chain(self.rel.iter())
    }
}

type ScanResult = (RootId, std::io::Result<Scan>);

struct OchreApp {
    mode: AppMode,

    // Sub-mode views
    //browse: Browse,
    left_expanded: bool,

    // TODO: See if we can't simplify this set of state
    roots: Vec<(RootId, PathBuf)>,
    tree: FolderTree,
    view: FolderTreeView,
    gallery_folder: Option<Location>,

    // Scanner
    scanning: HashSet<RootId>,
    tx: Sender<ScanResult>,
    rx: Receiver<ScanResult>,

    // Picker
    ptx: Sender<Option<PathBuf>>,
    prx: Receiver<Option<PathBuf>>,
    //decide: Decide,
}

impl OchreApp {
    fn new(cc: &eframe::CreationContext<'_>, extra_roots: Vec<PathBuf>) -> Self {
        apply_theme(&cc.egui_ctx);

        // Load stored values from egui storage
        let mut roots: Vec<(RootId, PathBuf)> = load(cc.storage, KEY_ROOTS).unwrap_or_default();

        // Just generate new ids, since when we add it into the tree it will drop any
        // duplicate root paths
        for r in &extra_roots {
            roots.push((RootId::generate(), r.clone()));
        }

        let (tx, rx) = channel();
        let (ptx, prx) = channel();

        let mut tree = FolderTree::default();
        for (id, path) in &roots {
            tree.add_root(*id, path.clone());
        }

        Self {
            mode: AppMode::Browse,
            left_expanded: true,
            roots,
            tree,
            view: FolderTreeView::new("roots"),
            gallery_folder: None,
            scanning: HashSet::new(),
            tx,
            rx,
            ptx,
            prx,
        }
    }

    fn topbar(&mut self, ui: &mut egui::Ui) {
        egui::Panel::top("top").show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new("ochre").strong().color(OCHRE));

                ui.separator();

                if ui
                    .selectable_label(self.mode == AppMode::Browse, "Browse")
                    .clicked()
                {
                    self.mode = AppMode::Browse;
                }

                if ui
                    .selectable_label(self.mode == AppMode::Decide, "Decide  ⏎")
                    .clicked()
                {
                    self.mode = AppMode::Decide;
                }
            });
        });
    }

    fn breadcrumb(&self, ui: &mut egui::Ui) {
        match self.gallery_folder {
            None => {
                ui.label("Select a folder");
            }
            Some(ref path) => {
                ui.horizontal_wrapped(|ui| {
                    for (i, crumb) in path.crumbs(&self.roots).enumerate() {
                        if i > 0 {
                            ui.weak("›");
                        }
                        if ui.small_button(crumb.to_string_lossy()).clicked() {
                            println!("Clicked: {:?}", crumb);
                        }
                    }
                });
            }
        }
    }

    fn thumbnail_gallery(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {

    }

    fn browse(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        let picking = false;
        let mut action = None;
        let mut selection_changed = false;
        sidebar(
            "Roots",
            &mut self.left_expanded,
            ui,
            Side::Left,
            |ui| {
                if ui.button("⟳").on_hover_text("Refresh").clicked() {
                    action = Some(RootsAction::Refresh);
                }
                let picking = false;
                if ui
                    .add_enabled(!picking, egui::Button::new("＋ Add…"))
                    .clicked()
                {
                    action = Some(RootsAction::Add);
                }
            },
            |ui| selection_changed = self.view.show(ui, &mut self.tree),
        );

        match action {
            Some(RootsAction::Refresh) => self.scan_all(ui.ctx()),
            Some(RootsAction::Add) => self.start_folder_pick(ui.ctx(), frame),
            None => {}
        }
        if selection_changed {
            self.gallery_folder = self.tree.selected().map(|pos| {
                let (id, rel) = self.tree.location(pos);
                Location {
                    id,
                    rel: rel.to_path_buf(),
                }
            });
        }

        egui::CentralPanel::default().show(ui, |ui| {
            self.breadcrumb(ui);

            ui.separator();

            match &self.gallery_folder {
                Some(path) => self.thumbnail_gallery(ui, frame),
                None => {
                    ui.label("Select a folder");
                },
            }
        });
    }

    // TODO: find better spot - protype
    fn scan_all(&mut self, ctx: &egui::Context) {
        for (id, path) in self.roots.clone() {
            self.scan_one(ctx, id, path);
        }
    }

    fn scan_one(&mut self, ctx: &egui::Context, id: RootId, path: PathBuf) {
        if !self.scanning.insert(id) {
            return;
        }
        let (tx, ctx) = (self.tx.clone(), ctx.clone());
        std::thread::spawn(move || {
            let result = scan(&path);
            let _ = tx.send((id, result));
            ctx.request_repaint();
        });
    }

    fn receive_scans(&mut self) {
        while let Ok((id, result)) = self.rx.try_recv() {
            self.scanning.remove(&id);
            match result {
                Ok(scan) => {
                    for err in &scan.errors {
                        eprintln!("skipped: {err}");
                    }
                    self.tree.set_folders(id, scan);
                }
                Err(err) => {
                    eprintln!("offline: {err}");
                    self.tree.set_offline(id);
                }
            }
        }
    }

    // Picker bits
    fn start_folder_pick(&mut self, ctx: &egui::Context, frame: &eframe::Frame) {
        let pick = rfd::AsyncFileDialog::new()
            .set_title("Add root")
            .set_parent(frame)
            .pick_folder();

        let ptx = self.ptx.clone();
        let ctx = ctx.clone();
        let spawned = Builder::new()
            .name("ochre-folder-pick".to_owned())
            .spawn(move || {
                let dir = pollster::block_on(pick).map(|h| h.path().to_path_buf());
                drop(ptx.send(dir));
                ctx.request_repaint();
            });
    }

    fn receive_picker(&mut self, ctx: &egui::Context) {
        while let Ok(Some(result)) = self.prx.try_recv() {
            let id = RootId::generate();
            if self.tree.add_root(id, result.clone()) {
                self.roots.push((id, result.clone()));
                self.scan_one(ctx, id, result);
            }
        }
    }
}

impl eframe::App for OchreApp {
    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        self.topbar(ui);

        match self.mode {
            AppMode::Browse => {
                self.browse(ui, frame);
            }
            AppMode::Decide => {}
        }
    }

    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.receive_scans();
        self.receive_picker(ctx);
    }
}

fn load<T: serde::de::DeserializeOwned>(
    storage: Option<&dyn eframe::Storage>,
    key: &str,
) -> Option<T> {
    storage.and_then(|s| eframe::get_value(s, key))
}

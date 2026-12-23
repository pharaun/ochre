use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, Sender, channel};

use eframe::egui;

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
    gallery_folder: Option<PathBuf>,
    scanning: HashSet<RootId>,
    tx: Sender<ScanResult>,
    rx: Receiver<ScanResult>,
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

    fn browse(&mut self, ui: &mut egui::Ui) {
        self.receive_scans();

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
            Some(RootsAction::Add) => println!("picking"),
            None => {}
        }
        if selection_changed {
            self.gallery_folder = self.tree.selected().map(|pos| self.tree.full_path(pos));
        }

        egui::CentralPanel::default().show(ui, |ui| match &self.gallery_folder {
            Some(path) => ui.label(format!("Gallery goes here: {}", path.display())),
            None => ui.label("Select a folder"),
        });
    }

    // TODO: find better spot - protype
    fn scan_all(&mut self, ctx: &egui::Context) {
        for (id, path) in self.roots.clone() {
            if !self.scanning.insert(id) {
                continue;
            }
            let (tx, ctx) = (self.tx.clone(), ctx.clone());
            std::thread::spawn(move || {
                let result = scan(&path);
                let _ = tx.send((id, result));
                ctx.request_repaint();
            });
        }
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
}

impl eframe::App for OchreApp {
    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        self.topbar(ui);

        match self.mode {
            AppMode::Browse => {
                self.browse(ui);
            }
            AppMode::Decide => {}
        }
    }
}

fn load<T: serde::de::DeserializeOwned>(
    storage: Option<&dyn eframe::Storage>,
    key: &str,
) -> Option<T> {
    storage.and_then(|s| eframe::get_value(s, key))
}

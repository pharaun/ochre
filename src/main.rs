use std::path::PathBuf;

use eframe::egui;

pub mod folder;
pub mod ui;

use crate::folder::*;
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
        Box::new(move |cc| Ok(Box::new(OchreApp::new(cc, extra_roots)))),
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

struct OchreApp {
    mode: AppMode,

    // Sub-mode views
    //browse: Browse,
    left_expanded: bool,
    //decide: Decide,
}

impl OchreApp {
    fn new(cc: &eframe::CreationContext<'_>, extra_roots: Vec<PathBuf>) -> Self {
        apply_theme(&cc.egui_ctx);

        // Load stored values from egui storage
        let mut roots: Vec<PathBuf> = load(cc.storage, KEY_ROOTS).unwrap_or_default();

        for r in &extra_roots {
            if !roots.contains(r) {
                roots.push(r.clone());
            }
        }

        Self {
            mode: AppMode::Browse,

            // Browse state
            left_expanded: true,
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
        sidebar(
            "Roots",
            &mut self.left_expanded,
            ui,
            Side::Left,
            |ui| {
                if ui.button("⟳").on_hover_text("Refresh").clicked() {
                    println!("refresh");
                }
                let picking = false;
                if ui
                    .add_enabled(!picking, egui::Button::new("＋ Add…"))
                    .clicked()
                {
                    println!("picking");
                }
            },
            |ui| {
                ui.label("content");
            },
        );

        egui::CentralPanel::default().show(ui, |ui| {
            ui.heading("Hello World!");
        });
    }
}

// Layout:
// left -> (expanded) -> root, +add....
// left -> (collapsed) -> (vertical root)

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

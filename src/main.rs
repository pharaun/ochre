use std::path::PathBuf;

use eframe::egui;
use eframe::egui::{Color32, Context, Theme, ThemePreference, Visuals};

const KEY_ROOTS: &str = "roots";

const OCHRE: Color32 = Color32::from_rgb(204, 119, 34);
const CANVAS: Color32 = Color32::from_rgb(12, 12, 13);
const IMAGE_BACKDROP: Color32 = Color32::from_rgb(40, 40, 42);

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
        }
    }
}

impl eframe::App for OchreApp {
   fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
       egui::CentralPanel::default().show(ui, |ui| {
           ui.heading("Hello World!");
       });
   }
}

fn load<T: serde::de::DeserializeOwned>(storage: Option<&dyn eframe::Storage>, key: &str) -> Option<T> {
    storage.and_then(|s| eframe::get_value(s, key))
}

fn apply_theme(ctx: &Context) {
    ctx.set_theme(ThemePreference::Dark);
    let mut v = Visuals::dark();
    v.panel_fill = Color32::from_rgb(24, 24, 26);
    v.window_fill = Color32::from_rgb(30, 30, 33);
    v.extreme_bg_color = Color32::from_rgb(14, 14, 16);
    v.selection.bg_fill = Color32::from_rgb(110, 66, 22);
    v.selection.stroke.color = OCHRE;
    v.hyperlink_color = OCHRE;
    ctx.set_visuals_of(Theme::Dark, v);

    // Set osx widgets to dark mode as well (file finder)
    #[cfg(target_os = "macos")]
    {
        use objc2_app_kit::{NSAppearance, NSAppearanceNameDarkAqua, NSApplication};
        use objc2_foundation::MainThreadMarker;

        let Some(mtm) = MainThreadMarker::new() else { return };
        let app = NSApplication::sharedApplication(mtm);
        let dark = unsafe { NSAppearance::appearanceNamed(NSAppearanceNameDarkAqua) };
        app.setAppearance(dark.as_deref());
    }
}

use std::f32::consts::FRAC_PI_2;

use eframe::egui;
use eframe::egui::{Color32, Context, Theme, ThemePreference, Visuals, epaint::TextShape, vec2};

pub const OCHRE: Color32 = Color32::from_rgb(204, 119, 34);
pub const CANVAS: Color32 = Color32::from_rgb(12, 12, 13);
pub const IMAGE_BACKDROP: Color32 = Color32::from_rgb(40, 40, 42);

pub enum Side {
    Left,
    Right,
}

enum Request {
    Open,
    Close,
}

// TODO: support N+ number of 'tabs'
pub fn sidebar(
    title: &str,
    expanded: &mut bool,
    ui: &mut egui::Ui,
    side: Side,
    content: impl FnOnce(&mut egui::Ui),
) {
    let collapsed_panel = match side {
        Side::Left => egui::Panel::left("left_collapsed"),
        Side::Right => egui::Panel::right("right_collapsed"),
    }
    .resizable(true)
    .exact_size(26.0)
    .frame(egui::Frame::side_top_panel(ui.style()).inner_margin(egui::Margin::symmetric(2, 6)));

    let expanded_panel = match side {
        Side::Left => egui::Panel::left("left_expanded"),
        Side::Right => egui::Panel::right("right_expanded"),
    }
    .resizable(true)
    .min_size(120.0)
    .default_size(220.0);

    let request = egui::Panel::show_switched(
        ui,
        expanded,
        collapsed_panel,
        expanded_panel,
        |ui, show_expanded| {
            let mut ret = None;

            if show_expanded {
                if ui.selectable_label(false, title).clicked() {
                    ret = Some(Request::Close);
                }
                ui.separator();
                content(ui);
            } else {
                ui.vertical_centered(|ui| {
                    if vertical_selectable_label(ui, title).clicked() {
                        ret = Some(Request::Open);
                    }
                    ui.separator();
                });
            }
            ret
        },
    )
    .inner;

    match request {
        Some(Request::Open) => *expanded = true,
        Some(Request::Close) => *expanded = false,
        None => (),
    }
}

pub fn vertical_selectable_label(ui: &mut egui::Ui, text: &str) -> egui::Response {
    let font = egui::TextStyle::Button.resolve(ui.style());
    let galley = ui
        .painter()
        .layout_no_wrap(text.to_owned(), font, Color32::PLACEHOLDER);
    let pad = ui.spacing().button_padding;
    // Text width == height (cuz its rotated to be vertical)
    let size = vec2(galley.size().y + 2.0 * pad.y, galley.size().x + 2.0 * pad.x);
    let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click());

    if ui.is_rect_visible(rect) {
        let visuals = ui.style().interact_selectable(&response, false);
        if response.hovered() {
            ui.painter()
                .rect_filled(rect, visuals.corner_radius, visuals.weak_bg_fill);
        }
        let pos = rect.center() - galley.size() / 2.0;
        ui.painter().add(
            TextShape::new(pos, galley, visuals.text_color())
                .with_angle_and_anchor(-FRAC_PI_2, egui::Align2::CENTER_CENTER),
        );
    }
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), text));
    response
}

pub fn apply_theme(ctx: &Context) {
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

        let Some(mtm) = MainThreadMarker::new() else {
            return;
        };
        let app = NSApplication::sharedApplication(mtm);
        let dark = unsafe { NSAppearance::appearanceNamed(NSAppearanceNameDarkAqua) };
        app.setAppearance(dark.as_deref());
    }
}

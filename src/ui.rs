use std::f32::consts::FRAC_PI_2;

use eframe::egui;
use eframe::egui::{Color32, Context, Theme, ThemePreference, Visuals, epaint::TextShape, vec2};

pub const OCHRE: Color32 = Color32::from_rgb(204, 119, 34);
pub const CANVAS: Color32 = Color32::from_rgb(12, 12, 13);
pub const IMAGE_BACKDROP: Color32 = Color32::from_rgb(40, 40, 42);

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Side {
    Left,
    Right,
}

enum Request {
    Open,
    Close,
}

pub struct HeaderRow {
    title: egui::Response,
    width: f32,
}

// TODO: support N+ number of 'tabs'
// - For this, would need state(active tab)
// - list of (Title, top_content, content) for each tab type
pub fn sidebar(
    title: &str,
    expanded: &mut bool,
    ui: &mut egui::Ui,
    side: Side,
    top_content: impl FnOnce(&mut egui::Ui),
    content: impl FnOnce(&mut egui::Ui),
) {
    // Measure once a frame, this measurement is used next frame
    let min_width_id = ui.make_persistent_id(("sidebar_min_width", side, title));
    let min_width = ui
        .data(|d| d.get_temp::<f32>(min_width_id))
        .unwrap_or(120.0);

    let panel = |salt: &'static str| match side {
        Side::Left => egui::Panel::left((salt, side, title)),
        Side::Right => egui::Panel::right((salt, side, title)),
    };

    let collapsed_panel = panel("collapsed")
        .resizable(true)
        .exact_size(26.0)
        .frame(egui::Frame::side_top_panel(ui.style()).inner_margin(egui::Margin::symmetric(2, 6)));

    let expanded_panel = panel("expanded")
        .resizable(true)
        .default_size(220.0)
        .min_size(min_width);

    let request = egui::Panel::show_switched(
        ui,
        expanded,
        collapsed_panel,
        expanded_panel,
        |ui, show_expanded| {
            // TODO: probs can do better than 2x mut here
            let mut ret = None;
            let mut size = None;

            if show_expanded {
                let content_rect = ui.max_rect();
                let resp = header_row(title, ui, top_content);
                size = Some((resp.width, content_rect));

                if resp.title.clicked() {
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
            (ret, size)
        },
    );

    // Handle the measurements
    if let Some((header_width, content_rect)) = request.inner.1 {
        let margins = request.response.rect.width() - content_rect.width();
        let needed = header_width + margins;
        if (needed - min_width).abs() > 0.5 {
            ui.data_mut(|d| d.insert_temp(min_width_id, needed));
            ui.ctx().request_discard("sidebar header width changed");
        }
    }

    match request.inner.0 {
        Some(Request::Open) => *expanded = true,
        Some(Request::Close) => *expanded = false,
        None => (),
    }
}

pub fn header_row(
    title: &str,
    ui: &mut egui::Ui,
    top_content: impl FnOnce(&mut egui::Ui),
) -> HeaderRow {
    ui.horizontal(|ui| {
        let title = ui.selectable_label(false, title);
        let right = ui.with_layout(
            egui::Layout::right_to_left(egui::Align::Center),
            top_content,
        );
        let width = title.rect.width() + ui.spacing().item_spacing.x + right.response.rect.width();

        HeaderRow { title, width }
    })
    .inner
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

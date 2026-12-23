use eframe::egui;
use eframe::egui::text::{LayoutJob, TextWrapping};
use eframe::egui::{
    Align2, EventFilter, Id, Key, Modifiers, Rect, ScrollArea, Sense, Shape, Stroke, Ui, pos2, vec2,
};
use std::path::PathBuf;

use crate::folder::{FolderTree, Nav, Pos, RootId, RootStatus};

// Widget state, FolderTree is the view-model
pub struct FolderTreeView {
    id: Id,
    last_selected: Option<(RootId, PathBuf)>,
}

enum Clicked {
    Row(Pos),
    Arrow(Pos),
}

impl FolderTreeView {
    pub fn new(name: &str) -> Self {
        Self {
            id: Id::unique(("folder_tree", name)),
            last_selected: None,
        }
    }

    pub fn focus(&self, ctx: &egui::Context) {
        ctx.memory_mut(|m| m.request_focus(self.id));
    }

    pub fn show(&mut self, ui: &mut Ui, tree: &mut FolderTree) -> bool {
        if tree.is_empty() {
            ui.label("Add a root to get started");
            return self.selection_changed(tree);
        }

        let area = ui.interact(ui.available_rect_before_wrap(), self.id, Sense::click());
        let key_pressed = area.has_focus() && handle_keys(ui, self.id, tree);
        let scroll = key_pressed || !self.is_current(tree);
        let clicked = draw_rows(ui, self.id, tree, area.has_focus(), scroll);

        if clicked.is_some() || area.clicked() {
            ui.memory_mut(|m| m.request_focus(self.id));
        }
        match clicked {
            Some(Clicked::Row(pos)) => tree.select(pos),
            Some(Clicked::Arrow(pos)) => tree.set_open(pos, !tree.is_open(pos)),
            None => {}
        }
        self.selection_changed(tree)
    }

    fn is_current(&self, tree: &FolderTree) -> bool {
        let now = tree.selected().map(|pos| tree.location(pos));
        now == self
            .last_selected
            .as_ref()
            .map(|(id, path)| (*id, path.as_path()))
    }

    fn selection_changed(&mut self, tree: &FolderTree) -> bool {
        let changed = !self.is_current(tree);
        if changed {
            self.last_selected = tree.selected().map(|pos| {
                let (id, path) = tree.location(pos);
                (id, path.to_owned())
            });
        }
        changed
    }
}

fn handle_keys(ui: &mut Ui, id: Id, tree: &mut FolderTree) -> bool {
    // Filter out arrow keys for this widget due to egui using it for moving focus vetween widgets
    let filter = EventFilter {
        horizontal_arrows: true,
        vertical_arrows: true,
        ..Default::default()
    };
    ui.memory_mut(|m| m.set_focus_lock_filter(id, filter));

    let mut pressed = false;
    for (key, nav) in [
        (Key::ArrowUp, Nav::Up),
        (Key::ArrowDown, Nav::Down),
        (Key::ArrowLeft, Nav::Left),
        (Key::ArrowRight, Nav::Right),
    ] {
        for _ in 0..ui.input_mut(|i| i.count_and_consume_key(Modifiers::NONE, key)) {
            tree.navigate(nav);
            pressed = true;
        }
    }
    pressed
}

fn draw_rows(
    ui: &mut Ui,
    id: Id,
    tree: &FolderTree,
    focused: bool,
    scroll: bool,
) -> Option<Clicked> {
    let rows = tree.rows();
    let row_height = ui.spacing().interact_size.y;
    let mut clicked = None;

    ScrollArea::vertical()
        .id_salt(id)
        .auto_shrink(false)
        .show_viewport(ui, |ui, view| {
            ui.set_height(rows.len() as f32 * row_height);
            let area = ui.max_rect();
            let row_rect = |i: usize| {
                let top = area.top() + i as f32 * row_height;
                Rect::from_min_size(pos2(area.left(), top), vec2(area.width(), row_height))
            };

            // If the selection is off screen, scroll to it
            if scroll {
                if let Some(i) = rows.iter().position(|&pos| Some(pos) == tree.selected()) {
                    ui.scroll_to_rect(row_rect(i), None);
                }
            }

            // Draw only what is within the widget view area
            let first = (view.top() / row_height).max(0.0) as usize;
            let count = (view.height() / row_height).ceil() as usize + 1;
            for (i, &pos) in rows.iter().enumerate().skip(first).take(count) {
                clicked = draw_row(ui, id, tree, pos, row_rect(i), focused).or(clicked.take());
            }
        });
    clicked
}

fn draw_row(
    ui: &Ui,
    id: Id,
    tree: &FolderTree,
    pos: Pos,
    rect: Rect,
    focused: bool,
) -> Option<Clicked> {
    // Due to us overriding the focus off each widget inside the tree to the 'whole thing' we use
    // 'click' without 'focusable' here
    let response = ui.interact(rect, id.with(pos), Sense::CLICK);
    let selected = tree.selected() == Some(pos);
    let visuals = ui.visuals();

    let background = if selected && focused {
        Some(visuals.selection.bg_fill)
    } else if selected {
        Some(visuals.selection.bg_fill.gamma_multiply(0.5))
    } else if response.hovered() {
        Some(visuals.widgets.hovered.weak_bg_fill)
    } else {
        None
    };

    if let Some(fill) = background {
        ui.painter().rect_filled(rect, 2.0, fill);
    }

    let color = if tree.status(pos) != RootStatus::Online {
        visuals.weak_text_color()
    } else if selected {
        visuals.strong_text_color()
    } else {
        visuals.text_color()
    };

    let indent = ui.spacing().indent;
    let left = rect.left() + tree.depth(pos) as f32 * indent;
    let arrow = Rect::from_min_size(pos2(left, rect.top()), vec2(indent, rect.height()));
    draw_lines(ui, tree, pos, rect, arrow);

    // Skip drawing the arrow if there's no subfolder for this row
    if tree.has_children(pos) {
        let (c, r) = (arrow.center(), 3.5);
        let points = if tree.is_open(pos) {
            vec![
                c + vec2(-r, -r * 0.6),
                c + vec2(r, -r * 0.6),
                c + vec2(0.0, r * 0.8),
            ]
        } else {
            vec![
                c + vec2(-r * 0.6, -r),
                c + vec2(r * 0.8, 0.0),
                c + vec2(-r * 0.6, r),
            ]
        };
        ui.painter()
            .add(Shape::convex_polygon(points, color, Stroke::NONE));
    }

    let mut name = tree.name(pos).into_owned();
    if tree.depth(pos) == 0 {
        name += match tree.status(pos) {
            RootStatus::Online => "",
            RootStatus::Scanning => " (scanning)",
            RootStatus::Offline => " (offline)",
        };
    }

    let font = egui::TextStyle::Body.resolve(ui.style());
    let mut job = LayoutJob::simple_singleline(name, font, color);
    job.wrap = TextWrapping::truncate_at_width((rect.right() - arrow.right() - 4.0).max(0.0));
    let galley = ui.painter().layout_job(job);
    let text = Align2::LEFT_CENTER.anchor_size(arrow.right_center(), galley.size());
    ui.painter().galley(text.min, galley, color);

    if !response.clicked() {
        return None;
    }

    let on_arrow = response
        .interact_pointer_pos()
        .is_some_and(|p| arrow.contains(p));

    if tree.has_children(pos) && (on_arrow || response.double_clicked()) {
        Some(Clicked::Arrow(pos))
    } else {
        Some(Clicked::Row(pos))
    }
}

fn draw_lines(ui: &Ui, tree: &FolderTree, pos: Pos, rect: Rect, arrow: Rect) {
    let Some(parent) = tree.parent(pos) else {
        return;
    };
    let stroke = ui.visuals().widgets.noninteractive.bg_stroke;
    let indent = ui.spacing().indent;

    // Line ~= middle of a closed folder's arrow
    let x_below = |folder: Pos| rect.left() + (tree.depth(folder) as f32 + 0.5) * indent;

    // For last child we don't draw a continuation of the vertical line
    // - `└` for last child
    // - `├` for the others
    // - `│` for continuation of parent folder - 1x deep `│└`
    let x = x_below(parent);
    let bottom = if tree.is_last_child(pos) {
        rect.center().y
    } else {
        rect.bottom()
    };
    ui.painter().vline(x, rect.top()..=bottom, stroke);

    let hook_end = if tree.has_children(pos) {
        arrow.left() + 2.0
    } else {
        arrow.right() - 4.0
    };
    ui.painter().hline(x..=hook_end, rect.center().y, stroke);

    let mut folder = parent;
    while let Some(above) = tree.parent(folder) {
        if !tree.is_last_child(folder) {
            ui.painter().vline(x_below(above), rect.y_range(), stroke);
        }
        folder = above;
    }
}

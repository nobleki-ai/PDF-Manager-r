//! The page thumbnail view for Arrange Pages: every page of every PDF as a card, to drag into a
//! new order or remove. Nothing is saved here; "Use These Pages" hands the order back.
//!
//! Pictures of the pages come later (a PDF renderer for each system); until then each card shows
//! a placeholder page in its file's colour.

use crate::model::{PageRef, PdfFile};
use crate::render::{PageRenderer, Picture};
use crate::theme::Palette;
use eframe::egui::{self, Color32, CornerRadius, Rect, Sense, Stroke, StrokeKind, Vec2};

pub const FILE_COLORS: [Color32; 8] = [
    Color32::from_rgb(47, 111, 222),
    Color32::from_rgb(217, 130, 43),
    Color32::from_rgb(46, 158, 91),
    Color32::from_rgb(176, 74, 205),
    Color32::from_rgb(201, 64, 90),
    Color32::from_rgb(30, 154, 168),
    Color32::from_rgb(138, 109, 59),
    Color32::from_rgb(89, 101, 211),
];

pub enum Outcome {
    Open,
    Use(Vec<PageRef>),
    Cancel,
}

pub struct PageView {
    pub pages: Vec<PageRef>,
    selected: Vec<PageRef>,
    anchor: Option<usize>,
    thumb_width: f32,
    drag_from: Option<usize>,
    drop_at: Option<usize>,
    warning: String,
}

/// Every page of every ready PDF, in list order.
pub fn all_pages(files: &[PdfFile]) -> Vec<PageRef> {
    let mut pages = Vec::new();
    for (i, f) in files.iter().enumerate() {
        for p in 1..=f.pages.unwrap_or(0) {
            pages.push(PageRef { file: i, page: p });
        }
    }
    pages
}

/// "12 pages from 3 PDFs · 2 left out · new order".
pub fn describe(pages: &[PageRef], files: &[PdfFile]) -> String {
    let all = all_pages(files);
    let mut file_count = 0;
    let mut seen = std::collections::BTreeSet::new();
    for p in pages {
        if seen.insert(p.file) {
            file_count += 1;
        }
    }
    let mut text = format!(
        "{} {} from {} {}",
        pages.len(),
        if pages.len() == 1 { "page" } else { "pages" },
        file_count,
        if file_count == 1 { "PDF" } else { "PDFs" }
    );
    let left_out = all.len().saturating_sub(pages.len());
    if left_out > 0 {
        text.push_str(&format!("  ·  {left_out} left out"));
    }
    let kept: Vec<PageRef> = all.into_iter().filter(|a| pages.contains(a)).collect();
    if kept != pages {
        text.push_str("  ·  new order");
    }
    text
}

impl PageView {
    pub fn new(files: &[PdfFile], current: Option<&Vec<PageRef>>) -> PageView {
        PageView {
            pages: current.cloned().unwrap_or_else(|| all_pages(files)),
            selected: Vec::new(),
            anchor: None,
            thumb_width: 130.0,
            drag_from: None,
            drop_at: None,
            warning: String::new(),
        }
    }

    fn remove_selected(&mut self) {
        let sel = std::mem::take(&mut self.selected);
        self.pages.retain(|p| !sel.contains(p));
    }

    /// Moves the selected pages (keeping their order) so they start where page `insert` is now.
    fn move_selected_to(&mut self, insert: usize) {
        if self.selected.is_empty() {
            return;
        }
        let insert = insert.min(self.pages.len());
        let before = self.pages[..insert].iter().filter(|p| self.selected.contains(p)).count();
        let moving: Vec<PageRef> = self.pages.iter().copied().filter(|p| self.selected.contains(p)).collect();
        let remaining: Vec<PageRef> = self.pages.iter().copied().filter(|p| !self.selected.contains(p)).collect();
        let target = insert - before;
        let mut out = remaining[..target].to_vec();
        out.extend(moving);
        out.extend_from_slice(&remaining[target..]);
        self.pages = out;
    }

    pub fn show(&mut self, ctx: &egui::Context, files: &[PdfFile], p: &Palette, renderer: &mut PageRenderer) -> Outcome {
        let mut outcome = Outcome::Open;
        let screen = ctx.content_rect();
        let size = Vec2::new((screen.width() - 60.0).min(1080.0), (screen.height() - 60.0).min(780.0));

        egui::Window::new("Arrange Pages")
            .collapsible(false)
            .resizable(false)
            .fixed_size(size)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                ui.label("Drag pages to put them in a new order. Click a page's ✕, or select pages and press Delete, to leave them out. Ctrl+click or Shift+click selects several pages; Ctrl+mouse wheel changes the picture size.");
                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    let has_sel = !self.selected.is_empty();
                    if ui.add_enabled(has_sel, egui::Button::new("🗑  Remove Selected")).clicked() {
                        self.remove_selected();
                    }
                    if ui.add_enabled(!self.pages.is_empty(), egui::Button::new("Select All")).clicked() {
                        self.selected = self.pages.clone();
                    }
                    if ui.add_enabled(has_sel, egui::Button::new("⏮  Move to Start")).clicked() {
                        self.move_selected_to(0);
                    }
                    if ui.add_enabled(has_sel, egui::Button::new("⏭  Move to End")).clicked() {
                        self.move_selected_to(self.pages.len());
                    }
                    if ui.button("↺  Start Over").clicked() {
                        self.pages = all_pages(files);
                        self.selected.clear();
                    }
                    ui.add_space(20.0);
                    ui.label("Picture size:");
                    ui.add(egui::Slider::new(&mut self.thumb_width, 80.0..=240.0).show_value(false));
                });
                ui.add_space(4.0);

                let grid_height = (size.y - 190.0).max(200.0);
                egui::Frame::new()
                    .fill(p.surface)
                    .stroke(Stroke::new(1.0, p.border))
                    .inner_margin(8)
                    .show(ui, |ui| {
                        ui.set_min_height(grid_height);
                        ui.set_max_height(grid_height);
                        self.cards(ui, files, p, renderer);
                    });

                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    let (text, color) = if self.warning.is_empty() {
                        (describe(&self.pages, files) + &if self.selected.is_empty() { String::new() } else { format!("  ·  {} selected", self.selected.len()) }, p.text)
                    } else {
                        (self.warning.clone(), p.error)
                    };
                    ui.colored_label(color, text);
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button("Cancel").clicked() {
                            outcome = Outcome::Cancel;
                        }
                        let done = egui::Button::new(egui::RichText::new("Use These Pages").strong().color(p.accent_text))
                            .fill(p.accent)
                            .min_size(Vec2::new(170.0, 38.0));
                        if ui.add(done).clicked() {
                            if self.pages.is_empty() {
                                self.warning = "Keep at least one page, or use Start Over to bring them all back.".into();
                            } else {
                                outcome = Outcome::Use(self.pages.clone());
                            }
                        }
                    });
                });
            });

        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            outcome = Outcome::Cancel;
        }
        if !self.pages.is_empty() {
            self.warning.clear();
        }
        outcome
    }

    fn cards(&mut self, ui: &mut egui::Ui, files: &[PdfFile], p: &Palette, renderer: &mut PageRenderer) {
        if self.pages.is_empty() {
            ui.centered_and_justified(|ui| {
                ui.colored_label(p.muted, "No pages. Use Start Over to bring them all back.");
            });
            return;
        }
        // Ctrl + wheel changes the picture size.
        if ui.rect_contains_pointer(ui.max_rect()) {
            let zoom = ui.input(|i| i.zoom_delta());
            if zoom != 1.0 {
                self.thumb_width = (self.thumb_width + if zoom > 1.0 { 20.0 } else { -20.0 }).clamp(80.0, 240.0);
            }
        }
        let shift = ui.input(|i| i.modifiers.shift);
        let ctrl = ui.input(|i| i.modifiers.command);
        if ui.input(|i| i.key_pressed(egui::Key::Delete) || i.key_pressed(egui::Key::Backspace)) {
            self.remove_selected();
            return;
        }
        if ui.input(|i| i.key_pressed(egui::Key::A) && i.modifiers.command) {
            self.selected = self.pages.clone();
        }

        let pic_w = self.thumb_width;
        let pic_h = pic_w * 1.32;
        let cell = Vec2::new(pic_w + 16.0, pic_h + 16.0 + 42.0);
        let gap = 12.0;
        let cols = (((ui.available_width() + gap) / (cell.x + gap)).floor() as usize).max(1);

        let mut rects: Vec<Rect> = Vec::with_capacity(self.pages.len());
        let mut clicked: Option<usize> = None;
        let mut removed: Option<usize> = None;
        let mut drag_started: Option<usize> = None;
        let mut released = false;

        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            let origin = ui.cursor().min;
            let rows = self.pages.len().div_ceil(cols);
            let (_, _) = ui.allocate_exact_size(
                Vec2::new(ui.available_width(), rows as f32 * (cell.y + gap)),
                Sense::hover(),
            );
            let used = cols as f32 * (cell.x + gap) - gap;
            let left = origin.x + ((ui.available_width() - used) / 2.0).max(0.0);
            for (i, page) in self.pages.iter().enumerate() {
                let (r, c) = (i / cols, i % cols);
                let rect = Rect::from_min_size(
                    egui::pos2(left + c as f32 * (cell.x + gap), origin.y + r as f32 * (cell.y + gap)),
                    cell,
                );
                rects.push(rect);
                if !ui.is_rect_visible(rect) {
                    continue;
                }
                let id = ui.scope_id().with(("page", i));
                let resp = ui.interact(rect, id, Sense::click_and_drag());
                let selected = self.selected.contains(page);
                if selected {
                    ui.painter().rect_filled(rect, CornerRadius::same(6), p.accent_soft);
                    ui.painter().rect_stroke(rect, CornerRadius::same(6), Stroke::new(2.0, p.accent), StrokeKind::Inside);
                } else if resp.hovered() {
                    ui.painter().rect_filled(rect, CornerRadius::same(6), p.button_hover);
                }
                let color = FILE_COLORS[page.file % FILE_COLORS.len()];
                let box_rect = Rect::from_min_size(rect.min + Vec2::splat(8.0), Vec2::new(pic_w, pic_h));
                match files.get(page.file).map(|f| renderer.get(&f.path, f.password.as_deref(), page.page)) {
                    Some(Picture::Ready(tex)) => draw_picture(ui, box_rect, tex, p),
                    Some(Picture::Loading) => draw_loading(ui, box_rect, p),
                    _ => draw_placeholder(ui, box_rect, color, page, p),
                }
                // The strip in the file's colour, the new number, and where the page comes from.
                let strip = Rect::from_min_size(egui::pos2(box_rect.min.x, box_rect.max.y + 4.0), Vec2::new(pic_w, 4.0));
                ui.painter().rect_filled(strip, CornerRadius::ZERO, color);
                ui.painter().text(
                    egui::pos2(box_rect.center().x, strip.max.y + 3.0),
                    egui::Align2::CENTER_TOP,
                    (i + 1).to_string(),
                    egui::FontId::proportional(14.5),
                    p.text,
                );
                let name = files.get(page.file).map(|f| f.base_name()).unwrap_or_default();
                ui.painter().with_clip_rect(rect).text(
                    egui::pos2(box_rect.center().x, strip.max.y + 22.0),
                    egui::Align2::CENTER_TOP,
                    format!("{name} · p{}", page.page),
                    egui::FontId::proportional(12.5),
                    p.muted,
                );
                // The ✕ remove button on the page under the pointer.
                if resp.hovered() && self.drag_from.is_none() {
                    let b = Rect::from_min_size(egui::pos2(box_rect.max.x - 30.0, box_rect.min.y + 4.0), Vec2::splat(26.0));
                    let over = ui.input(|inp| inp.pointer.hover_pos()).is_some_and(|pos| b.contains(pos));
                    ui.painter().circle_filled(b.center(), 13.0, Color32::from_rgba_unmultiplied(196, 43, 28, if over { 255 } else { 220 }));
                    ui.painter().text(b.center(), egui::Align2::CENTER_CENTER, "✕", egui::FontId::proportional(13.0), Color32::WHITE);
                    if resp.clicked() && over {
                        removed = Some(i);
                        continue;
                    }
                }
                if resp.clicked() {
                    clicked = Some(i);
                }
                if resp.drag_started() {
                    drag_started = Some(i);
                }
                if resp.drag_stopped() {
                    released = true;
                }
            }
        });

        if let Some(i) = removed {
            self.selected = vec![self.pages[i]];
            self.remove_selected();
            return;
        }
        if let Some(i) = clicked {
            let page = self.pages[i];
            if shift && self.anchor.is_some() {
                let a = self.anchor.unwrap().min(self.pages.len() - 1);
                let (lo, hi) = (a.min(i), a.max(i));
                self.selected = self.pages[lo..=hi].to_vec();
            } else if ctrl {
                if let Some(pos) = self.selected.iter().position(|s| *s == page) {
                    self.selected.remove(pos);
                } else {
                    self.selected.push(page);
                }
                self.anchor = Some(i);
            } else {
                self.selected = vec![page];
                self.anchor = Some(i);
            }
        }
        // Dragging: a page that isn't selected becomes the selection; the blue line shows the drop place.
        if let Some(i) = drag_started {
            if !self.selected.contains(&self.pages[i]) {
                self.selected = vec![self.pages[i]];
                self.anchor = Some(i);
            }
            self.drag_from = Some(i);
        }
        if self.drag_from.is_some() {
            if let Some(pos) = ui.input(|i| i.pointer.interact_pos()) {
                self.drop_at = drop_index(&rects, pos);
            }
            ui.output_mut(|o| o.cursor_icon = egui::CursorIcon::Grabbing);
            if let Some(at) = self.drop_at {
                let width = 4.0;
                let (x, rect) = if at < rects.len() { (rects[at].min.x - 6.0, rects[at]) } else { let r = rects[rects.len() - 1]; (r.max.x + 6.0, r) };
                let line = Rect::from_min_size(egui::pos2(x - width / 2.0, rect.min.y), Vec2::new(width, rect.height()));
                ui.painter().rect_filled(line, CornerRadius::same(2), p.accent);
            }
            if released {
                if let Some(at) = self.drop_at {
                    self.move_selected_to(at);
                }
                self.drag_from = None;
                self.drop_at = None;
            }
        }
    }
}

/// Where dropped pages would go: before the page under the pointer, or after it on its right half.
fn drop_index(rects: &[Rect], pos: egui::Pos2) -> Option<usize> {
    for (i, r) in rects.iter().enumerate() {
        let row = Rect::from_min_max(egui::pos2(f32::MIN, r.min.y - 6.0), egui::pos2(f32::MAX, r.max.y + 6.0));
        if row.contains(pos) {
            let next_in_row = rects.get(i + 1).is_some_and(|n| (n.min.y - r.min.y).abs() < 1.0);
            if pos.x < r.center().x {
                return Some(i);
            }
            if !next_in_row {
                return Some(i + 1);
            }
        }
    }
    if rects.is_empty() { None } else { Some(rects.len()) }
}

/// A stand-in for the page picture: white page, a title bar in the file's colour and grey text lines.
fn draw_placeholder(ui: &egui::Ui, area: Rect, color: Color32, page: &PageRef, p: &Palette) {
    let w = area.width() * 0.82;
    let page_rect = Rect::from_center_size(area.center(), Vec2::new(w, area.height()));
    let painter = ui.painter();
    painter.rect_filled(page_rect.translate(Vec2::new(2.0, 2.0)), CornerRadius::ZERO, Color32::from_black_alpha(40));
    painter.rect_filled(page_rect, CornerRadius::ZERO, if p.dark { Color32::from_rgb(244, 244, 246) } else { Color32::WHITE });
    painter.rect_stroke(page_rect, CornerRadius::ZERO, Stroke::new(1.0, p.border), StrokeKind::Inside);
    let m = page_rect.width() * 0.07;
    let bar = Rect::from_min_size(page_rect.min + Vec2::splat(m), Vec2::new(page_rect.width() - 2.0 * m, page_rect.height() * 0.14));
    painter.rect_filled(bar, CornerRadius::ZERO, color);
    painter.text(bar.left_center() + Vec2::new(6.0, 0.0), egui::Align2::LEFT_CENTER, format!("Page {}", page.page), egui::FontId::proportional((bar.height() * 0.5).max(9.0)), Color32::WHITE);
    let line_color = Color32::from_gray(205);
    for k in 0..4 {
        let y = bar.max.y + page_rect.height() * (0.06 + 0.055 * k as f32);
        let len = [1.0, 0.85, 0.92, 0.7][k];
        painter.rect_filled(Rect::from_min_size(egui::pos2(bar.min.x, y), Vec2::new(bar.width() * len, page_rect.height() * 0.025)), CornerRadius::ZERO, line_color);
    }
    let block = Rect::from_min_size(egui::pos2(bar.min.x, page_rect.max.y - page_rect.height() * 0.42), Vec2::new(bar.width() * 0.46, page_rect.height() * 0.32));
    painter.rect_filled(block, CornerRadius::ZERO, color);
    painter.rect_filled(block.translate(Vec2::new(bar.width() * 0.52, 0.0)), CornerRadius::ZERO, Color32::from_gray(215));
}



/// The real picture of a page, fitted into its box with a soft shadow and a thin edge.
fn draw_picture(ui: &egui::Ui, area: Rect, tex: &egui::TextureHandle, p: &Palette) {
    let [w, h] = tex.size();
    let scale = (area.width() / w as f32).min(area.height() / h as f32);
    let shown = Rect::from_center_size(area.center(), Vec2::new(w as f32 * scale, h as f32 * scale));
    let painter = ui.painter();
    painter.rect_filled(shown.translate(Vec2::new(2.0, 2.0)), CornerRadius::ZERO, Color32::from_black_alpha(40));
    painter.image(tex.id(), shown, Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), Color32::WHITE);
    painter.rect_stroke(shown, CornerRadius::ZERO, Stroke::new(1.0, p.border), StrokeKind::Outside);
}

/// A blank page while its picture is being drawn.
fn draw_loading(ui: &egui::Ui, area: Rect, p: &Palette) {
    let page_rect = Rect::from_center_size(area.center(), Vec2::new(area.width() * 0.82, area.height()));
    let painter = ui.painter();
    painter.rect_filled(page_rect, CornerRadius::ZERO, if p.dark { Color32::from_rgb(60, 60, 64) } else { Color32::WHITE });
    painter.rect_stroke(page_rect, CornerRadius::ZERO, Stroke::new(1.0, p.border), StrokeKind::Inside);
    painter.text(page_rect.center(), egui::Align2::CENTER_CENTER, "Loading…", egui::FontId::proportional(13.0), p.muted);
}


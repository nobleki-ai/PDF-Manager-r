//! The main window, in three steps from top to bottom: add PDFs, choose what to do with them,
//! and choose where the result goes. Same layout as the Windows version.

use crate::help::{self, HelpState};
use crate::model::*;
use crate::settings::Settings;
use crate::pageview::{self, Outcome, PageView};
use crate::qpdf::{self, Inspection};
use crate::theme::{self, Palette, ThemeChoice};
use crate::Startup;
use eframe::egui::{self, Color32, CornerRadius, RichText, Sense, Stroke, StrokeKind, Vec2};
use egui_extras::{Column, TableBuilder};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

mod runflow;

const SCREENSHOT_FRAMES: u32 = 120;

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Normal,
    Success,
    Failure,
}

pub struct PdfManagerApp {
    startup: Startup,
    theme_choice: ThemeChoice,
    palette: Palette,
    frames: u32,
    screenshot_requested: bool,
    screenshot_slot: Arc<Mutex<Option<Arc<egui::ColorImage>>>>,

    qpdf: Option<PathBuf>,
    qpdf_version: Option<String>,

    files: Vec<PdfFile>,
    selected: BTreeSet<usize>,
    anchor: Option<usize>,
    /// The list row being dragged by its handle.
    drag_from: Option<usize>,
    include_subfolders: bool,
    last_input_folder: Option<PathBuf>,
    settings: Settings,
    help: HelpState,

    op: Op,
    keep_details: bool,
    extract_pages: String,
    extract_from_all: bool,
    extract_output: ExtractOutput,
    split_every: u32,
    encrypt_mode: EncryptMode,
    protection: Protection,
    rotate: RotateAngle,
    rotate_pages: String,
    layers: Layers,
    compress: CompressLevel,

    arrangement: Option<Vec<PageRef>>,
    page_view: Option<PageView>,
    renderer: Option<crate::render::PageRenderer>,

    output_folder: String,
    output_name: String,
    name_edited: bool,

    extra_password: bool,
    extra_protection: Protection,
    extra_stamp: bool,
    extra_layers: Layers,
    show_extra_password: bool,
    show_extra_stamp: bool,

    status: String,
    status_kind: Kind,
    details: String,
    show_details: bool,
    last_outputs: Vec<PathBuf>,
    flow: runflow::RunFlow,
}

impl PdfManagerApp {
    pub fn new(cc: &eframe::CreationContext<'_>, startup: Startup) -> Self {
        let settings = if startup.screenshot.is_some() { Settings::default() } else { Settings::load() };
        let theme_choice = startup.theme.as_deref().map(ThemeChoice::parse).unwrap_or(settings.theme);
        let system_dark = cc.egui_ctx.system_theme().map(|t| t == egui::Theme::Dark);
        let palette = Palette::resolve(theme_choice, system_dark);
        theme::apply(&cc.egui_ctx, &palette);
        cc.egui_ctx.set_zoom_factor(zoom_factor(settings.zoom));

        let qpdf_path = qpdf::locate(settings.qpdf_path.as_deref());
        let qpdf_version = qpdf_path.as_deref().and_then(qpdf::version);

        let op = startup
            .tab
            .as_deref()
            .map(|t| t.to_ascii_lowercase())
            .and_then(|t| {
                if t == "decrypt" {
                    return Some(Op::Encrypt);
                }
                Op::ALL.iter().copied().find(|o| o.slug() == t)
            })
            .unwrap_or(Op::Combine);

        let mut app = PdfManagerApp {
            theme_choice,
            palette,
            frames: 0,
            screenshot_requested: false,
            screenshot_slot: Arc::new(Mutex::new(None)),
            qpdf: qpdf_path,
            qpdf_version,
            files: Vec::new(),
            selected: BTreeSet::new(),
            anchor: None,
            drag_from: None,
            include_subfolders: settings.include_subfolders,
            last_input_folder: settings.last_input_folder.clone(),
            settings,
            help: HelpState::default(),
            op,
            keep_details: false,
            extract_pages: String::new(),
            extract_from_all: false,
            extract_output: ExtractOutput::OnePdf,
            split_every: 2,
            encrypt_mode: if startup.tab.as_deref().is_some_and(|t| t.eq_ignore_ascii_case("decrypt")) {
                EncryptMode::Remove
            } else {
                EncryptMode::Add
            },
            protection: Protection::default(),
            rotate: RotateAngle::Right,
            rotate_pages: String::new(),
            layers: Layers::default(),
            compress: CompressLevel::Medium,
            arrangement: None,
            page_view: None,
            renderer: None,
            output_folder: String::new(),
            output_name: String::new(),
            name_edited: false,
            extra_password: false,
            extra_protection: Protection::default(),
            extra_stamp: false,
            extra_layers: Layers::default(),
            show_extra_password: false,
            show_extra_stamp: false,
            status: String::new(),
            status_kind: Kind::Normal,
            details: String::new(),
            show_details: false,
            last_outputs: Vec::new(),
            flow: runflow::RunFlow::default(),
            startup: startup.clone(),
        };

        if startup.demo {
            app.load_demo();
        }
        let paths: Vec<PathBuf> = startup.paths.iter().map(PathBuf::from).collect();
        if !paths.is_empty() {
            app.add_paths(&paths);
        }
        if let Some(topic) = &startup.help {
            app.help.open_topic(help::topic_named(topic).unwrap_or(0));
        }
        if startup.show_pages {
            app.op = Op::Arrange;
            app.open_page_view();
        }
        app.update_output_defaults();
        app
    }

    /// Sample entries for pictures of the layout, without needing any PDF files.
    fn load_demo(&mut self) {
        let base = if cfg!(windows) { r"C:\Users\You\Documents\PDFs" } else { "/home/you/Documents/PDFs" };
        for (name, pages, size) in [("Invoice.pdf", 3, 2_150), ("Photos.pdf", 4, 2_290), ("Report.pdf", 6, 3_270)] {
            let mut f = PdfFile::new(Path::new(base).join(name));
            f.pages = Some(pages);
            f.size = size;
            f.state = FileState::Ready;
            self.files.push(f);
        }
        self.output_folder = base.to_string();
        self.set_status(&format!("Added {} PDFs.", self.files.len()), Kind::Normal);
    }

    // ---------------------------------------------------------------------
    // The list
    // ---------------------------------------------------------------------

    fn add_paths(&mut self, paths: &[PathBuf]) {
        let mut found: Vec<PathBuf> = Vec::new();
        let mut ignored = 0;
        for p in paths {
            if p.is_dir() {
                collect_pdfs(p, self.include_subfolders, &mut found);
            } else if is_pdf(p) {
                found.push(p.clone());
            } else {
                ignored += 1;
            }
        }
        found.sort_by_key(|p| natural_key(&p.to_string_lossy()));
        let mut added = 0;
        let mut duplicates = 0;
        for p in found {
            if self.files.iter().any(|f| f.path == p) {
                duplicates += 1;
                continue;
            }
            let mut file = PdfFile::new(p.clone());
            if let Some(exe) = &self.qpdf {
                match qpdf::inspect(exe, &p, None) {
                    Inspection::Pages(n) => {
                        file.pages = Some(n);
                        file.state = FileState::Ready;
                    }
                    Inspection::NeedsPassword => {
                        file.state = FileState::NeedsPassword;
                        file.problem = "This file needs a password.".into();
                    }
                    Inspection::Unreadable(why) => {
                        file.state = FileState::Unreadable;
                        file.problem = why;
                    }
                }
            }
            if self.output_folder.is_empty() {
                self.output_folder = file.folder();
            }
            self.files.push(file);
            added += 1;
        }
        let mut parts = Vec::new();
        if added > 0 {
            parts.push(if added == 1 { "Added 1 PDF.".to_string() } else { format!("Added {added} PDFs.") });
        }
        if added == 0 && duplicates == 0 && ignored == 0 {
            parts.push("No PDFs found there.".into());
        }
        if duplicates > 0 {
            parts.push(if duplicates == 1 { "1 was already in the list.".into() } else { format!("{duplicates} were already in the list.") });
        }
        if ignored > 0 {
            parts.push(if ignored == 1 { "1 item wasn't a PDF.".into() } else { format!("{ignored} items weren't PDFs.") });
        }
        self.set_status(&parts.join(" "), if added > 0 { Kind::Normal } else { Kind::Failure });
        self.list_changed();
    }

    fn list_changed(&mut self) {
        // The arranged pages refer to files by place in the list, so start again when it changes.
        self.arrangement = None;
        self.selected.retain(|i| *i < self.files.len());
        self.update_output_defaults();
    }

    fn move_selected(&mut self, delta: isize) {
        let mut idx: Vec<usize> = self.selected.iter().copied().collect();
        if idx.is_empty() {
            return;
        }
        if delta > 0 {
            idx.reverse();
        }
        let mut new_sel = BTreeSet::new();
        for i in idx {
            let t = i as isize + delta;
            if t < 0 || t >= self.files.len() as isize || new_sel.contains(&(t as usize)) {
                new_sel.insert(i);
            } else {
                self.files.swap(i, t as usize);
                new_sel.insert(t as usize);
            }
        }
        self.selected = new_sel;
        self.list_changed();
    }

    fn remove_selected(&mut self) {
        let sel = std::mem::take(&mut self.selected);
        let mut i = 0;
        self.files.retain(|_| {
            let keep = !sel.contains(&i);
            i += 1;
            keep
        });
        self.anchor = None;
        self.list_changed();
    }

    fn open_page_view(&mut self) {
        if self.files.iter().all(|f| f.state != FileState::Ready) {
            self.set_status("Add PDFs first, then show their pages.", Kind::Failure);
            return;
        }
        self.page_view = Some(PageView::new(&self.files, self.arrangement.as_ref()));
    }

    // ---------------------------------------------------------------------
    // Output defaults
    // ---------------------------------------------------------------------

    fn items_for_operation(&self) -> Vec<&PdfFile> {
        match self.op {
            Op::Merge => self.files.iter().filter(|f| f.include).collect(),
            Op::Extract if !self.extract_from_all => self.selected.iter().filter_map(|i| self.files.get(*i)).collect(),
            _ => self.files.iter().collect(),
        }
    }

    fn default_output_name(&self) -> String {
        let items = self.items_for_operation();
        let one = |suffix: &str, many: &str| {
            if items.len() == 1 { format!("{}-{suffix}", items[0].base_name()) } else { many.to_string() }
        };
        match self.op {
            Op::Combine => "combined".into(),
            Op::Merge => "merged-pages".into(),
            Op::Extract => one("pages", "extracted-pages"),
            Op::Arrange => one("arranged", "arranged-pages"),
            Op::Rotate => one("rotated", "rotated"),
            Op::Stamp => {
                let ending = if self.layers.mode == StampMode::BackgroundOnly { "with-background" } else { "stamped" };
                one(ending, ending)
            }
            Op::Reduce => one("smaller", "smaller"),
            Op::Encrypt => {
                if self.encrypt_mode == EncryptMode::Remove { one("unlocked", "unlocked") } else { one("protected", "protected") }
            }
        }
    }

    fn update_output_defaults(&mut self) {
        if !self.name_edited {
            self.output_name = self.default_output_name();
        }
    }

    fn run_label(&self) -> &'static str {
        match self.op {
            Op::Combine => "Combine PDFs",
            Op::Merge => "Merge Pages",
            Op::Extract => "Extract Pages",
            Op::Arrange => "Save Pages",
            Op::Encrypt => {
                if self.encrypt_mode == EncryptMode::Remove { "Remove Passwords" } else { "Encrypt PDFs" }
            }
            Op::Rotate => "Rotate PDFs",
            Op::Stamp => match self.layers.mode {
                StampMode::StampOnly => "Add Stamp",
                StampMode::BackgroundOnly => "Add Background",
                StampMode::Both => "Add Stamp & Background",
            },
            Op::Reduce => "Reduce Size",
        }
    }

    /// The line under the file name: what will be created.
    fn preview(&self) -> String {
        if self.files.is_empty() || self.output_name.trim().is_empty() {
            return String::new();
        }
        let name = self.output_name.trim().trim_end_matches(".pdf").to_string();
        let items = self.items_for_operation();
        let per_file = matches!(self.op, Op::Encrypt | Op::Rotate | Op::Stamp | Op::Reduce);
        let mut text = if per_file && items.len() > 1 {
            let first: Vec<String> = items.iter().take(2).map(|f| format!("{}-{name}.pdf", f.base_name())).collect();
            let more = if items.len() > 2 { format!(" and {} more", items.len() - 2) } else { String::new() };
            format!("Will create a result for each file: {}{more}", first.join(", "))
        } else if self.op == Op::Extract && self.extract_output != ExtractOutput::OnePdf {
            format!("Will create: {name}-01.pdf, {name}-02.pdf …")
        } else {
            format!("Will create: {name}.pdf")
        };
        let mut extras = Vec::new();
        if self.extra_stamp && self.op != Op::Stamp {
            extras.push("with a stamp / background");
        }
        if self.extra_password && self.op != Op::Encrypt {
            extras.push("protected with a password");
        }
        if !extras.is_empty() {
            text.push_str(&format!("  ·  {}", extras.join(", ")));
        }
        text
    }

    fn set_status(&mut self, text: &str, kind: Kind) {
        self.status = text.to_string();
        self.status_kind = kind;
    }

    /// Remembers settings (not while a screenshot is being taken).
    fn save_settings(&mut self) {
        if self.startup.screenshot.is_some() {
            return;
        }
        self.settings.last_input_folder = self.last_input_folder.clone();
        self.settings.include_subfolders = self.include_subfolders;
        self.settings.save();
    }

    fn set_zoom(&mut self, ctx: &egui::Context, percent: u32) {
        self.settings.zoom = percent;
        self.save_settings();
        ctx.set_zoom_factor(zoom_factor(percent));
    }

    fn set_theme(&mut self, ctx: &egui::Context, choice: ThemeChoice) {
        self.settings.theme = choice;
        self.save_settings();
        self.theme_choice = choice;
        let system_dark = ctx.system_theme().map(|t| t == egui::Theme::Dark);
        self.palette = Palette::resolve(choice, system_dark);
        theme::apply(ctx, &self.palette);
    }

    // ---------------------------------------------------------------------
    // Screenshots
    // ---------------------------------------------------------------------

    /// `--screenshot file.png`: draw about 120 frames, save the window's picture and exit.
    fn handle_screenshot(&mut self, ctx: &egui::Context) {
        let Some(path) = self.startup.screenshot.clone() else { return };
        self.frames += 1;
        ctx.request_repaint(); // keep drawing even when the window isn't focused
        // With --show-pages, wait (up to about 10 seconds more) for the page pictures.
        let pictures_pending = self.startup.show_pages && self.frames < SCREENSHOT_FRAMES * 5 && !self.renderer.as_ref().is_some_and(|r| r.idle());
        if self.frames >= SCREENSHOT_FRAMES && !self.screenshot_requested && !pictures_pending {
            self.screenshot_requested = true;
            let slot = self.screenshot_slot.clone();
            ctx.request_screenshot(move |image| {
                *slot.lock().unwrap() = Some(image);
            });
        }
        let image = self.screenshot_slot.lock().unwrap().take();
        if let Some(image) = image {
            let [w, h] = image.resolution();
            let mut raw = Vec::with_capacity(w * h * 4);
            for px in image.pixels().iter() {
                raw.extend_from_slice(&[px.r(), px.g(), px.b(), px.a()]);
            }
            if let Some(parent) = Path::new(&path).parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            match image::save_buffer(&path, &raw, w as u32, h as u32, image::ColorType::Rgba8) {
                Ok(()) => {}
                Err(e) => {
                    eprintln!("Couldn't save the screenshot: {e}");
                    std::process::exit(1);
                }
            }
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }
}

// ---------------------------------------------------------------------------
// Drawing
// ---------------------------------------------------------------------------

impl eframe::App for PdfManagerApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.handle_screenshot(&ctx);

        // Files dropped onto the window.
        let dropped: Vec<PathBuf> = ctx.input(|i| i.raw.dropped_files.iter().filter_map(|f| Some(f.path().to_path_buf())).collect());
        if !dropped.is_empty() {
            self.add_paths(&dropped);
        }

        self.drive_run(&ctx);
        let busy = self.busy();
        let p = self.palette;
        let panel = |margin: i8| egui::Frame::new().fill(p.back).inner_margin(egui::Margin::symmetric(14, margin));

        egui::Panel::bottom("statusbar")
            .frame(egui::Frame::new().fill(p.surface).stroke(Stroke::new(1.0, p.border)).inner_margin(egui::Margin::symmetric(10, 4)))
            .show(ui, |ui| self.status_bar(ui));
        egui::Panel::bottom("actions")
            .frame(panel(8))
            .show(ui, |ui| self.actions(ui));
        egui::Panel::bottom("step3")
            .frame(panel(4))
            .show(ui, |ui| { ui.add_enabled_ui(!busy, |ui| self.step3(ui)); });
        egui::Panel::bottom("step2")
            .frame(panel(4))
            .show(ui, |ui| { ui.add_enabled_ui(!busy, |ui| self.step2(ui)); });
        egui::Panel::top("header")
            .frame(panel(8))
            .show(ui, |ui| self.header(ui));
        egui::CentralPanel::default()
            .frame(panel(4))
            .show(ui, |ui| { ui.add_enabled_ui(!busy, |ui| self.step1(ui)); });

        if ctx.input(|i| i.key_pressed(egui::Key::F1)) {
            let topic = help::topic_for(self.op);
            self.help.open_topic(topic);
        }
        self.dialogs(&ctx);
        self.run_dialogs(&ctx);
        let status = match (&self.qpdf, &self.qpdf_version) {
            (Some(_), Some(v)) => format!("QPDF {v} is ready"),
            _ => "QPDF not found".to_string(),
        };
        self.help.show(&ctx, &self.palette, &status);
    }
}

/// The first design looked like "130%", so 100% is that design scaled down to match.
fn zoom_factor(percent: u32) -> f32 {
    percent as f32 / 100.0 * 0.78
}

fn big_button(ui: &mut egui::Ui, text: &str, enabled: bool) -> egui::Response {
    ui.add_enabled(enabled, egui::Button::new(text).min_size(Vec2::new(0.0, 32.0)))
}

impl PdfManagerApp {
    fn header(&mut self, ui: &mut egui::Ui) {
        let p = self.palette;
        ui.horizontal(|ui| {
            logo(ui, 46.0);
            ui.vertical(|ui| {
                ui.add_space(2.0);
                ui.label(RichText::new("PDF Manager -R").size(21.0).strong());
                ui.label(RichText::new("Combine, merge, extract and protect PDFs").size(13.0).color(p.muted));
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let mut choice = self.theme_choice;
                for (label, value) in [("🖵  Same as System", ThemeChoice::Auto), ("🌙  Dark", ThemeChoice::Dark), ("☀  Light", ThemeChoice::Light)] {
                    let on = self.theme_choice == value;
                    let b = egui::Button::new(label)
                        .fill(if on { p.accent_soft } else { p.button })
                        .stroke(Stroke::new(if on { 2.0 } else { 1.0 }, if on { p.accent } else { p.border }))
                        .min_size(Vec2::new(0.0, 32.0));
                    if ui.add(b).clicked() {
                        choice = value;
                    }
                }
                ui.label("Theme:");
                ui.add_space(18.0);
                let mut zoom = self.settings.zoom;
                for value in crate::settings::ZOOMS.iter().rev() {
                    let on = self.settings.zoom == *value;
                    let b = egui::Button::new(format!("{value}%"))
                        .fill(if on { p.accent_soft } else { p.button })
                        .stroke(Stroke::new(if on { 2.0 } else { 1.0 }, if on { p.accent } else { p.border }))
                        .min_size(Vec2::new(0.0, 32.0));
                    if ui.add(b).on_hover_text("Make the whole window smaller or bigger").clicked() {
                        zoom = *value;
                    }
                }
                ui.label("Zoom:");
                ui.add_space(18.0);
                if zoom != self.settings.zoom {
                    let ctx = ui.ctx().clone();
                    self.set_zoom(&ctx, zoom);
                }
                if ui.add(egui::Button::new("?  Help").min_size(Vec2::new(80.0, 32.0))).clicked() {
                    let topic = help::topic_for(self.op);
                    self.help.open_topic(topic);
                }
                if choice != self.theme_choice {
                    let ctx = ui.ctx().clone();
                    self.set_theme(&ctx, choice);
                }
            });
        });
    }

    fn step1(&mut self, ui: &mut egui::Ui) {
        let p = self.palette;
        ui.label(RichText::new("1. Add your PDFs").size(16.0).strong());
        ui.add_space(2.0);
        ui.horizontal_wrapped(|ui| {
            if big_button(ui, "📄  Add PDF…", true).clicked() {
                let mut dialog = rfd::FileDialog::new().set_title("Add PDFs").add_filter("PDF files", &["pdf"]);
                if let Some(dir) = &self.last_input_folder {
                    dialog = dialog.set_directory(dir);
                }
                if let Some(files) = dialog.pick_files() {
                    self.last_input_folder = files.first().and_then(|f| f.parent().map(|p| p.to_path_buf()));
                    self.save_settings();
                    self.add_paths(&files);
                }
            }
            if big_button(ui, "📁  Add Folder…", true).clicked() {
                let mut dialog = rfd::FileDialog::new().set_title("Add every PDF in this folder");
                if let Some(dir) = &self.last_input_folder {
                    dialog = dialog.set_directory(dir);
                }
                if let Some(folder) = dialog.pick_folder() {
                    self.last_input_folder = Some(folder.clone());
                    self.save_settings();
                    self.add_paths(&[folder]);
                }
            }
            if ui.checkbox(&mut self.include_subfolders, "Include subfolders").changed() {
                self.save_settings();
            }
            ui.add_space(14.0);
            let has_sel = !self.selected.is_empty();
            if big_button(ui, "⬆  Move Up", has_sel).clicked() {
                self.move_selected(-1);
            }
            if big_button(ui, "⬇  Move Down", has_sel).clicked() {
                self.move_selected(1);
            }
            if big_button(ui, "⇅  Sort A–Z", self.files.len() > 1).clicked() {
                self.files.sort_by_key(|f| natural_key(&f.name()));
                self.selected.clear();
                self.list_changed();
            }
            if big_button(ui, "🗑  Remove", has_sel).clicked() {
                self.remove_selected();
            }
            if big_button(ui, "✕  Clear All", !self.files.is_empty()).clicked() {
                self.files.clear();
                self.selected.clear();
                self.list_changed();
            }
        });
        ui.add_space(4.0);

        let merge = self.op == Op::Merge;
        let ctrl = ui.input(|i| i.modifiers.command);
        let shift = ui.input(|i| i.modifiers.shift);
        let mut clicked: Option<usize> = None;
        let mut double_clicked: Option<usize> = None;
        let mut toggled: Vec<usize> = Vec::new();
        let mut drag_started: Option<usize> = None;
        let mut row_rects: Vec<(usize, egui::Rect)> = Vec::new();

        egui::Frame::new()
            .fill(p.surface)
            .stroke(Stroke::new(1.0, p.border))
            .show(ui, |ui| {
                let height = ui.available_height().max(120.0);
                ui.set_min_height(height);
                ui.set_max_height(height);
                ui.set_width(ui.available_width());
                let mut table = TableBuilder::new(ui)
                    .striped(false)
                    .resizable(false)
                    .sense(Sense::click())
                    .min_scrolled_height(0.0)
                    .max_scroll_height(height - 36.0)
                    .cell_layout(egui::Layout::left_to_right(egui::Align::Center));
                table = table.column(Column::exact(26.0));
                if merge {
                    table = table.column(Column::exact(50.0));
                }
                table = table.column(Column::exact(42.0)).column(Column::remainder().at_least(160.0).clip(true)).column(Column::exact(64.0));
                if merge {
                    table = table.column(Column::exact(140.0));
                }
                table = table.column(Column::exact(76.0)).column(Column::exact(130.0)).column(Column::remainder().at_least(180.0).clip(true));

                let header_bg = p.header;
                table
                    .header(34.0, |mut h| {
                        let cell = |text: &str, h: &mut egui_extras::TableRow| {
                            h.col(|ui| {
                                let r = ui.max_rect();
                                ui.painter().rect_filled(r.expand2(Vec2::new(4.0, 0.0)), CornerRadius::ZERO, header_bg);
                                ui.label(RichText::new(text).strong());
                            });
                        };
                        cell("", &mut h);
                        if merge {
                            cell("Use", &mut h);
                        }
                        cell("#", &mut h);
                        cell("File Name", &mut h);
                        cell("Pages", &mut h);
                        if merge {
                            cell("Pages to Use", &mut h);
                        }
                        cell("Size", &mut h);
                        cell("Status", &mut h);
                        cell("Folder", &mut h);
                    })
                    .body(|body| {
                        let n = self.files.len();
                        let selected = &self.selected;
                        let files = &mut self.files;
                        body.rows(32.0, n, |mut row| {
                            let i = row.index();
                            row.set_selected(selected.contains(&i));
                            let f = &mut files[i];
                            row.col(|ui| {
                                // The handle: press and drag it to move this PDF up or down the list.
                                let (rect, resp) = ui.allocate_exact_size(Vec2::new(20.0, 26.0), Sense::click_and_drag());
                                if resp.hovered() {
                                    ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
                                }
                                if resp.dragged() {
                                    ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
                                }
                                if resp.drag_started() {
                                    drag_started = Some(i);
                                }
                                let color = if resp.hovered() || resp.dragged() { p.accent } else { p.muted };
                                for k in -1..=1 {
                                    let y = rect.center().y + k as f32 * 4.5;
                                    ui.painter().line_segment([egui::pos2(rect.center().x - 6.0, y), egui::pos2(rect.center().x + 6.0, y)], Stroke::new(1.5, color));
                                }
                            });
                            if merge {
                                row.col(|ui| {
                                    ui.add_space(12.0);
                                    if ui.checkbox(&mut f.include, "").changed() {
                                        toggled.push(i);
                                    }
                                });
                            }
                            row.col(|ui| {
                                ui.label((i + 1).to_string());
                            });
                            row.col(|ui| {
                                ui.label(f.name());
                            });
                            row.col(|ui| {
                                ui.label(f.pages.map(|n| n.to_string()).unwrap_or_else(|| "–".into()));
                            });
                            if merge {
                                row.col(|ui| {
                                    let ok = f.pages.is_none() || crate::pagerange::parse(&f.pages_text, f.pages).is_ok();
                                    let mut text = RichText::new("");
                                    if !ok {
                                        text = text.color(Color32::from_rgb(190, 40, 40));
                                    }
                                    let edit = egui::TextEdit::singleline(&mut f.pages_text)
                                        .desired_width(120.0)
                                        .background_color(if p.dark { Color32::from_rgb(70, 62, 30) } else { Color32::from_rgb(255, 247, 215) })
                                        .text_color(if ok { p.text } else { p.error });
                                    let _ = text;
                                    ui.add(edit);
                                });
                            }
                            row.col(|ui| {
                                ui.label(f.size_text());
                            });
                            row.col(|ui| {
                                let color = match f.state {
                                    FileState::NeedsPassword | FileState::Unreadable => p.error,
                                    _ => p.text,
                                };
                                ui.label(RichText::new(f.status_text()).color(color));
                            });
                            row.col(|ui| {
                                ui.label(RichText::new(f.folder()).color(p.muted));
                            });
                            row_rects.push((i, row.response().rect));
                            if row.response().double_clicked() {
                                double_clicked = Some(i);
                            }
                            if row.response().clicked() {
                                clicked = Some(i);
                            }
                        });
                    });

                if self.files.is_empty() {
                    let r = ui.max_rect();
                    ui.painter().text(
                        r.center() + Vec2::new(0.0, 10.0),
                        egui::Align2::CENTER_CENTER,
                        "Drag PDFs or folders here, or use Add PDF and Add Folder above.",
                        egui::FontId::proportional(16.0),
                        p.muted,
                    );
                }
            });

        // Dragging a row by its handle.
        if let Some(i) = drag_started {
            self.drag_from = Some(i);
        }
        if let Some(from) = self.drag_from {
            let ctx = ui.ctx().clone();
            if let (Some(pos), false) = (ctx.pointer_latest_pos(), row_rects.is_empty()) {
                let mut insert = row_rects.last().map(|(i, _)| i + 1).unwrap_or(0);
                for (i, r) in &row_rects {
                    if pos.y < r.center().y {
                        insert = *i;
                        break;
                    }
                }
                let line_y = row_rects.iter().find(|(i, _)| *i == insert).map(|(_, r)| r.top()).unwrap_or_else(|| row_rects.last().unwrap().1.bottom());
                let x0 = row_rects[0].1.left();
                let x1 = row_rects[0].1.right();
                let painter = ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::new("drag-line")));
                painter.line_segment([egui::pos2(x0, line_y), egui::pos2(x1, line_y)], Stroke::new(3.0, p.accent));
                ctx.set_cursor_icon(egui::CursorIcon::Grabbing);
                if ctx.input(|i| i.pointer.any_released()) {
                    self.drag_from = None;
                    if from < self.files.len() {
                        let item = self.files.remove(from);
                        let to = if insert > from { insert - 1 } else { insert }.min(self.files.len());
                        self.files.insert(to, item);
                        self.selected = BTreeSet::from([to]);
                        self.anchor = Some(to);
                        self.list_changed();
                    }
                }
            } else if ctx.input(|i| i.pointer.any_released()) {
                self.drag_from = None;
            }
        }

        if let Some(i) = double_clicked {
            self.ask_password_for(i);
        }
        if !toggled.is_empty() {
            self.update_output_defaults();
        }
        if let Some(i) = clicked {
            if shift && self.anchor.is_some() {
                let a = self.anchor.unwrap();
                self.selected = (a.min(i)..=a.max(i)).collect();
            } else if ctrl {
                if !self.selected.remove(&i) {
                    self.selected.insert(i);
                }
                self.anchor = Some(i);
            } else {
                self.selected = BTreeSet::from([i]);
                self.anchor = Some(i);
            }
            self.update_output_defaults();
        }
        if !ui.memory(|m| m.focused().is_some()) && ui.input(|i| i.key_pressed(egui::Key::Delete)) && !self.selected.is_empty() {
            self.remove_selected();
        }
    }

    fn step2(&mut self, ui: &mut egui::Ui) {
        let p = self.palette;
        ui.label(RichText::new("2. Choose what to do").size(16.0).strong());
        ui.add_space(2.0);

        // Eight big buttons across the width, each with its icon above its name.
        let gap = 10.0;
        let total = ui.available_width();
        let w = ((total - gap * 7.0) / 8.0).floor();
        let h = 70.0;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            for op in Op::ALL {
                let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, h), Sense::click());
                let on = self.op == op;
                let fill = if on { p.accent_soft } else if resp.hovered() { p.button_hover } else { p.button };
                let stroke = Stroke::new(if on { 2.0 } else { 1.0 }, if on { p.accent } else { p.border });
                ui.painter().rect_filled(rect, CornerRadius::same(3), fill);
                ui.painter().rect_stroke(rect, CornerRadius::same(3), stroke, StrokeKind::Inside);
                ui.painter().text(rect.center_top() + Vec2::new(0.0, 8.0), egui::Align2::CENTER_TOP, op.icon(), egui::FontId::proportional(22.0), p.text);
                let label = op.label();
                let font = egui::FontId::proportional(14.5);
                // Long names go onto two lines.
                if let Some(space) = label.find(" & ").map(|i| i + 2).or_else(|| label.find(" / ").map(|i| i + 2)).or_else(|| (label.len() > 14).then(|| label.find(' ').unwrap_or(0))) {
                    if space > 0 {
                        let (a, b) = label.split_at(space);
                        ui.painter().text(rect.center_top() + Vec2::new(0.0, 33.0), egui::Align2::CENTER_TOP, a.trim(), font.clone(), p.text);
                        ui.painter().text(rect.center_top() + Vec2::new(0.0, 49.0), egui::Align2::CENTER_TOP, b.trim(), font, p.text);
                    }
                } else {
                    ui.painter().text(rect.center_top() + Vec2::new(0.0, 41.0), egui::Align2::CENTER_TOP, label, font, p.text);
                }
                if resp.clicked() && !on {
                    self.op = op;
                    self.update_output_defaults();
                }
            }
        });
        ui.add_space(4.0);

        egui::Frame::new().fill(p.surface).inner_margin(egui::Margin::symmetric(14, 10)).show(ui, |ui| {
            ui.set_min_height(150.0);
            ui.set_max_height(150.0);
            ui.set_width(ui.available_width());
            match self.op {
                Op::Combine => self.options_combine(ui),
                Op::Merge => self.options_merge(ui),
                Op::Extract => self.options_extract(ui),
                Op::Arrange => self.options_arrange(ui),
                Op::Encrypt => self.options_encrypt(ui),
                Op::Rotate => self.options_rotate(ui),
                Op::Stamp => self.options_stamp(ui),
                Op::Reduce => self.options_reduce(ui),
            }
        });
    }

    fn options_combine(&mut self, ui: &mut egui::Ui) {
        ui.label("Joins all the pages of every PDF in the list into one new PDF, in the order shown above. Use Move Up and Move Down to change the order.");
        ui.add_space(8.0);
        ui.checkbox(&mut self.keep_details, "Keep the first PDF's bookmarks and document details (title, author)");
    }

    fn options_merge(&mut self, ui: &mut egui::Ui) {
        let p = self.palette;
        ui.label("Builds one new PDF from only the pages you choose. In the list above, tick the PDFs you need and type the pages for each one in the Pages to Use column, for example 1-10 in the first PDF and 5 in the second. You can also type lists like 1-3, 5, 8-end, or odd or even.");
        ui.add_space(10.0);
        ui.horizontal(|ui| {
            if big_button(ui, "Tick All", true).clicked() {
                self.files.iter_mut().for_each(|f| f.include = true);
                self.update_output_defaults();
            }
            if big_button(ui, "Untick All", true).clicked() {
                self.files.iter_mut().for_each(|f| f.include = false);
                self.update_output_defaults();
            }
            let used = self.files.iter().filter(|f| f.include).count();
            if !self.files.is_empty() {
                ui.label(format!("Using {used} of {} PDFs", self.files.len()));
            }
            ui.hyperlink_to(RichText::new("Page range help").color(p.accent), "https://qpdf.readthedocs.io/en/stable/cli.html#page-ranges");
        });
    }

    fn options_extract(&mut self, ui: &mut egui::Ui) {
        let p = self.palette;
        ui.horizontal(|ui| {
            ui.label("Pages to extract:");
            ui.add(egui::TextEdit::singleline(&mut self.extract_pages).desired_width(260.0).hint_text("1-3, 5, 8-end"));
            ui.colored_label(p.muted, "e.g. 1-3, 5, 8-end, odd, even");
        });
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.label("Take them from:");
            if ui.radio_value(&mut self.extract_from_all, false, "The PDF selected in the list").changed() { self.update_output_defaults(); }
            if ui.radio_value(&mut self.extract_from_all, true, "Every PDF in the list").changed() { self.update_output_defaults(); }
        });
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.label("Save them as:");
            ui.radio_value(&mut self.extract_output, ExtractOutput::OnePdf, "One PDF");
            ui.radio_value(&mut self.extract_output, ExtractOutput::EachPage, "One PDF per page");
            ui.radio_value(&mut self.extract_output, ExtractOutput::EveryN, "A new PDF every");
            ui.add_enabled(self.extract_output == ExtractOutput::EveryN, egui::DragValue::new(&mut self.split_every).range(1..=9999));
            ui.label("pages");
        });
    }

    fn options_arrange(&mut self, ui: &mut egui::Ui) {
        let p = self.palette;
        ui.label("See every page of the PDFs in the list as a small picture. Drag pages into a new order and remove the ones you don't want, then save them as one new PDF.");
        ui.add_space(10.0);
        ui.horizontal(|ui| {
            let b = egui::Button::new(RichText::new("▦  Show Page Thumbnails…").size(15.5).strong()).min_size(Vec2::new(290.0, 48.0));
            if ui.add(b).clicked() {
                self.open_page_view();
            }
            if ui.add_enabled(self.arrangement.is_some(), egui::Button::new("↺  Start Over").min_size(Vec2::new(150.0, 48.0))).clicked() {
                self.arrangement = None;
                self.set_status("Back to every page, in list order.", Kind::Normal);
            }
            ui.add_space(8.0);
            let text = if self.files.is_empty() {
                "Add PDFs in step 1 first.".to_string()
            } else if let Some(a) = &self.arrangement {
                pageview::describe(a, &self.files)
            } else {
                let total: u32 = self.files.iter().filter_map(|f| f.pages).sum();
                format!("Not arranged yet: all {total} pages, in list order.")
            };
            ui.colored_label(p.text, text);
        });
    }

    fn options_encrypt(&mut self, ui: &mut egui::Ui) {
        let p = self.palette;
        ui.horizontal(|ui| {
            ui.label(RichText::new("What to do:").strong());
            ui.add_space(30.0);
            if ui.radio_value(&mut self.encrypt_mode, EncryptMode::Add, "Add a password (encrypt)").changed() { self.update_output_defaults(); }
            ui.add_space(30.0);
            if ui.radio_value(&mut self.encrypt_mode, EncryptMode::Remove, "Remove the password (decrypt)").changed() { self.update_output_defaults(); }
        });
        ui.add_space(6.0);
        let adding = self.encrypt_mode == EncryptMode::Add;
        ui.add_enabled_ui(adding, |ui| {
            protection_fields(ui, &mut self.protection, &p);
        });
        ui.add_space(4.0);
        ui.label(if adding {
            "Every PDF in the list gets its own protected copy, using strong AES 256-bit encryption. Your original files aren't changed. A forgotten password can't be recovered."
        } else {
            "Every locked PDF in the list gets an unlocked copy, with no password and no limits on printing, copying or editing. You're asked for any password not typed yet. Originals aren't changed; PDFs without a password are skipped."
        });
    }

    fn options_rotate(&mut self, ui: &mut egui::Ui) {
        let p = self.palette;
        ui.label("Turns pages the right way up. Every PDF in the list gets its own rotated copy. Nothing on the page is lost, and you can turn them back any time.");
        ui.add_space(10.0);
        ui.horizontal(|ui| {
            ui.label("Turn the pages:");
            ui.radio_value(&mut self.rotate, RotateAngle::Right, "90° clockwise");
            ui.radio_value(&mut self.rotate, RotateAngle::Left, "90° anticlockwise");
            ui.radio_value(&mut self.rotate, RotateAngle::Half, "Upside down (180°)");
        });
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.label("Pages to turn:");
            ui.add(egui::TextEdit::singleline(&mut self.rotate_pages).desired_width(200.0).hint_text("All"));
            ui.colored_label(p.muted, "Leave empty for every page, or type 2, 4-6 or even.");
        });
    }

    fn options_stamp(&mut self, ui: &mut egui::Ui) {
        ui.label("Puts a stamp on top of each page (a logo, watermark or \"Approved\" mark), a background behind it (a letterhead or paper design), or both at once. A background only shows where pages are see-through, so scanned pages hide it.");
        ui.add_space(6.0);
        let mut layers = self.layers.clone();
        layers_fields(ui, &mut layers, &self.palette, false);
        if layers.mode != self.layers.mode {
            self.layers = layers;
            self.update_output_defaults();
        } else {
            self.layers = layers;
        }
    }

    fn options_reduce(&mut self, ui: &mut egui::Ui) {
        ui.label("Makes a smaller copy of every PDF in the list. Text and page layout stay the same; stronger levels save photos and scans at lower quality.");
        ui.add_space(6.0);
        ui.radio_value(&mut self.compress, CompressLevel::Normal, "Normal: repacks the file with no change in quality");
        ui.radio_value(&mut self.compress, CompressLevel::Medium, "Medium: photos kept at good quality (recommended)");
        ui.radio_value(&mut self.compress, CompressLevel::High, "High: photos at lower quality for a smaller file");
        ui.radio_value(&mut self.compress, CompressLevel::Extreme, "Extreme: smallest file; photos look visibly softer, and document details, page labels and accessibility tags are removed");
    }

    fn step3(&mut self, ui: &mut egui::Ui) {
        let p = self.palette;
        ui.label(RichText::new("3. Choose where to save").size(16.0).strong());
        ui.add_space(2.0);
        // Folder and file name side by side on one row.
        let browse_w = 112.0;
        let spacing = ui.spacing().item_spacing.x;
        let fixed = 58.0 + browse_w + 74.0 + 34.0 + spacing * 6.0;
        let edit_total = (ui.available_width() - fixed).max(300.0);
        let folder_w = (edit_total * 0.62).floor();
        let name_w = edit_total - folder_w;
        ui.horizontal(|ui| {
            ui.add_sized([58.0, 28.0], egui::Label::new("Folder:"));
            ui.add_sized([folder_w, 30.0], egui::TextEdit::singleline(&mut self.output_folder).hint_text("Choose the folder to save in"));
            if ui.add(egui::Button::new("📂  Browse…").min_size(Vec2::new(browse_w, 30.0))).clicked() {
                if let Some(folder) = rfd::FileDialog::new().set_title("Choose where to save").pick_folder() {
                    self.output_folder = folder.to_string_lossy().into_owned();
                }
            }
            ui.add_sized([74.0, 28.0], egui::Label::new("File name:"));
            let before = self.output_name.clone();
            ui.add_sized([name_w, 30.0], egui::TextEdit::singleline(&mut self.output_name));
            ui.label(".pdf");
            if self.output_name != before {
                self.name_edited = !self.output_name.trim().is_empty();
            }
        });
        let preview = self.preview();
        ui.horizontal(|ui| {
            ui.add_space(64.0);
            ui.colored_label(p.muted, preview);
        });
        ui.horizontal(|ui| {
            ui.label("Also:");
            ui.add_space(12.0);
            // Encrypt / Decrypt has its own password settings, Stamp & Background its own stamp.
            let password_ok = self.op != Op::Encrypt;
            let stamp_ok = self.op != Op::Stamp;
            ui.add_enabled_ui(password_ok, |ui| {
                if ui.checkbox(&mut self.extra_password, "Protect with a password").changed() && self.extra_password {
                    self.show_extra_password = true;
                }
                if ui.add(egui::Button::new("🔒  Password…").min_size(Vec2::new(0.0, 28.0))).clicked() {
                    self.show_extra_password = true;
                }
            });
            ui.add_space(24.0);
            ui.add_enabled_ui(stamp_ok, |ui| {
                if ui.checkbox(&mut self.extra_stamp, "Add a stamp / background").changed() && self.extra_stamp {
                    self.show_extra_stamp = true;
                }
                if ui.add(egui::Button::new("◈  Stamp & Background…").min_size(Vec2::new(0.0, 28.0))).clicked() {
                    self.show_extra_stamp = true;
                }
            });
            if !password_ok && self.extra_password {
                ui.colored_label(p.muted, "Encrypt / Decrypt uses its own password settings");
            }
            if !stamp_ok && self.extra_stamp {
                ui.colored_label(p.muted, "Stamp & Background uses its own settings above");
            }
        });
    }

    fn actions(&mut self, ui: &mut egui::Ui) {
        let p = self.palette;
        ui.horizontal(|ui| {
            let color = match self.status_kind {
                Kind::Normal => p.text,
                Kind::Success => p.success,
                Kind::Failure => p.error,
            };
            let mut text = RichText::new(&self.status).size(15.0).color(color);
            if self.status_kind != Kind::Normal {
                text = text.strong();
            }
            ui.label(text);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if self.busy() {
                    let cancel = egui::Button::new(RichText::new("✕  Cancel").size(15.0).strong()).min_size(Vec2::new(120.0, 38.0));
                    if ui.add(cancel).clicked() {
                        self.cancel_run();
                    }
                    ui.spinner();
                } else {
                    let label = self.run_label();
                    let run = egui::Button::new(RichText::new(label).size(15.0).strong().color(p.accent_text))
                        .fill(p.accent)
                        .min_size(Vec2::new(190.0, 38.0));
                    if ui.add(run).clicked() {
                        self.begin_run();
                    }
                }
                let has = !self.last_outputs.is_empty();
                if ui.add_enabled(has, egui::Button::new("📁  Open Folder").min_size(Vec2::new(0.0, 32.0))).clicked() {
                    if let Some(dir) = self.last_outputs.first().and_then(|f| f.parent()) {
                        let _ = open_path(dir);
                    }
                }
                if ui.add_enabled(has, egui::Button::new("📄  Open File").min_size(Vec2::new(0.0, 32.0))).clicked() {
                    if let Some(f) = self.last_outputs.first() {
                        let _ = open_path(f);
                    }
                }
                let label = if self.show_details { "Hide details" } else { "Show details" };
                if ui.link(RichText::new(label).color(p.accent)).clicked() {
                    self.show_details = !self.show_details;
                }
            });
        });
        if self.show_details {
            ui.add_space(4.0);
            egui::ScrollArea::vertical().max_height(60.0).show(ui, |ui| {
                ui.add(egui::TextEdit::multiline(&mut self.details).desired_width(f32::INFINITY).font(egui::TextStyle::Monospace).interactive(false));
            });
        }
    }

    fn status_bar(&mut self, ui: &mut egui::Ui) {
        let p = self.palette;
        ui.horizontal(|ui| {
            match (&self.qpdf, &self.qpdf_version) {
                (Some(path), Some(v)) => ui.label(format!("QPDF {v} is ready")).on_hover_text(path.to_string_lossy()),
                _ => ui.colored_label(p.error, "QPDF not found"),
            };
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.link(RichText::new("Use a different QPDF…").color(p.accent)).clicked() {
                    if let Some(file) = rfd::FileDialog::new().set_title("Find qpdf").pick_file() {
                        if let Some(v) = qpdf::version(&file) {
                            self.qpdf_version = Some(v);
                            self.settings.qpdf_path = Some(file.clone());
                            self.qpdf = Some(file);
                            self.save_settings();
                        } else {
                            self.set_status("That program isn't a working copy of QPDF.", Kind::Failure);
                        }
                    }
                }
            });
        });
    }

    fn dialogs(&mut self, ctx: &egui::Context) {
        let p = self.palette;
        // The page view.
        if let Some(view) = &mut self.page_view {
            let qpdf_path = self.qpdf.clone();
            let renderer = self.renderer.get_or_insert_with(|| crate::render::PageRenderer::new(ctx, qpdf_path));
            match view.show(ctx, &self.files, &p, renderer) {
                Outcome::Open => {}
                Outcome::Cancel => self.page_view = None,
                Outcome::Use(pages) => {
                    let untouched = pageview::all_pages(&self.files);
                    self.arrangement = if pages == untouched { None } else { Some(pages) };
                    self.page_view = None;
                    self.set_status("Pages arranged. Choose where to save, then press Save Pages.", Kind::Normal);
                }
            }
        }

        // Step 3's password settings.
        let mut open = self.show_extra_password;
        let mut done = false;
        if open {
            egui::Window::new("Protect the new PDFs with a password")
                .collapsible(false)
                .resizable(false)
                .open(&mut open)
                .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
                .show(ctx, |ui| {
                    ui.set_width(520.0);
                    ui.label("Every new PDF this makes gets this password, using strong AES 256-bit encryption. A forgotten password can't be recovered.");
                    ui.add_space(8.0);
                    protection_fields(ui, &mut self.extra_protection, &p);
                    ui.add_space(8.0);
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button("Cancel").clicked() {
                            self.extra_password = false;
                            done = true;
                        }
                        if ui.add(egui::Button::new(RichText::new("OK").strong().color(p.accent_text)).fill(p.accent).min_size(Vec2::new(100.0, 34.0))).clicked() {
                            self.extra_password = true;
                            done = true;
                        }
                    });
                });
        }
        self.show_extra_password = open && !done;
        if !open {
            self.extra_password = self.extra_password && !self.extra_protection.open_password.is_empty();
        }

        // Step 3's stamp / background settings.
        let mut open = self.show_extra_stamp;
        let mut done = false;
        if open {
            egui::Window::new("Add a stamp / background to the new PDFs")
                .collapsible(false)
                .resizable(false)
                .open(&mut open)
                .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
                .show(ctx, |ui| {
                    ui.set_width(680.0);
                    ui.label("Every new PDF this makes gets a page of another PDF on top (a stamp: logo, watermark, \"Approved\") and/or behind (a background: letterhead).");
                    ui.add_space(8.0);
                    layers_fields(ui, &mut self.extra_layers, &p, true);
                    ui.add_space(8.0);
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button("Cancel").clicked() {
                            self.extra_stamp = false;
                            done = true;
                        }
                        if ui.add(egui::Button::new(RichText::new("OK").strong().color(p.accent_text)).fill(p.accent).min_size(Vec2::new(100.0, 34.0))).clicked() {
                            self.extra_stamp = true;
                            done = true;
                        }
                    });
                });
        }
        self.show_extra_stamp = open && !done;
    }
}

// ---------------------------------------------------------------------------
// Shared pieces
// ---------------------------------------------------------------------------

/// The password boxes and limits, used on the Encrypt page and in step 3's settings window.
fn protection_fields(ui: &mut egui::Ui, pr: &mut Protection, p: &Palette) {
    egui::Grid::new(ui.next_auto_id()).num_columns(4).spacing([14.0, 8.0]).show(ui, |ui| {
        ui.label("Password to open:");
        ui.add(egui::TextEdit::singleline(&mut pr.open_password).password(!pr.show).desired_width(210.0));
        ui.label("Permissions password (optional):");
        ui.add(egui::TextEdit::singleline(&mut pr.permissions_password).password(!pr.show).desired_width(210.0));
        ui.end_row();
        ui.label("Type it again:");
        ui.add(egui::TextEdit::singleline(&mut pr.confirm_password).password(!pr.show).desired_width(210.0));
        ui.label("People who open it may:");
        ui.horizontal(|ui| {
            ui.checkbox(&mut pr.allow_print, "Print");
            ui.checkbox(&mut pr.allow_copy, "Copy text");
            ui.checkbox(&mut pr.allow_edit, "Edit");
        });
        ui.end_row();
        ui.label("");
        ui.checkbox(&mut pr.show, "Show passwords");
        ui.end_row();
    });
    if pr.open_password != pr.confirm_password && !pr.confirm_password.is_empty() {
        ui.colored_label(p.error, "The two passwords don't match.");
    }
}

/// Stamp and background choices, used on the Stamp page and in step 3's settings window.
fn layers_fields(ui: &mut egui::Ui, l: &mut Layers, p: &Palette, dialog: bool) {
    ui.horizontal(|ui| {
        ui.label(RichText::new("Add:").strong());
        ui.add_space(30.0);
        ui.radio_value(&mut l.mode, StampMode::StampOnly, if dialog { "A stamp only" } else { "A stamp only, on top" });
        ui.radio_value(&mut l.mode, StampMode::BackgroundOnly, if dialog { "A background only" } else { "A background only, behind" });
        ui.radio_value(&mut l.mode, StampMode::Both, if dialog { "Both" } else { "Both a stamp and a background" });
    });
    ui.add_space(4.0);
    let stamp_on = l.mode != StampMode::BackgroundOnly;
    let background_on = l.mode != StampMode::StampOnly;
    egui::Grid::new(ui.next_auto_id()).num_columns(5).spacing([10.0, 6.0]).show(ui, |ui| {
        layer_row(ui, "Stamp PDF:", "Choose a PDF with the stamp on it (logo, watermark, mark)", &mut l.stamp_file, &mut l.stamp_page, stamp_on);
        layer_row(ui, "Background PDF:", "Choose a PDF with the background on it (letterhead, design)", &mut l.background_file, &mut l.background_page, background_on);
        ui.label("Put them on pages:");
        ui.add_sized([140.0, 30.0], egui::TextEdit::singleline(&mut l.pages).hint_text("All"));
        ui.colored_label(p.muted, "of each PDF, e.g. 1 or 2-end");
        ui.end_row();
    });
}

fn layer_row(ui: &mut egui::Ui, label: &str, hint: &str, file: &mut String, page: &mut u32, enabled: bool) {
    ui.add_enabled_ui(enabled, |ui| ui.label(label));
    ui.add_enabled_ui(enabled, |ui| ui.add_sized([420.0, 30.0], egui::TextEdit::singleline(file).hint_text(hint).interactive(false)));
    if ui.add_enabled(enabled, egui::Button::new("📄  Choose…").min_size(Vec2::new(0.0, 32.0))).clicked() {
        if let Some(f) = rfd::FileDialog::new().set_title(label).add_filter("PDF files", &["pdf"]).pick_file() {
            *file = f.to_string_lossy().into_owned();
        }
    }
    ui.add_enabled_ui(enabled, |ui| ui.label("use page"));
    ui.add_enabled(enabled, egui::DragValue::new(page).range(1..=9999));
    ui.end_row();
}

/// The logo: a blue tile with stacked pages and a red ribbon, drawn from simple shapes.
fn logo(ui: &mut egui::Ui, size: f32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same((size * 0.2) as u8), Color32::from_rgb(38, 99, 200));
    let page = |dx: f32, dy: f32, shade: u8| {
        let r = egui::Rect::from_min_size(rect.min + Vec2::new(size * (0.22 + dx), size * (0.14 + dy)), Vec2::new(size * 0.46, size * 0.58));
        painter.rect_filled(r, CornerRadius::same(3), Color32::from_gray(shade));
    };
    page(0.0, 0.08, 200);
    page(0.08, 0.04, 228);
    page(0.16, 0.0, 255);
    let ribbon = egui::Rect::from_min_size(rect.min + Vec2::new(size * 0.12, size * 0.62), Vec2::new(size * 0.46, size * 0.22));
    painter.rect_filled(ribbon, CornerRadius::same(2), Color32::from_rgb(214, 48, 48));
    painter.text(ribbon.center(), egui::Align2::CENTER_CENTER, "PDF", egui::FontId::proportional(size * 0.17), Color32::WHITE);
}

fn is_pdf(p: &Path) -> bool {
    p.extension().is_some_and(|e| e.eq_ignore_ascii_case("pdf"))
}

fn collect_pdfs(dir: &Path, recurse: bool, out: &mut Vec<PathBuf>) {
    let Ok(read) = std::fs::read_dir(dir) else { return };
    for entry in read.flatten() {
        let path = entry.path();
        if path.is_dir() {
            if recurse {
                collect_pdfs(&path, true, out);
            }
        } else if is_pdf(&path) {
            out.push(path);
        }
    }
}

/// A sort key that puts "file2" before "file10".
fn natural_key(text: &str) -> Vec<(u8, String, u64)> {
    let mut key = Vec::new();
    let mut digits = String::new();
    let mut letters = String::new();
    let flush_letters = |letters: &mut String, key: &mut Vec<(u8, String, u64)>| {
        if !letters.is_empty() {
            key.push((0, letters.to_lowercase(), 0));
            letters.clear();
        }
    };
    for c in text.chars() {
        if c.is_ascii_digit() {
            flush_letters(&mut letters, &mut key);
            digits.push(c);
        } else {
            if !digits.is_empty() {
                key.push((1, String::new(), digits.parse().unwrap_or(0)));
                digits.clear();
            }
            letters.push(c);
        }
    }
    flush_letters(&mut letters, &mut key);
    if !digits.is_empty() {
        key.push((1, String::new(), digits.parse().unwrap_or(0)));
    }
    key
}

fn open_path(path: &Path) -> std::io::Result<()> {
    #[cfg(windows)]
    let mut cmd = std::process::Command::new("explorer");
    #[cfg(target_os = "macos")]
    let mut cmd = std::process::Command::new("open");
    #[cfg(all(unix, not(target_os = "macos")))]
    let mut cmd = std::process::Command::new("xdg-open");
    cmd.arg(path).spawn().map(|_| ())
}










//! From the big button to the result: reads locked PDFs' passwords, checks the request, asks
//! before replacing files, runs QPDF on a background thread and reports back.

use super::*;
use crate::planner::{self, Field, LayerFile, LayerSpec, Request};
use crate::runner::{self, Event};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver};

pub enum PromptTarget {
    File(usize),
    Layer(String),
}

pub struct Prompt {
    target: PromptTarget,
    name: String,
    text: String,
    wrong: bool,
    show: bool,
}

pub struct Handle {
    rx: Receiver<Event>,
    cancel: Arc<AtomicBool>,
}

#[derive(Default)]
pub struct RunFlow {
    /// The big button was pressed and the run hasn't started or finished yet.
    pub wanted: bool,
    handle: Option<Handle>,
    prompt: Option<Prompt>,
    replace: Option<Vec<String>>,
    /// The request that found those files, kept so a free numbered name can be looked for.
    replace_request: Option<planner::Request>,
    replace_ok: bool,
    layer_passwords: HashMap<String, String>,
    skipped: usize,
}

enum Resolve {
    Prompt(Prompt),
    Fail(String),
}

impl PdfManagerApp {
    pub(super) fn busy(&self) -> bool {
        self.flow.wanted || self.flow.handle.is_some()
    }

    pub(super) fn begin_run(&mut self) {
        if self.busy() {
            return;
        }
        self.set_status("", Kind::Normal);
        self.flow.wanted = true;
        self.flow.replace_ok = false;
        self.flow.skipped = 0;
    }

    /// Double-clicking a locked PDF in the list asks for its password straight away.
    pub(super) fn ask_password_for(&mut self, i: usize) {
        if self.busy() || self.flow.prompt.is_some() {
            return;
        }
        if let Some(f) = self.files.get(i) {
            if f.state == FileState::NeedsPassword {
                self.flow.prompt = Some(Prompt { target: PromptTarget::File(i), name: f.name(), text: String::new(), wrong: false, show: false });
            }
        }
    }

    pub(super) fn cancel_run(&mut self) {
        if let Some(h) = &self.flow.handle {
            h.cancel.store(true, Ordering::Relaxed);
            self.set_status("Cancelling…", Kind::Normal);
        } else if self.flow.wanted {
            self.flow.wanted = false;
            self.flow.prompt = None;
            self.flow.replace = None;
            self.set_status("Nothing was changed.", Kind::Normal);
        }
    }

    fn fail(&mut self, message: &str) {
        self.flow.wanted = false;
        self.set_status(message, Kind::Failure);
    }

    /// Called every frame: reads what a running job reports, and moves a pending run along.
    pub(super) fn drive_run(&mut self, ctx: &egui::Context) {
        let mut events = Vec::new();
        if let Some(h) = &self.flow.handle {
            while let Ok(e) = h.rx.try_recv() {
                events.push(e);
            }
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
        }
        for e in events {
            match e {
                Event::Log(text) => {
                    self.details.push_str(&text);
                    self.details.push_str("\n\n");
                }
                Event::Progress(n, total) => {
                    if total >= 2 {
                        self.set_status(&format!("Working… {n} of {total} done"), Kind::Normal);
                    }
                }
                Event::Done(result) => self.finish_run(result),
            }
        }
        if self.flow.wanted && self.flow.handle.is_none() && self.flow.prompt.is_none() && self.flow.replace.is_none() {
            self.advance_run();
        }
    }

    fn finish_run(&mut self, result: runner::OperationResult) {
        self.flow.handle = None;
        self.flow.wanted = false;
        let mut message = result.message.clone();
        match result.outcome {
            runner::Outcome::Succeeded => {
                if self.flow.skipped > 0 {
                    message.push_str(&if self.flow.skipped == 1 {
                        " 1 PDF had no password and was skipped.".to_string()
                    } else {
                        format!(" {} PDFs had no password and were skipped.", self.flow.skipped)
                    });
                }
                self.last_outputs = result.output_files.clone();
                self.set_status(&message, Kind::Success);
                if result.had_warnings {
                    self.show_details = true;
                }
            }
            runner::Outcome::Cancelled => self.set_status(&message, Kind::Normal),
            runner::Outcome::Failed => {
                self.set_status(&message, Kind::Failure);
                self.show_details = true;
            }
        }
    }

    /// The PDFs this operation will work on, as places in the list.
    fn operation_indexes(&self) -> Vec<usize> {
        let remove = self.op == Op::Encrypt && self.encrypt_mode == EncryptMode::Remove;
        (0..self.files.len())
            .filter(|i| {
                let f = &self.files[*i];
                match self.op {
                    Op::Merge => f.include,
                    Op::Extract if !self.extract_from_all => self.selected.contains(i),
                    Op::Encrypt if remove => f.encrypted != Some(false),
                    _ => true,
                }
            })
            .collect()
    }

    fn advance_run(&mut self) {
        let Some(exe) = self.qpdf.clone() else {
            self.fail("QPDF wasn't found. Use \"Use a different QPDF…\" at the bottom of the window.");
            return;
        };

        // Remove the password: first find out which PDFs have one (or limits) at all.
        if self.op == Op::Encrypt && self.encrypt_mode == EncryptMode::Remove {
            for f in &mut self.files {
                if f.state == FileState::NeedsPassword {
                    f.encrypted = Some(true);
                } else if f.state == FileState::Ready && f.encrypted.is_none() {
                    f.encrypted = qpdf::is_encrypted(&exe, &f.path);
                }
            }
            self.flow.skipped = self.files.iter().filter(|f| f.encrypted == Some(false)).count();
            if !self.files.is_empty() && self.flow.skipped == self.files.len() {
                let msg = if self.files.len() == 1 {
                    "This PDF has no password or limits to remove."
                } else {
                    "None of these PDFs has a password or limits to remove."
                };
                self.fail(msg);
                return;
            }
        }

        // Locked PDFs ask for their password.
        let idx = self.operation_indexes();
        if let Some(&i) = idx.iter().find(|&&i| self.files[i].state == FileState::NeedsPassword) {
            self.flow.prompt = Some(Prompt {
                target: PromptTarget::File(i),
                name: self.files[i].name(),
                text: String::new(),
                wrong: false,
                show: false,
            });
            return;
        }

        // The stamp and background PDFs, read now (and their passwords asked for).
        let layers = match self.layer_spec(&exe, &self.layers.clone(), self.op == Op::Stamp) {
            Ok(l) => l,
            Err(Resolve::Prompt(p)) => {
                self.flow.prompt = Some(p);
                return;
            }
            Err(Resolve::Fail(m)) => return self.fail(&m),
        };
        let extra_layers = match (self.extra_stamp && self.op != Op::Stamp).then(|| self.layer_spec(&exe, &self.extra_layers.clone(), true)) {
            None => None,
            Some(Ok(l)) => Some(l),
            Some(Err(Resolve::Prompt(p))) => {
                self.flow.prompt = Some(p);
                return;
            }
            Some(Err(Resolve::Fail(m))) => return self.fail(&m),
        };

        let request = Request {
            op: self.op,
            decrypt: self.op == Op::Encrypt && self.encrypt_mode == EncryptMode::Remove,
            items: idx.iter().map(|&i| planner::Item::from_file(&self.files[i])).collect(),
            output_folder: self.output_folder.clone(),
            output_name: self.output_name.clone(),
            keep_details: self.keep_details,
            extract_pages: self.extract_pages.clone(),
            extract_output: self.extract_output,
            split_every: self.split_every,
            protection: self.protection.clone(),
            rotate: self.rotate,
            rotate_pages: self.rotate_pages.clone(),
            layers,
            compress: self.compress,
            arranged: self.arrangement.as_ref().map(|a| a.iter().map(|p| (p.file, p.page)).collect()),
            extra_protection: (self.extra_password && self.op != Op::Encrypt).then(|| self.extra_protection.clone()),
            extra_layers,
        };

        if let Some(issue) = planner::validate(&request) {
            self.fail(&issue.message);
            self.focus_hint(issue.field);
            return;
        }
        let conflicts = planner::find_conflicts(&request);
        if !conflicts.is_empty() && !self.flow.replace_ok {
            self.flow.replace = Some(conflicts);
            self.flow.replace_request = Some(request.clone());
            return;
        }

        let plan = planner::plan(&request);
        self.details.clear();
        self.last_outputs.clear();
        self.set_status("Working…", Kind::Normal);
        let (tx, rx) = mpsc::channel();
        let cancel = Arc::new(AtomicBool::new(false));
        let cancel2 = cancel.clone();
        let parallel = runner::default_parallelism();
        std::thread::spawn(move || runner::run(plan, exe, cancel2, tx, parallel));
        self.flow.handle = Some(Handle { rx, cancel });
    }

    /// Where the problem is, so the status line can say it (the window has no focus ring to move).
    fn focus_hint(&mut self, field: Field) {
        match field {
            Field::Stamp | Field::ExtraStamp => {}
            Field::OutputFolder | Field::OutputName | Field::FileList | Field::Arrange => {}
            _ => {}
        }
    }

    fn layer_spec(&self, exe: &Path, l: &Layers, needed: bool) -> Result<LayerSpec, Resolve> {
        let want_stamp = needed && l.mode != StampMode::BackgroundOnly;
        let want_background = needed && l.mode != StampMode::StampOnly;
        let stamp = if want_stamp { self.read_layer(exe, &l.stamp_file)? } else { None };
        let background = if want_background { self.read_layer(exe, &l.background_file)? } else { None };
        Ok(LayerSpec { mode: l.mode, stamp, stamp_page: l.stamp_page, background, background_page: l.background_page, pages: l.pages.clone() })
    }

    fn read_layer(&self, exe: &Path, path: &str) -> Result<Option<LayerFile>, Resolve> {
        if path.trim().is_empty() {
            return Ok(None);
        }
        let password = self.flow.layer_passwords.get(path).cloned();
        let name = Path::new(path).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| path.to_string());
        match qpdf::inspect(exe, Path::new(path), password.as_deref()) {
            Inspection::Pages(n) => Ok(Some(LayerFile { path: PathBuf::from(path), name, password, pages: n })),
            Inspection::NeedsPassword => Err(Resolve::Prompt(Prompt {
                target: PromptTarget::Layer(path.to_string()),
                name,
                text: String::new(),
                wrong: password.is_some(),
                show: false,
            })),
            Inspection::Unreadable(why) => Err(Resolve::Fail(format!("{name} can't be read: {why}"))),
        }
    }

    /// The password and replace questions.
    pub(super) fn run_dialogs(&mut self, ctx: &egui::Context) {
        let p = self.palette;
        let mut answer: Option<bool> = None; // Some(true) = OK, Some(false) = Cancel
        if let Some(prompt) = &mut self.flow.prompt {
            egui::Window::new("Password needed")
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
                .show(ctx, |ui| {
                    ui.set_width(420.0);
                    ui.label(format!("{} is locked. Type its password to continue.", prompt.name));
                    if prompt.wrong {
                        ui.colored_label(p.error, "That password didn't work. Try again.");
                    }
                    let edit = ui.add(egui::TextEdit::singleline(&mut prompt.text).password(!prompt.show).desired_width(f32::INFINITY));
                    edit.request_focus();
                    ui.checkbox(&mut prompt.show, "Show password");
                    ui.add_space(6.0);
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button("Cancel").clicked() {
                            answer = Some(false);
                        }
                        let ok = egui::Button::new(RichText::new("OK").strong().color(p.accent_text)).fill(p.accent).min_size(Vec2::new(100.0, 34.0));
                        if ui.add(ok).clicked() || (edit.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter))) {
                            answer = Some(true);
                        }
                    });
                });
        }
        match answer {
            Some(false) => {
                self.flow.prompt = None;
                self.cancel_run();
            }
            Some(true) => self.use_password(),
            None => {}
        }

        let mut replace_answer: Option<bool> = None;
        let mut keep_both = false;
        if let Some(list) = &self.flow.replace {
            egui::Window::new("Replace existing files?")
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
                .show(ctx, |ui| {
                    ui.set_width(460.0);
                    ui.label("These files already exist in the output folder:");
                    egui::ScrollArea::vertical().max_height(140.0).show(ui, |ui| {
                        for n in list.iter().take(30) {
                            ui.label(format!("•  {n}"));
                        }
                        if list.len() > 30 {
                            ui.label(format!("… and {} more", list.len() - 30));
                        }
                    });
                    ui.add_space(6.0);
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button("Cancel").clicked() {
                            replace_answer = Some(false);
                        }
                        let ok = egui::Button::new(RichText::new("Replace").strong().color(p.accent_text)).fill(p.accent).min_size(Vec2::new(100.0, 34.0));
                        if ui.add(ok).clicked() {
                            replace_answer = Some(true);
                        }
                        if ui.add(egui::Button::new("Keep both (add a number)").min_size(Vec2::new(0.0, 34.0))).clicked() {
                            keep_both = true;
                        }
                    });
                });
        }
        if keep_both {
            // Name the new file "name (2)", "name (3)" … using the first name nothing already has.
            if let Some(mut req) = self.flow.replace_request.take() {
                let base = planner::clean_name(&req.output_name);
                let mut chosen = None;
                for n in 2..1000 {
                    req.output_name = format!("{base} ({n})");
                    if planner::find_conflicts(&req).is_empty() {
                        chosen = Some(req.output_name.clone());
                        break;
                    }
                }
                if let Some(name) = chosen {
                    self.output_name = name;
                    self.name_edited = true;
                    self.flow.replace = None;
                    self.set_status("Saving under a new name so nothing is replaced.", Kind::Normal);
                }
            }
        }
        match replace_answer {
            Some(true) => {
                self.flow.replace = None;
                self.flow.replace_ok = true;
            }
            Some(false) => {
                self.flow.replace = None;
                self.flow.wanted = false;
                self.set_status("Nothing was changed. Choose another name or folder.", Kind::Normal);
            }
            None => {}
        }
    }

    /// The password typed for a locked PDF: try it, and ask again when it's wrong.
    fn use_password(&mut self) {
        let Some(exe) = self.qpdf.clone() else { return };
        let Some(prompt) = self.flow.prompt.as_mut() else { return };
        let text = std::mem::take(&mut prompt.text);
        match &prompt.target {
            PromptTarget::File(i) => {
                let i = *i;
                let f = &mut self.files[i];
                f.password = Some(text);
                match qpdf::inspect(&exe, &f.path, f.password.as_deref()) {
                    Inspection::Pages(n) => {
                        f.pages = Some(n);
                        f.state = FileState::Ready;
                        f.problem.clear();
                        self.flow.prompt = None;
                    }
                    Inspection::NeedsPassword => {
                        f.password = None;
                        prompt.wrong = true;
                    }
                    Inspection::Unreadable(why) => {
                        f.state = FileState::Unreadable;
                        f.problem = why;
                        self.flow.prompt = None;
                    }
                }
            }
            PromptTarget::Layer(path) => {
                let path = path.clone();
                match qpdf::inspect(&exe, Path::new(&path), Some(&text)) {
                    Inspection::NeedsPassword => prompt.wrong = true,
                    _ => {
                        self.flow.layer_passwords.insert(path, text);
                        self.flow.prompt = None;
                    }
                }
            }
        }
    }
}


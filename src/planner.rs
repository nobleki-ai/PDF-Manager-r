//! Decides what QPDF must be told. Nothing here touches a file except to look for clashes.
//! A port of the Windows version's `Planner`.

use crate::model::*;
use crate::pagerange;
use std::path::{Path, PathBuf};

/// Stands in for the output file until the runner knows its working folder.
pub const OUTPUT_TOKEN: &str = "<<output>>";

/// A PDF as the planner sees it.
#[derive(Clone, Debug)]
pub struct Item {
    pub path: PathBuf,
    pub name: String,
    pub base: String,
    pub pages: Option<u32>,
    pub password: Option<String>,
    pub size: u64,
    pub pages_text: String,
    pub state: FileState,
}

impl Item {
    pub fn from_file(f: &PdfFile) -> Item {
        Item {
            path: f.path.clone(),
            name: f.name(),
            base: f.base_name(),
            pages: f.pages,
            password: f.password.clone(),
            size: f.size,
            pages_text: f.pages_text.clone(),
            state: f.state,
        }
    }
}

/// A stamp or background PDF, already read by QPDF.
#[derive(Clone, Debug)]
pub struct LayerFile {
    pub path: PathBuf,
    pub name: String,
    pub password: Option<String>,
    pub pages: u32,
}

#[derive(Clone, Debug)]
pub struct LayerSpec {
    pub mode: StampMode,
    pub stamp: Option<LayerFile>,
    pub stamp_page: u32,
    pub background: Option<LayerFile>,
    pub background_page: u32,
    pub pages: String,
}

impl LayerSpec {
    pub fn uses_stamp(&self) -> bool {
        self.mode != StampMode::BackgroundOnly
    }
    pub fn uses_background(&self) -> bool {
        self.mode != StampMode::StampOnly
    }
}

/// Everything the person chose in the window.
#[derive(Clone, Debug)]
pub struct Request {
    pub op: Op,
    /// Encrypt / Decrypt: remove the password instead of adding one.
    pub decrypt: bool,
    pub items: Vec<Item>,
    pub output_folder: String,
    pub output_name: String,
    pub keep_details: bool,
    pub extract_pages: String,
    pub extract_output: ExtractOutput,
    pub split_every: u32,
    pub protection: Protection,
    pub rotate: RotateAngle,
    pub rotate_pages: String,
    pub layers: LayerSpec,
    pub compress: CompressLevel,
    /// Arrange Pages: pages to keep as (index into `items`, page number).
    pub arranged: Option<Vec<(usize, u32)>>,
    pub extra_protection: Option<Protection>,
    pub extra_layers: Option<LayerSpec>,
}

impl Request {
    pub fn pages_to_arrange(&self) -> Vec<(usize, u32)> {
        if let Some(a) = &self.arranged {
            return a.clone();
        }
        let mut v = Vec::new();
        for (i, it) in self.items.iter().enumerate() {
            for p in 1..=it.pages.unwrap_or(0) {
                v.push((i, p));
            }
        }
        v
    }

    fn uses_extra_protection(&self) -> bool {
        self.extra_protection.is_some() && self.op != Op::Encrypt
    }

    fn uses_extra_layers(&self) -> bool {
        self.extra_layers.is_some() && self.op != Op::Stamp
    }
}

/// The part of the window a problem belongs to, so it can be pointed out.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Field {
    FileList,
    OutputFolder,
    OutputName,
    Extract,
    Protection,
    Rotate,
    Stamp,
    Arrange,
    ExtraPassword,
    ExtraStamp,
}

#[derive(Clone, Debug)]
pub struct Issue {
    pub message: String,
    pub field: Field,
}

fn issue(message: impl Into<String>, field: Field) -> Option<Issue> {
    Some(Issue { message: message.into(), field })
}

#[derive(Clone, Debug)]
pub struct Target {
    pub base: String,
    pub split: bool,
}

#[derive(Clone, Debug)]
pub struct Job {
    pub description: String,
    pub target: Target,
    pub args: Vec<String>,
    /// The password that opens this job's result, when it differs from the plan's.
    pub read_password: Option<String>,
}

#[derive(Clone, Debug, Default)]
pub struct Plan {
    pub output_folder: PathBuf,
    pub jobs: Vec<Job>,
    /// The password that opens the results, used to confirm that they read back correctly.
    pub result_password: Option<String>,
    /// Reduce Size: the total size of the originals, to report how much was saved.
    pub input_bytes: Option<u64>,
}

const RESERVED: [&str; 22] = [
    "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8", "COM9", "LPT1", "LPT2",
    "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
];

/// The name typed, without any .pdf on the end.
pub fn clean_name(name: &str) -> String {
    let mut n = name.trim().to_string();
    if n.to_ascii_lowercase().ends_with(".pdf") {
        n.truncate(n.len() - 4);
        n = n.trim_end().to_string();
    }
    n
}

// ---------------------------------------------------------------------------
// Checking
// ---------------------------------------------------------------------------

/// The first problem with the request, or None when it can run.
pub fn validate(r: &Request) -> Option<Issue> {
    validate_files(r)
        .or_else(|| validate_options(r))
        .or_else(|| validate_extras(r))
        .or_else(|| validate_output(r))
}

fn validate_files(r: &Request) -> Option<Issue> {
    if r.items.is_empty() {
        return match r.op {
            Op::Extract => issue("Select the file to take pages from, or choose \"Every PDF in the list\".", Field::FileList),
            Op::Merge => issue("Tick at least one PDF in the Use column.", Field::FileList),
            _ => issue("Add at least one PDF first.", Field::FileList),
        };
    }
    if r.op == Op::Combine && r.items.len() < 2 {
        return issue("Combining needs at least two PDFs in the list.", Field::FileList);
    }
    for it in &r.items {
        match it.state {
            FileState::Checking => return issue(format!("Still reading {}. Try again in a moment.", it.name), Field::FileList),
            FileState::NeedsPassword => {
                return issue(format!("{} needs its password. Run again to type it.", it.name), Field::FileList)
            }
            FileState::Unreadable => {
                return issue(format!("{} can't be read. Remove it from the list to continue.", it.name), Field::FileList)
            }
            FileState::Ready => {}
        }
    }
    None
}

fn validate_options(r: &Request) -> Option<Issue> {
    match r.op {
        Op::Merge => {
            for it in &r.items {
                if let Err(e) = pagerange::parse(&it.pages_text, it.pages) {
                    return issue(format!("{}: {e}", it.name), Field::FileList);
                }
            }
        }
        Op::Extract => {
            if r.extract_pages.trim().is_empty() {
                return issue("Type the pages to extract, for example 1-3, 5, 8-end.", Field::Extract);
            }
            for it in &r.items {
                if let Err(e) = pagerange::parse(&r.extract_pages, it.pages) {
                    return issue(format!("{}: {e}", it.name), Field::Extract);
                }
            }
        }
        Op::Encrypt if !r.decrypt => return validate_protection(&r.protection, false),
        Op::Rotate => {
            for it in &r.items {
                if let Err(e) = pagerange::parse(&r.rotate_pages, it.pages) {
                    return issue(format!("{}: {e}", it.name), Field::Rotate);
                }
            }
        }
        Op::Stamp => {
            if let Some(i) = validate_layers(&r.layers, Field::Stamp) {
                return Some(i);
            }
            for it in &r.items {
                if let Err(e) = pagerange::parse(&r.layers.pages, it.pages) {
                    return issue(format!("{}: {e}", it.name), Field::Stamp);
                }
            }
        }
        Op::Arrange => {
            let pages = r.pages_to_arrange();
            if pages.is_empty() {
                return issue("Every page was removed. Open the page view and use Start Over to bring them back.", Field::Arrange);
            }
            for (i, p) in pages {
                match r.items.get(i) {
                    None => return issue("A PDF is no longer in the list. Open the page view to check the pages.", Field::Arrange),
                    Some(it) if p < 1 || p > it.pages.unwrap_or(0) => {
                        return issue(format!("{} has no page {p}. Open the page view to check the pages.", it.name), Field::Arrange)
                    }
                    _ => {}
                }
            }
        }
        _ => {}
    }
    None
}

fn validate_extras(r: &Request) -> Option<Issue> {
    if r.uses_extra_protection() {
        if let Some(i) = validate_protection(r.extra_protection.as_ref().unwrap(), true) {
            return Some(Issue { message: format!("Protect with a password: {}", i.message), field: i.field });
        }
    }
    if r.uses_extra_layers() {
        if let Some(i) = validate_layers(r.extra_layers.as_ref().unwrap(), Field::ExtraStamp) {
            return Some(Issue { message: format!("Add a stamp / background: {}", i.message), field: i.field });
        }
    }
    None
}

pub fn validate_layers(l: &LayerSpec, field: Field) -> Option<Issue> {
    let check = |file: &Option<LayerFile>, page: u32, what: &str| -> Option<Issue> {
        match file {
            None => issue(format!("Choose the PDF to use as the {what}."), field),
            Some(f) if page > f.pages => {
                let pages = if f.pages == 1 { "1 page".to_string() } else { format!("{} pages", f.pages) };
                issue(format!("The {what} PDF has only {pages}, so it has no page {page}."), field)
            }
            _ => None,
        }
    };
    if l.uses_stamp() {
        if let Some(i) = check(&l.stamp, l.stamp_page, "stamp") {
            return Some(i);
        }
    }
    if l.uses_background() {
        if let Some(i) = check(&l.background, l.background_page, "background") {
            return Some(i);
        }
    }
    if let Err(e) = pagerange::parse(&l.pages, None) {
        return issue(e, field);
    }
    None
}

/// Checks a password and its limits, for the Encrypt page or for step 3's extra password.
pub fn validate_protection(p: &Protection, for_extras: bool) -> Option<Issue> {
    let at = |f: Field| if for_extras { Field::ExtraPassword } else { f };
    if p.open_password != p.confirm_password {
        return issue("The two passwords don't match.", at(Field::Protection));
    }
    if p.open_password.is_empty() && p.permissions_password.is_empty() {
        return issue("Type a password.", at(Field::Protection));
    }
    if p.open_password.chars().any(char::is_control) || p.permissions_password.chars().any(char::is_control) {
        return issue("That password contains a character that can't be used.", at(Field::Protection));
    }
    let restricted = !(p.allow_print && p.allow_copy && p.allow_edit);
    if restricted && p.permissions_password.is_empty() {
        return issue("Limits on printing, copying or editing need a permissions password.", at(Field::Protection));
    }
    if restricted && p.permissions_password == p.open_password {
        return issue(
            "The permissions password must differ from the password to open, or the limits won't apply.",
            at(Field::Protection),
        );
    }
    None
}

fn full_folder(folder: &str) -> PathBuf {
    let p = PathBuf::from(folder.trim());
    let s = p.to_string_lossy().into_owned();
    let trimmed = s.trim_end_matches(['/', '\\']);
    if trimmed.is_empty() { p } else { PathBuf::from(trimmed) }
}

fn validate_output(r: &Request) -> Option<Issue> {
    let folder = r.output_folder.trim();
    if folder.is_empty() {
        return issue("Choose the folder to save in.", Field::OutputFolder);
    }
    if folder.contains('\0') || !Path::new(folder).is_absolute() {
        return issue("That folder isn't valid. Use Browse to choose one.", Field::OutputFolder);
    }
    let name = clean_name(&r.output_name);
    if name.is_empty() {
        return issue("Type a name for the new PDF.", Field::OutputName);
    }
    if name.chars().any(|c| "\\/:*?\"<>|".contains(c) || c.is_control()) || name.ends_with('.') {
        return issue("A file name can't contain any of these: \\ / : * ? \" < > | and can't end with a dot.", Field::OutputName);
    }
    if RESERVED.contains(&name.to_ascii_uppercase().as_str()) {
        return issue(format!("Windows doesn't allow a file named {name}."), Field::OutputName);
    }
    // Never let a result replace one of the files it was made from.
    let folder_path = full_folder(folder);
    for t in output_targets(r) {
        for it in &r.items {
            let same_folder = it.path.parent().is_some_and(|d| same_path(d, &folder_path));
            let fname = it.path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            if t.split {
                if same_folder && fname.to_lowercase().starts_with(&format!("{}-", t.base.to_lowercase())) {
                    return issue(
                        format!("The new files could replace {fname}. Choose another name or folder."),
                        Field::OutputName,
                    );
                }
            } else if same_folder && fname.eq_ignore_ascii_case(&format!("{}.pdf", t.base)) {
                return issue(
                    format!("That would replace {}.pdf, which is one of the files you added. Choose another name or folder.", t.base),
                    Field::OutputName,
                );
            }
        }
    }
    None
}

fn same_path(a: &Path, b: &Path) -> bool {
    let norm = |p: &Path| p.to_string_lossy().trim_end_matches(['/', '\\']).to_lowercase();
    norm(a) == norm(b)
}

// ---------------------------------------------------------------------------
// Names
// ---------------------------------------------------------------------------

/// The results the request will produce, named as they will appear in the output folder.
pub fn output_targets(r: &Request) -> Vec<Target> {
    let name = clean_name(&r.output_name);
    let mut results: Vec<Target> = Vec::new();
    let mut add = |base: String, split: bool| {
        let mut candidate = base.clone();
        let mut counter = 2;
        while results.iter().any(|t| t.base.eq_ignore_ascii_case(&candidate)) {
            candidate = format!("{base} ({counter})");
            counter += 1;
        }
        results.push(Target { base: candidate, split });
    };
    match r.op {
        Op::Extract => {
            if r.extract_output == ExtractOutput::OnePdf {
                add(name, false);
            } else if r.items.len() <= 1 {
                add(name, true);
            } else {
                for it in &r.items {
                    add(format!("{name}-{}", it.base), true);
                }
            }
        }
        Op::Encrypt | Op::Rotate | Op::Stamp | Op::Reduce => {
            if r.items.len() <= 1 {
                add(name, false);
            } else {
                for it in &r.items {
                    add(format!("{}-{name}", it.base), false);
                }
            }
        }
        _ => add(name, false),
    }
    results
}

/// Existing files the results would replace.
pub fn find_conflicts(r: &Request) -> Vec<String> {
    let folder = full_folder(&r.output_folder);
    let mut conflicts = Vec::new();
    if !folder.is_dir() {
        return conflicts;
    }
    for t in output_targets(r) {
        if t.split {
            if let Ok(read) = std::fs::read_dir(&folder) {
                for e in read.flatten() {
                    let n = e.file_name().to_string_lossy().into_owned();
                    if n.starts_with(&format!("{}-", t.base)) && n.to_lowercase().ends_with(".pdf") {
                        conflicts.push(n);
                    }
                }
            }
        } else {
            let n = format!("{}.pdf", t.base);
            if folder.join(&n).exists() {
                conflicts.push(n);
            }
        }
    }
    conflicts
}

// ---------------------------------------------------------------------------
// Planning
// ---------------------------------------------------------------------------

/// Turns a valid request into the QPDF runs that carry it out.
pub fn plan(r: &Request) -> Plan {
    let targets = output_targets(r);
    let mut plan = Plan { output_folder: full_folder(&r.output_folder), ..Default::default() };
    match r.op {
        Op::Combine => plan.jobs.push(plan_combine(r, targets[0].clone())),
        Op::Merge => plan.jobs.push(plan_merge(r, targets[0].clone())),
        Op::Arrange => plan.jobs.push(plan_arrange(r, targets[0].clone())),
        Op::Extract => plan_extract(r, &targets, &mut plan),
        Op::Encrypt if r.decrypt => plan_decrypt(r, &targets, &mut plan),
        Op::Encrypt => plan_encrypt(r, &targets, &mut plan),
        Op::Rotate | Op::Stamp | Op::Reduce => plan_each_file(r, &targets, &mut plan),
    }
    add_extras(r, &mut plan);
    plan
}

fn range_of(text: &str, it: &Item) -> String {
    pagerange::parse(text, it.pages).unwrap_or_else(|_| "1-z".into())
}

fn password_arg(password: &Option<String>) -> Option<String> {
    password.as_ref().filter(|p| !p.is_empty()).map(|p| format!("--password={p}"))
}

fn add_page_source(args: &mut Vec<String>, it: &Item, range: &str) {
    args.push(it.path.to_string_lossy().into_owned());
    args.extend(password_arg(&it.password));
    args.push(range.to_string());
}

fn job(description: impl Into<String>, target: Target) -> Job {
    Job { description: description.into(), target, args: Vec::new(), read_password: None }
}

fn plan_combine(r: &Request, target: Target) -> Job {
    let mut j = job("Combining PDFs", target);
    if r.keep_details {
        // The first file stays the base document, so its bookmarks and details survive.
        let first = &r.items[0];
        j.args.extend(password_arg(&first.password));
        j.args.push("--decrypt".into());
        j.args.push(first.path.to_string_lossy().into_owned());
        j.args.extend(["--pages".into(), ".".into(), "1-z".into()]);
        for it in r.items.iter().skip(1) {
            add_page_source(&mut j.args, it, "1-z");
        }
    } else {
        j.args.extend(["--empty".into(), "--pages".into()]);
        for it in &r.items {
            add_page_source(&mut j.args, it, "1-z");
        }
    }
    j.args.push("--".into());
    j.args.push(OUTPUT_TOKEN.into());
    j
}

fn plan_merge(r: &Request, target: Target) -> Job {
    let mut j = job("Merging pages", target);
    j.args.extend(["--empty".into(), "--pages".into()]);
    for it in &r.items {
        add_page_source(&mut j.args, it, &range_of(&it.pages_text, it));
    }
    j.args.push("--".into());
    j.args.push(OUTPUT_TOKEN.into());
    j
}

/// The kept pages in their new order, in one QPDF run. Neighbouring pages from the same PDF
/// share one entry ("a.pdf 1-3,7 b.pdf 2 a.pdf 9").
fn plan_arrange(r: &Request, target: Target) -> Job {
    let mut j = job("Saving the arranged pages", target);
    j.args.extend(["--empty".into(), "--pages".into()]);
    for (file, pages) in group_runs(&r.pages_to_arrange()) {
        add_page_source(&mut j.args, &r.items[file], &page_list(&pages));
    }
    j.args.push("--".into());
    j.args.push(OUTPUT_TOKEN.into());
    j
}

/// Splits the pages into runs of neighbours that come from the same PDF.
pub fn group_runs(pages: &[(usize, u32)]) -> Vec<(usize, Vec<u32>)> {
    let mut runs: Vec<(usize, Vec<u32>)> = Vec::new();
    for &(f, p) in pages {
        match runs.last_mut() {
            Some((lf, v)) if *lf == f => v.push(p),
            _ => runs.push((f, vec![p])),
        }
    }
    runs
}

/// Page numbers as QPDF reads them, with steps of one joined: [1,2,3,7,6] becomes "1-3,7,6".
pub fn page_list(pages: &[u32]) -> String {
    let mut parts: Vec<String> = Vec::new();
    let mut i = 0;
    while i < pages.len() {
        let mut j = i;
        while j + 1 < pages.len() && pages[j + 1] == pages[j] + 1 {
            j += 1;
        }
        parts.push(if j > i { format!("{}-{}", pages[i], pages[j]) } else { pages[i].to_string() });
        i = j + 1;
    }
    parts.join(",")
}

fn plan_extract(r: &Request, targets: &[Target], plan: &mut Plan) {
    if r.extract_output == ExtractOutput::OnePdf {
        let mut j = job("Extracting pages", targets[0].clone());
        j.args.extend(["--empty".into(), "--pages".into()]);
        for it in &r.items {
            add_page_source(&mut j.args, it, &range_of(&r.extract_pages, it));
        }
        j.args.push("--".into());
        j.args.push(OUTPUT_TOKEN.into());
        plan.jobs.push(j);
        return;
    }
    let split = if r.extract_output == ExtractOutput::EveryN {
        format!("--split-pages={}", r.split_every.max(1))
    } else {
        "--split-pages".to_string()
    };
    for (i, it) in r.items.iter().enumerate() {
        let mut j = job(format!("Extracting pages from {}", it.name), targets[i].clone());
        j.args.extend(["--empty".into(), "--pages".into()]);
        add_page_source(&mut j.args, it, &range_of(&r.extract_pages, it));
        j.args.push("--".into());
        j.args.push(split.clone());
        j.args.push(OUTPUT_TOKEN.into());
        plan.jobs.push(j);
    }
}

/// QPDF's encryption options: AES 256-bit with the given password and limits.
fn encrypt_options(p: &Protection) -> Vec<String> {
    // A file with only a permissions password opens without one, but QPDF needs both set.
    // With only a password to open, that password also grants all rights.
    let owner = if p.permissions_password.is_empty() { &p.open_password } else { &p.permissions_password };
    vec![
        "--encrypt".into(),
        format!("--user-password={}", p.open_password),
        format!("--owner-password={owner}"),
        "--bits=256".into(),
        format!("--print={}", if p.allow_print { "full" } else { "none" }),
        format!("--modify={}", if p.allow_edit { "all" } else { "none" }),
        format!("--extract={}", if p.allow_copy { "y" } else { "n" }),
        "--".into(),
    ]
}

fn read_password_of(p: &Protection) -> String {
    if p.open_password.is_empty() { p.permissions_password.clone() } else { p.open_password.clone() }
}

fn plan_encrypt(r: &Request, targets: &[Target], plan: &mut Plan) {
    plan.result_password = Some(read_password_of(&r.protection));
    for (i, it) in r.items.iter().enumerate() {
        let mut j = job(format!("Encrypting {}", it.name), targets[i].clone());
        j.args.extend(password_arg(&it.password));
        j.args.extend(encrypt_options(&r.protection));
        j.args.push(it.path.to_string_lossy().into_owned());
        j.args.push(OUTPUT_TOKEN.into());
        plan.jobs.push(j);
    }
}

/// An unlocked copy of each PDF: no password to open it and no limits on printing, copying or editing.
fn plan_decrypt(r: &Request, targets: &[Target], plan: &mut Plan) {
    for (i, it) in r.items.iter().enumerate() {
        let mut j = job(format!("Removing the password from {}", it.name), targets[i].clone());
        j.args.extend(password_arg(&it.password));
        j.args.push("--decrypt".into());
        j.args.push(it.path.to_string_lossy().into_owned());
        j.args.push(OUTPUT_TOKEN.into());
        plan.jobs.push(j);
    }
}

/// The options Reduce Size gives QPDF. Every level repacks the file losslessly; Medium and above
/// also re-save photos as JPEG at lower quality, which QPDF only keeps where it is smaller.
pub fn compress_options(level: CompressLevel) -> Vec<String> {
    let mut o: Vec<String> = ["--object-streams=generate", "--compress-streams=y", "--recompress-flate", "--compression-level=9", "--remove-unreferenced-resources=yes"]
        .iter()
        .map(|s| s.to_string())
        .collect();
    let more: &[&str] = match level {
        CompressLevel::Normal => &[],
        CompressLevel::Medium => &["--optimize-images", "--jpeg-quality=75"],
        CompressLevel::High => &["--optimize-images", "--jpeg-quality=50"],
        CompressLevel::Extreme => &[
            "--optimize-images", "--jpeg-quality=30", "--oi-min-width=32", "--oi-min-height=32", "--oi-min-area=4096",
            "--remove-metadata", "--remove-info", "--remove-structure", "--remove-page-labels",
        ],
    };
    o.extend(more.iter().map(|s| s.to_string()));
    o
}

/// One page of another PDF laid over or under the chosen pages, the same page every time.
fn add_layer(args: &mut Vec<String>, kind: &str, file: &LayerFile, page: u32, pages: &str) {
    args.push(kind.into());
    args.push(file.path.to_string_lossy().into_owned());
    args.extend(password_arg(&file.password));
    args.push(format!("--to={pages}"));
    args.push("--from=".into());
    args.push(format!("--repeat={}", page.max(1)));
    args.push("--".into());
}

/// Rotate, Stamp and Reduce Size: one QPDF run per PDF, each keeping any password it had.
fn plan_each_file(r: &Request, targets: &[Target], plan: &mut Plan) {
    if r.op == Op::Reduce {
        plan.input_bytes = Some(r.items.iter().map(|i| i.size).sum());
    }
    for (i, it) in r.items.iter().enumerate() {
        let mut j = job("", targets[i].clone());
        j.read_password = it.password.clone();
        j.args.extend(password_arg(&it.password));
        j.args.push(it.path.to_string_lossy().into_owned());
        match r.op {
            Op::Rotate => {
                j.description = format!("Rotating {}", it.name);
                let angle = match r.rotate {
                    RotateAngle::Left => "-90",
                    RotateAngle::Half => "+180",
                    RotateAngle::Right => "+90",
                };
                j.args.push(format!("--rotate={angle}:{}", range_of(&r.rotate_pages, it)));
            }
            Op::Stamp => {
                j.description = match r.layers.mode {
                    StampMode::BackgroundOnly => format!("Adding a background to {}", it.name),
                    StampMode::Both => format!("Adding a stamp and a background to {}", it.name),
                    StampMode::StampOnly => format!("Stamping {}", it.name),
                };
                let pages = range_of(&r.layers.pages, it);
                // QPDF can lay pages under and over in the same run.
                if r.layers.uses_background() {
                    add_layer(&mut j.args, "--underlay", r.layers.background.as_ref().unwrap(), r.layers.background_page, &pages);
                }
                if r.layers.uses_stamp() {
                    add_layer(&mut j.args, "--overlay", r.layers.stamp.as_ref().unwrap(), r.layers.stamp_page, &pages);
                }
            }
            _ => {
                j.description = format!("Reducing the size of {}", it.name);
                j.args.extend(compress_options(r.compress));
            }
        }
        j.args.push(OUTPUT_TOKEN.into());
        plan.jobs.push(j);
    }
}

/// Step 3's extras go into the same QPDF run as the operation itself, just before the output.
fn add_extras(r: &Request, plan: &mut Plan) {
    let protect = r.uses_extra_protection();
    let layers = r.uses_extra_layers();
    if !protect && !layers {
        return;
    }
    for j in &mut plan.jobs {
        let mut extra: Vec<String> = Vec::new();
        if layers {
            let l = r.extra_layers.as_ref().unwrap();
            let pages = pagerange::parse(&l.pages, None).unwrap_or_else(|_| "1-z".into());
            if l.uses_background() {
                add_layer(&mut extra, "--underlay", l.background.as_ref().unwrap(), l.background_page, &pages);
            }
            if l.uses_stamp() {
                add_layer(&mut extra, "--overlay", l.stamp.as_ref().unwrap(), l.stamp_page, &pages);
            }
        }
        if protect {
            // The new password replaces any the originals had (and Combine's "keep details" unlocking).
            j.args.retain(|a| a != "--decrypt");
            extra.extend(encrypt_options(r.extra_protection.as_ref().unwrap()));
            j.read_password = None;
        }
        let at = j.args.iter().rposition(|a| a == OUTPUT_TOKEN).unwrap_or(j.args.len());
        for (k, a) in extra.into_iter().enumerate() {
            j.args.insert(at + k, a);
        }
    }
    if protect {
        plan.result_password = Some(read_password_of(r.extra_protection.as_ref().unwrap()));
    }
}

/// A readable form of the command for the details panel, with passwords hidden.
pub fn describe_command(args: &[String]) -> String {
    let shown: Vec<String> = args
        .iter()
        .map(|a| {
            let masked = ["--password=", "--user-password=", "--owner-password="]
                .iter()
                .find(|p| a.starts_with(*p))
                .map(|p| format!("{p}••••"))
                .unwrap_or_else(|| a.clone());
            if masked.contains(' ') { format!("\"{masked}\"") } else { masked }
        })
        .collect();
    format!("qpdf {}", shown.join(" "))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(name: &str, pages: u32) -> Item {
        Item {
            path: PathBuf::from(format!("/in/{name}.pdf")),
            name: format!("{name}.pdf"),
            base: name.into(),
            pages: Some(pages),
            password: None,
            size: 100,
            pages_text: "All".into(),
            state: FileState::Ready,
        }
    }

    fn request(op: Op, items: Vec<Item>) -> Request {
        Request {
            op,
            decrypt: false,
            items,
            output_folder: if cfg!(windows) { "C:\\out".into() } else { "/out".into() },
            output_name: "result".into(),
            keep_details: false,
            extract_pages: "1-2".into(),
            extract_output: ExtractOutput::OnePdf,
            split_every: 2,
            protection: Protection::default(),
            rotate: RotateAngle::Right,
            rotate_pages: String::new(),
            layers: LayerSpec { mode: StampMode::StampOnly, stamp: None, stamp_page: 1, background: None, background_page: 1, pages: String::new() },
            compress: CompressLevel::Medium,
            arranged: None,
            extra_protection: None,
            extra_layers: None,
        }
    }

    #[test]
    fn neighbouring_pages_are_joined_into_short_ranges() {
        assert_eq!(page_list(&[1, 2, 3, 7, 6]), "1-3,7,6");
        assert_eq!(page_list(&[5]), "5");
        assert_eq!(page_list(&[2, 1]), "2,1");
        assert_eq!(page_list(&[1, 2, 4, 5]), "1-2,4-5");
    }

    #[test]
    fn arranged_pages_become_one_run_per_neighbour_group() {
        let mut r = request(Op::Arrange, vec![item("a", 4), item("b", 3)]);
        r.arranged = Some(vec![(1, 2), (0, 1), (0, 2), (1, 3), (0, 4)]);
        let plan = plan(&r);
        assert_eq!(
            plan.jobs[0].args,
            ["--empty", "--pages", "/in/b.pdf", "2", "/in/a.pdf", "1-2", "/in/b.pdf", "3", "/in/a.pdf", "4", "--", OUTPUT_TOKEN]
        );
    }

    #[test]
    fn combine_and_merge_build_the_pages_lists() {
        let mut b = item("b", 5);
        b.pages_text = "5".into();
        let mut a = item("a", 12);
        a.pages_text = "1-10".into();
        let r = request(Op::Merge, vec![a.clone(), b.clone()]);
        assert_eq!(plan(&r).jobs[0].args, ["--empty", "--pages", "/in/a.pdf", "1-10", "/in/b.pdf", "5", "--", OUTPUT_TOKEN]);
        let r = request(Op::Combine, vec![a, b]);
        assert_eq!(plan(&r).jobs[0].args, ["--empty", "--pages", "/in/a.pdf", "1-z", "/in/b.pdf", "1-z", "--", OUTPUT_TOKEN]);
    }

    #[test]
    fn each_file_gets_its_own_result_and_extras_go_before_the_output() {
        let mut r = request(Op::Rotate, vec![item("a", 2), item("b", 2)]);
        r.extra_protection = Some(Protection { open_password: "pw".into(), confirm_password: "pw".into(), ..Default::default() });
        assert!(validate_extras(&r).is_none());
        let p = plan(&r);
        assert_eq!(p.jobs.len(), 2);
        assert_eq!(p.jobs[0].target.base, "a-result");
        let args = &p.jobs[0].args;
        assert_eq!(args.last().unwrap(), OUTPUT_TOKEN);
        assert!(args.contains(&"--encrypt".to_string()));
        assert_eq!(p.result_password.as_deref(), Some("pw"));
    }

    #[test]
    fn mistakes_are_caught_before_anything_runs() {
        let a = item("a", 1);
        let mut r = request(Op::Combine, vec![a.clone()]);
        assert!(validate(&r).unwrap().message.contains("at least two"));
        r.items.push(a);
        r.output_folder = if cfg!(windows) { "C:\\elsewhere".into() } else { "/elsewhere".into() };
        assert!(validate(&r).is_none());
        let bad = Protection { open_password: "a".into(), confirm_password: "b".into(), ..Default::default() };
        assert_eq!(validate_protection(&bad, true).unwrap().field, Field::ExtraPassword);
    }

    #[test]
    fn commands_are_shown_without_passwords() {
        let shown = describe_command(&["--password=secret".into(), "a b.pdf".into()]);
        assert!(!shown.contains("secret"));
        assert!(shown.contains("\"a b.pdf\""));
    }
}


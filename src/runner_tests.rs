//! Runs each operation through the real QPDF and checks which pages come out.

use crate::model::*;
use crate::planner::{self, Item, LayerFile, LayerSpec, Request};
use crate::qpdf;
use crate::runner::{run, Event, OperationResult, Outcome};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;

struct Env {
    dir: PathBuf,
    exe: PathBuf,
}

impl Drop for Env {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn env() -> Env {
    let exe = qpdf::locate(None).expect("QPDF wasn't found for the tests");
    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
    // macOS clocks only tick in microseconds, so tests starting together could share a folder (and
    // one test's cleanup would delete another's files). A counter makes every folder unique.
    static COUNTER: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let n = COUNTER.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    let dir = std::env::temp_dir().join(format!("PdfManagerRustTests-{}-{nanos}-{n}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    Env { dir, exe }
}

/// A PDF whose pages say who they are ("A1", "A2"…).
fn make_pdf(env: &Env, file: &str, label: &str, pages: usize) -> PathBuf {
    let mut objects: Vec<String> = vec![
        "<< /Type /Catalog /Pages 2 0 R >>".into(),
        format!(
            "<< /Type /Pages /Kids [{}] /Count {pages} >>",
            (1..=pages).map(|p| format!("{} 0 R", 2 + p * 2)).collect::<Vec<_>>().join(" ")
        ),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".into(),
    ];
    for p in 1..=pages {
        let text = format!("BT /F1 48 Tf 72 700 Td ({label}{p}) Tj ET");
        objects.push(format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources << /Font << /F1 3 0 R >> >> /Contents {} 0 R >>",
            3 + p * 2
        ));
        objects.push(format!("<< /Length {} >>\nstream\n{text}\nendstream", text.len()));
    }
    let mut s = String::from("%PDF-1.4\n");
    let mut offsets = Vec::new();
    for (i, o) in objects.iter().enumerate() {
        offsets.push(s.len());
        s.push_str(&format!("{} 0 obj\n{o}\nendobj\n", i + 1));
    }
    let xref = s.len();
    s.push_str(&format!("xref\n0 {}\r\n0000000000 65535 f\r\n", objects.len() + 1));
    for o in offsets {
        s.push_str(&format!("{o:010} 00000 n\r\n"));
    }
    s.push_str(&format!("trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n", objects.len() + 1));
    let path = env.dir.join(file);
    std::fs::write(&path, s).unwrap();
    path
}

fn lock(env: &Env, from: &Path, to: &str, password: &str) -> PathBuf {
    let target = env.dir.join(to);
    let out = Command::new(&env.exe)
        .args(["--encrypt", &format!("--user-password={password}"), &format!("--owner-password={password}-owner"), "--bits=256", "--"])
        .arg(from)
        .arg(&target)
        .output()
        .unwrap();
    assert!(out.status.success());
    target
}

fn item(env: &Env, path: PathBuf, password: Option<&str>) -> Item {
    let pw = password.map(String::from);
    let pages = match qpdf::inspect(&env.exe, &path, pw.as_deref()) {
        qpdf::Inspection::Pages(n) => n,
        _ => panic!("can't read {path:?}"),
    };
    Item {
        name: path.file_name().unwrap().to_string_lossy().into_owned(),
        base: path.file_stem().unwrap().to_string_lossy().into_owned(),
        path,
        pages: Some(pages),
        password: pw,
        size: 1000,
        pages_text: "All".into(),
        state: FileState::Ready,
    }
}

fn request(env: &Env, op: Op, items: Vec<Item>, name: &str) -> Request {
    Request {
        op,
        decrypt: false,
        items,
        output_folder: env.dir.join("out").to_string_lossy().into_owned(),
        output_name: name.into(),
        keep_details: false,
        extract_pages: "all".into(),
        extract_output: ExtractOutput::OnePdf,
        split_every: 2,
        protection: Protection::default(),
        rotate: RotateAngle::Right,
        rotate_pages: String::new(),
        layers: LayerSpec { mode: StampMode::StampOnly, stamp: None, stamp_page: 1, background: None, background_page: 1, pages: String::new() },
        compress: CompressLevel::Normal,
        arranged: None,
        extra_protection: None,
        extra_layers: None,
    }
}

fn run_request(env: &Env, r: &Request) -> OperationResult {
    assert!(planner::validate(r).is_none(), "{:?}", planner::validate(r));
    let (tx, rx) = std::sync::mpsc::channel();
    run(planner::plan(r), env.exe.clone(), Arc::new(AtomicBool::new(false)), tx, 4);
    let mut result = None;
    while let Ok(e) = rx.try_recv() {
        if let Event::Done(r) = e {
            result = Some(r);
        }
    }
    result.expect("the run reported no result")
}

/// Every "(X) Tj" in a PDF's pages, in page order (QPDF's readable form lists pages in order).
fn labels(env: &Env, pdf: &Path, password: Option<&str>) -> Vec<String> {
    let mut cmd = Command::new(&env.exe);
    if let Some(p) = password {
        cmd.arg(format!("--password={p}"));
    }
    let out = cmd.args(["--decrypt", "--qdf", "--object-streams=disable"]).arg(pdf).arg("-").output().unwrap();
    let text: String = out.stdout.iter().map(|&b| b as char).collect();
    let mut found = Vec::new();
    let mut rest = text.as_str();
    while let Some(end) = rest.find(") Tj") {
        let start = rest[..end].rfind('(').unwrap();
        found.push(rest[start + 1..end].to_string());
        rest = &rest[end + 4..];
    }
    found
}

fn needs_password(env: &Env, pdf: &Path) -> bool {
    Command::new(&env.exe).arg("--requires-password").arg(pdf).status().unwrap().code() == Some(0)
}

fn file_names(r: &OperationResult) -> Vec<String> {
    r.output_files.iter().map(|p| p.file_name().unwrap().to_string_lossy().into_owned()).collect()
}

#[test]
fn combine_joins_every_page_in_list_order() {
    let e = env();
    let a = item(&e, make_pdf(&e, "a.pdf", "A", 3), None);
    let b = item(&e, make_pdf(&e, "b.pdf", "B", 2), None);
    let r = run_request(&e, &request(&e, Op::Combine, vec![b, a], "combined"));
    assert_eq!(r.outcome, Outcome::Succeeded, "{}", r.message);
    assert_eq!(r.message, "Created combined.pdf (5 pages).");
    assert_eq!(labels(&e, &r.output_files[0], None), ["B1", "B2", "A1", "A2", "A3"]);
}

#[test]
fn merge_takes_the_chosen_pages_from_each_file() {
    let e = env();
    let mut a = item(&e, make_pdf(&e, "a.pdf", "A", 12), None);
    a.pages_text = "1-10".into();
    let mut b = item(&e, make_pdf(&e, "b.pdf", "B", 6), None);
    b.pages_text = "5".into();
    let r = run_request(&e, &request(&e, Op::Merge, vec![a, b], "merged"));
    let mut expected: Vec<String> = (1..=10).map(|p| format!("A{p}")).collect();
    expected.push("B5".into());
    assert_eq!(labels(&e, &r.output_files[0], None), expected);
}

#[test]
fn extract_one_pdf_per_page_names_files_after_the_output_name() {
    let e = env();
    let a = item(&e, make_pdf(&e, "a.pdf", "A", 8), None);
    let mut req = request(&e, Op::Extract, vec![a], "page");
    req.extract_pages = "3-5".into();
    req.extract_output = ExtractOutput::EachPage;
    let r = run_request(&e, &req);
    assert_eq!(file_names(&r), ["page-1.pdf", "page-2.pdf", "page-3.pdf"]);
    assert_eq!(labels(&e, &r.output_files[2], None), ["A5"]);
}

#[test]
fn encrypt_then_decrypt_round_trip() {
    let e = env();
    let a = item(&e, make_pdf(&e, "a.pdf", "A", 2), None);
    let mut req = request(&e, Op::Encrypt, vec![a], "locked");
    req.protection = Protection { open_password: "pässwörd 1".into(), confirm_password: "pässwörd 1".into(), ..Default::default() };
    let r = run_request(&e, &req);
    assert_eq!(r.outcome, Outcome::Succeeded, "{}", r.message);
    let locked = r.output_files[0].clone();
    assert!(needs_password(&e, &locked));
    assert_eq!(labels(&e, &locked, Some("pässwörd 1")), ["A1", "A2"]);

    let unlock_in = item(&e, locked, Some("pässwörd 1"));
    let mut req = request(&e, Op::Encrypt, vec![unlock_in], "open");
    req.decrypt = true;
    let r = run_request(&e, &req);
    assert_eq!(r.outcome, Outcome::Succeeded, "{}", r.message);
    assert!(!needs_password(&e, &r.output_files[0]));
    assert_eq!(labels(&e, &r.output_files[0], None), ["A1", "A2"]);
}

#[test]
fn arranged_pages_keep_their_new_order_and_locked_sources_work() {
    let e = env();
    let a = item(&e, make_pdf(&e, "a.pdf", "A", 4), None);
    let plain_b = make_pdf(&e, "b0.pdf", "B", 3);
    let b = item(&e, lock(&e, &plain_b, "b.pdf", "pw"), Some("pw"));
    let mut req = request(&e, Op::Arrange, vec![a, b], "arranged");
    req.arranged = Some(vec![(1, 2), (0, 1), (0, 2), (1, 3), (0, 4)]);
    let r = run_request(&e, &req);
    assert_eq!(r.outcome, Outcome::Succeeded, "{}", r.message);
    assert_eq!(labels(&e, &r.output_files[0], None), ["B2", "A1", "A2", "B3", "A4"]);
}

#[test]
fn stamp_background_and_password_in_one_run_on_each_split_piece() {
    let e = env();
    let doc = item(&e, make_pdf(&e, "doc.pdf", "D", 3), None);
    let stamp_path = make_pdf(&e, "stamp.pdf", "S", 1);
    let paper_path = make_pdf(&e, "paper.pdf", "P", 2);
    let layer = |p: PathBuf, pages| LayerFile { name: p.file_name().unwrap().to_string_lossy().into_owned(), path: p, password: None, pages };
    let mut req = request(&e, Op::Extract, vec![doc], "page");
    req.extract_pages = "1-3".into();
    req.extract_output = ExtractOutput::EachPage;
    req.extra_protection = Some(Protection { open_password: "pw".into(), confirm_password: "pw".into(), ..Default::default() });
    req.extra_layers = Some(LayerSpec {
        mode: StampMode::Both,
        stamp: Some(layer(stamp_path, 1)),
        stamp_page: 1,
        background: Some(layer(paper_path, 2)),
        background_page: 2,
        pages: String::new(),
    });
    let r = run_request(&e, &req);
    assert_eq!(r.outcome, Outcome::Succeeded, "{}", r.message);
    assert_eq!(r.output_files.len(), 3);
    for (i, f) in r.output_files.iter().enumerate() {
        assert!(needs_password(&e, f));
        let l = labels(&e, f, Some("pw"));
        assert!(l.contains(&format!("D{}", i + 1)) && l.contains(&"S1".to_string()) && l.contains(&"P2".to_string()), "{l:?}");
    }
}

#[test]
fn rotate_and_reduce_size_keep_each_files_own_result() {
    let e = env();
    let a = item(&e, make_pdf(&e, "a.pdf", "A", 1), None);
    let b = item(&e, make_pdf(&e, "b.pdf", "B", 1), None);
    let r = run_request(&e, &request(&e, Op::Rotate, vec![a.clone(), b.clone()], "turned"));
    assert_eq!(file_names(&r), ["a-turned.pdf", "b-turned.pdf"]);
    let out = Command::new(&e.exe).args(["--qdf", "--object-streams=disable"]).arg(&r.output_files[0]).arg("-").output().unwrap();
    assert!(String::from_utf8_lossy(&out.stdout).contains("/Rotate 90"));
    let r = run_request(&e, &request(&e, Op::Reduce, vec![a, b], "smaller"));
    assert_eq!(r.outcome, Outcome::Succeeded, "{}", r.message);
}

#[test]
fn many_files_run_at_once_and_stay_in_order() {
    let e = env();
    let items: Vec<Item> = (1..=12).map(|i| item(&e, make_pdf(&e, &format!("f{i:02}.pdf"), "F", 2), None)).collect();
    let mut req = request(&e, Op::Encrypt, items, "locked");
    req.protection = Protection { open_password: "pw".into(), confirm_password: "pw".into(), ..Default::default() };
    let r = run_request(&e, &req);
    assert_eq!(r.message, "Created 12 files (24 pages in total).");
    let expected: Vec<String> = (1..=12).map(|i| format!("f{i:02}-locked.pdf")).collect();
    assert_eq!(file_names(&r), expected);
}

#[test]
fn a_failing_file_stops_the_batch_and_saves_nothing() {
    let e = env();
    let items: Vec<Item> = (1..=5).map(|i| item(&e, make_pdf(&e, &format!("g{i}.pdf"), "G", 2), None)).collect();
    std::fs::write(&items[3].path, "not a pdf").unwrap();
    let mut req = request(&e, Op::Encrypt, items, "x");
    req.protection = Protection { open_password: "pw".into(), confirm_password: "pw".into(), ..Default::default() };
    let r = run_request(&e, &req);
    assert_eq!(r.outcome, Outcome::Failed);
    assert!(r.message.contains("g4.pdf"), "{}", r.message);
    assert!(!e.dir.join("out").exists() || std::fs::read_dir(e.dir.join("out")).unwrap().count() == 0);
}

#[test]
fn page_pictures_are_drawn_for_open_and_locked_pdfs() {
    let e = env();
    let plain = make_pdf(&e, "pic.pdf", "P", 2);
    // Drawing needs a renderer: Windows and macOS have one built in; elsewhere poppler or MuPDF.
    let can_draw = cfg!(any(windows, target_os = "macos")) || crate::render::find_program("pdftoppm").is_some() || crate::render::find_program("mutool").is_some();
    if !can_draw {
        eprintln!("No PDF renderer installed; skipping the picture test.");
        return;
    }
    let png = crate::render::draw(&plain, 2, &e.dir).expect("the page should be drawn");
    let image = crate::render::decode(&png).expect("the picture should decode");
    let size = image.size();
    assert!(size[0] >= 240 && size[1] > size[0], "{size:?}");
    // Not blank: the page's label is black on white.
    let dark = image.pixels().iter().filter(|p| p.r() < 80 && p.g() < 80 && p.b() < 80).count();
    assert!(dark > 50, "expected text pixels, found {dark}");

    // A locked PDF is drawn from an unlocked private copy made by QPDF.
    let locked = lock(&e, &plain, "locked.pdf", "secret");
    let copy = e.dir.join("unlocked.pdf");
    assert!(crate::render::unlock(&e.exe, &locked, "secret", &copy));
    assert!(crate::render::draw(&copy, 1, &e.dir).is_ok());
}



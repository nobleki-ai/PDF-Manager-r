//! Pictures of PDF pages for the Arrange Pages window, drawn by what each system already has
//! for free:
//!
//! - Windows: its built-in PDF renderer (Windows.Data.Pdf).
//! - macOS: PDFKit, through the `osascript` program every Mac has.
//! - Linux: poppler's `pdftoppm` (package `poppler-utils`).
//! - Everywhere, as a fallback: `pdftoppm` or MuPDF's `mutool`, when installed.
//!
//! Locked PDFs are unlocked into a private temporary copy by QPDF first. Drawing happens on a
//! background thread; the window asks for pages as they come into view and shows each picture as
//! soon as it is ready.

use eframe::egui;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Condvar, Mutex};

/// How wide pictures are drawn, in pixels; the window shrinks them to fit.
pub const PICTURE_WIDTH: u32 = 240;

pub type Key = (PathBuf, u32);

#[derive(Clone)]
struct Job {
    path: PathBuf,
    password: Option<String>,
    page: u32,
}

#[derive(Default)]
struct Shared {
    queue: Mutex<Vec<Job>>,
    wake: Condvar,
    /// Finished pictures (None when the page couldn't be drawn), waiting to become textures.
    done: Mutex<HashMap<Key, Option<egui::ColorImage>>>,
    quit: Mutex<bool>,
}

/// What the window sees of one page.
pub enum Picture<'a> {
    Ready(&'a egui::TextureHandle),
    Loading,
    /// No renderer could draw it (QPDF can still save the page).
    Unavailable,
}

pub struct PageRenderer {
    ctx: egui::Context,
    shared: Arc<Shared>,
    requested: HashSet<Key>,
    textures: HashMap<Key, Option<egui::TextureHandle>>,
    /// Why the last page couldn't be drawn, for the window to show.
    pub last_problem: Arc<Mutex<String>>,
}

impl PageRenderer {
    pub fn new(ctx: &egui::Context, qpdf: Option<PathBuf>) -> PageRenderer {
        let shared = Arc::new(Shared::default());
        let problem = Arc::new(Mutex::new(String::new()));
        let (s, c, p) = (shared.clone(), ctx.clone(), problem.clone());
        std::thread::Builder::new()
            .name("page-pictures".into())
            .spawn(move || worker(s, c, qpdf, p))
            .ok();
        PageRenderer { ctx: ctx.clone(), shared, requested: HashSet::new(), textures: HashMap::new(), last_problem: problem }
    }

    /// The picture of a page, asking for it to be drawn the first time it's wanted.
    pub fn get(&mut self, path: &Path, password: Option<&str>, page: u32) -> Picture<'_> {
        let key: Key = (path.to_path_buf(), page);
        if !self.textures.contains_key(&key) {
            let finished = self.shared.done.lock().unwrap().remove(&key);
            match finished {
                Some(Some(image)) => {
                    let t = self.ctx.load_texture(format!("page-{}-{page}", path.display()), image, egui::TextureOptions::LINEAR);
                    self.textures.insert(key.clone(), Some(t));
                }
                Some(None) => {
                    self.textures.insert(key.clone(), None);
                }
                None => {
                    if self.requested.insert(key.clone()) {
                        self.shared.queue.lock().unwrap().push(Job { path: path.to_path_buf(), password: password.map(String::from), page });
                        self.shared.wake.notify_one();
                    }
                    return Picture::Loading;
                }
            }
        }
        match self.textures.get(&key) {
            Some(Some(t)) => Picture::Ready(t),
            _ => Picture::Unavailable,
        }
    }

    /// True once every page asked for so far has its picture (or is known to have none).
    pub fn idle(&self) -> bool {
        self.shared.queue.lock().unwrap().is_empty() && self.requested.iter().all(|k| self.textures.contains_key(k) || self.shared.done.lock().unwrap().contains_key(k))
    }
}

impl Drop for PageRenderer {
    fn drop(&mut self) {
        *self.shared.quit.lock().unwrap() = true;
        self.shared.wake.notify_all();
    }
}

fn worker(shared: Arc<Shared>, ctx: egui::Context, qpdf: Option<PathBuf>, problem: Arc<Mutex<String>>) {
    let temp = std::env::temp_dir().join("PdfManager").join(format!("pictures-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&temp);
    // Locked PDFs, already unlocked: original path -> readable copy (None when QPDF couldn't).
    let mut readable: HashMap<PathBuf, Option<PathBuf>> = HashMap::new();
    let mut counter = 0usize;
    #[cfg(windows)]
    native::init_thread();

    loop {
        let job = {
            let mut q = shared.queue.lock().unwrap();
            loop {
                if *shared.quit.lock().unwrap() {
                    let _ = std::fs::remove_dir_all(&temp);
                    return;
                }
                // The page asked for last is the one most likely on screen now.
                if let Some(j) = q.pop() {
                    break j;
                }
                q = shared.wake.wait(q).unwrap();
            }
        };
        let source = readable
            .entry(job.path.clone())
            .or_insert_with(|| match (&job.password, &qpdf) {
                (Some(pw), Some(exe)) if !pw.is_empty() => {
                    counter += 1;
                    let copy = temp.join(format!("unlocked-{counter}.pdf"));
                    unlock(exe, &job.path, pw, &copy).then_some(copy)
                }
                _ => Some(job.path.clone()),
            })
            .clone();
        let image = match source {
            Some(src) => match draw(&src, job.page, &temp) {
                Ok(png) => decode(&png),
                Err(why) => {
                    *problem.lock().unwrap() = why;
                    None
                }
            },
            None => {
                *problem.lock().unwrap() = "QPDF couldn't unlock the file for drawing.".into();
                None
            }
        };
        shared.done.lock().unwrap().insert((job.path, job.page), image);
        ctx.request_repaint();
    }
}

/// An unlocked copy of a PDF, for renderers that can't open the strongest locks.
pub(crate) fn unlock(exe: &Path, pdf: &Path, password: &str, out: &Path) -> bool {
    let dir = out.parent().unwrap_or(Path::new("."));
    let args = vec![format!("--password={password}"), "--decrypt".to_string(), pdf.to_string_lossy().into_owned(), out.to_string_lossy().into_owned()];
    crate::qpdf::run(exe, &args, dir, || false).succeeded()
}

pub(crate) fn decode(png: &[u8]) -> Option<egui::ColorImage> {
    let img = image::load_from_memory_with_format(png, image::ImageFormat::Png).ok()?.to_rgba8();
    let size = [img.width() as usize, img.height() as usize];
    Some(egui::ColorImage::from_rgba_unmultiplied(size, img.as_raw()))
}

/// Draws one page as PNG bytes with the first renderer that works.
pub(crate) fn draw(pdf: &Path, page: u32, temp: &Path) -> Result<Vec<u8>, String> {
    let mut why = Vec::new();
    #[cfg(windows)]
    match native::render(pdf, page) {
        Ok(png) => return Ok(png),
        Err(e) => why.push(format!("Windows PDF renderer: {e}")),
    }
    #[cfg(target_os = "macos")]
    match native::render(pdf, page, temp) {
        Ok(png) => return Ok(png),
        Err(e) => why.push(format!("PDFKit: {e}")),
    }
    for tool in ["pdftoppm", "mutool"] {
        match external(tool, pdf, page, temp) {
            Ok(png) => return Ok(png),
            Err(e) => why.push(format!("{tool}: {e}")),
        }
    }
    let _ = temp;
    Err(why.join("; "))
}

/// Looks for a program on the PATH and in the usual places (a Mac app's PATH is short).
pub fn find_program(name: &str) -> Option<PathBuf> {
    let exe = if cfg!(windows) { format!("{name}.exe") } else { name.to_string() };
    let mut dirs: Vec<PathBuf> = std::env::var_os("PATH").map(|p| std::env::split_paths(&p).collect()).unwrap_or_default();
    for extra in ["/opt/homebrew/bin", "/usr/local/bin", "/usr/bin", "/opt/local/bin"] {
        dirs.push(PathBuf::from(extra));
    }
    dirs.into_iter().map(|d| d.join(&exe)).find(|p| p.is_file())
}

fn external(tool: &str, pdf: &Path, page: u32, temp: &Path) -> Result<Vec<u8>, String> {
    let program = find_program(tool).ok_or_else(|| "not installed".to_string())?;
    let out = temp.join(format!("page-{}-{page}", std::process::id()));
    let png_path = if tool == "pdftoppm" {
        let status = crate::qpdf::command(&program)
            .args(["-png", "-singlefile", "-f", &page.to_string(), "-l", &page.to_string(), "-scale-to-x", &PICTURE_WIDTH.to_string(), "-scale-to-y", "-1"])
            .arg(pdf)
            .arg(&out)
            .output()
            .map_err(|e| e.to_string())?;
        if !status.status.success() {
            return Err(String::from_utf8_lossy(&status.stderr).lines().next().unwrap_or("failed").to_string());
        }
        out.with_extension("png")
    } else {
        let target = out.with_extension("png");
        let status = crate::qpdf::command(&program)
            .args(["draw", "-q", "-w", &PICTURE_WIDTH.to_string(), "-o"])
            .arg(&target)
            .arg(pdf)
            .arg(page.to_string())
            .output()
            .map_err(|e| e.to_string())?;
        if !status.status.success() {
            return Err(String::from_utf8_lossy(&status.stderr).lines().next().unwrap_or("failed").to_string());
        }
        target
    };
    let bytes = std::fs::read(&png_path).map_err(|e| e.to_string())?;
    let _ = std::fs::remove_file(&png_path);
    Ok(bytes)
}

// ---------------------------------------------------------------------------
// Windows: the PDF renderer that is part of Windows 10 and 11
// ---------------------------------------------------------------------------

#[cfg(windows)]
mod native {
    use super::PICTURE_WIDTH;
    use std::path::Path;
    use windows::core::HSTRING;
    use windows::Data::Pdf::{PdfDocument, PdfPageRenderOptions};
    use windows::Storage::Streams::{DataReader, InMemoryRandomAccessStream};
    use windows::Storage::StorageFile;
    use windows::Win32::System::WinRT::{RoInitialize, RO_INIT_MULTITHREADED};

    pub fn init_thread() {
        unsafe {
            let _ = RoInitialize(RO_INIT_MULTITHREADED);
        }
    }

    pub fn render(pdf: &Path, page: u32) -> Result<Vec<u8>, String> {
        let e = |x: windows::core::Error| x.message();
        // The path must be absolute and use backslashes.
        let full = std::fs::canonicalize(pdf).map_err(|x| x.to_string())?;
        let text = full.to_string_lossy().trim_start_matches(r"\\?\").to_string();
        let file = StorageFile::GetFileFromPathAsync(&HSTRING::from(text)).map_err(e)?.join().map_err(e)?;
        let doc = PdfDocument::LoadFromFileAsync(&file).map_err(e)?.join().map_err(e)?;
        if page < 1 || page > doc.PageCount().map_err(e)? {
            return Err("no such page".into());
        }
        let pdf_page = doc.GetPage(page - 1).map_err(e)?;
        let stream = InMemoryRandomAccessStream::new().map_err(e)?;
        let options = PdfPageRenderOptions::new().map_err(e)?;
        options.SetDestinationWidth(PICTURE_WIDTH).map_err(e)?;
        pdf_page.RenderWithOptionsToStreamAsync(&stream, &options).map_err(e)?.join().map_err(e)?;
        let size = stream.Size().map_err(e)? as u32;
        let reader = DataReader::CreateDataReader(&stream.GetInputStreamAt(0).map_err(e)?).map_err(e)?;
        reader.LoadAsync(size).map_err(e)?.join().map_err(e)?;
        let mut bytes = vec![0u8; size as usize];
        reader.ReadBytes(&mut bytes).map_err(e)?;
        Ok(bytes)
    }
}

// ---------------------------------------------------------------------------
// macOS: PDFKit, driven by a few lines of JavaScript for Automation
// ---------------------------------------------------------------------------

#[cfg(target_os = "macos")]
mod native {
    use super::PICTURE_WIDTH;
    use std::path::Path;
    use std::process::Command;

    const SCRIPT: &str = r#"
ObjC.import('PDFKit');
ObjC.import('AppKit');
function run(argv) {
  var doc = $.PDFDocument.alloc.initWithURL($.NSURL.fileURLWithPath(argv[0]));
  if (!doc) { return 'cannot open'; }
  var page = doc.pageAtIndex(parseInt(argv[1]) - 1);
  if (!page) { return 'no such page'; }
  var bounds = page.boundsForBox(0);
  var w = parseInt(argv[3]);
  var h = Math.round(w * bounds.size.height / bounds.size.width);
  var image = page.thumbnailOfSizeForBox($.NSMakeSize(w, h), 0);
  var rep = $.NSBitmapImageRep.imageRepWithData(image.TIFFRepresentation);
  var png = rep.representationUsingTypeProperties($.NSBitmapImageFileTypePNG, $());
  png.writeToFileAtomically(argv[2], true);
  return 'ok';
}
"#;

    pub fn render(pdf: &Path, page: u32, temp: &Path) -> Result<Vec<u8>, String> {
        let out = temp.join(format!("pdfkit-{}-{page}.png", std::process::id()));
        let script = temp.join("pdfkit.js");
        if !script.exists() {
            std::fs::write(&script, SCRIPT).map_err(|e| e.to_string())?;
        }
        let result = Command::new("osascript")
            .args(["-l", "JavaScript"])
            .arg(&script)
            .arg(pdf)
            .arg(page.to_string())
            .arg(&out)
            .arg(PICTURE_WIDTH.to_string())
            .output()
            .map_err(|e| e.to_string())?;
        let said = String::from_utf8_lossy(&result.stdout).trim().to_string();
        if !result.status.success() || said != "ok" {
            let err = String::from_utf8_lossy(&result.stderr).lines().next().unwrap_or("").to_string();
            return Err(if said.is_empty() { err } else { said });
        }
        let bytes = std::fs::read(&out).map_err(|e| e.to_string())?;
        let _ = std::fs::remove_file(&out);
        Ok(bytes)
    }
}



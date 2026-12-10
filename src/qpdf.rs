//! Finds and runs the QPDF command-line program.

use std::path::{Path, PathBuf};
use std::process::Command;

#[cfg(windows)]
const EXE: &str = "qpdf.exe";
#[cfg(not(windows))]
const EXE: &str = "qpdf";

/// A command that never opens a console window on Windows.
pub fn command(program: impl AsRef<std::ffi::OsStr>) -> Command {
    #[allow(unused_mut)]
    let mut cmd = Command::new(program);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    cmd
}

/// Looks for QPDF: next to the program (`qpdf/bin`), in a `tools/qpdf` folder up the tree
/// (as when running from the source folder), then on the PATH.
pub fn locate(saved: Option<&Path>) -> Option<PathBuf> {
    if let Some(p) = saved {
        if p.is_file() {
            return Some(p.to_path_buf());
        }
    }
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            candidates.push(dir.join("qpdf").join("bin").join(EXE));
            candidates.push(dir.join("qpdf").join(EXE));
            // Running from `target/debug` inside the source tree.
            for up in dir.ancestors().take(10) {
                candidates.push(up.join("tools").join("qpdf").join("bin").join(EXE));
                candidates.push(up.join("src").join("PdfManager").join("tools").join("qpdf").join("bin").join(EXE));
            }
        }
    }
    if let Some(found) = candidates.into_iter().find(|c| c.is_file()) {
        return Some(found);
    }
    if let Some(path) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path) {
            let c = dir.join(EXE);
            if c.is_file() {
                return Some(c);
            }
        }
    }
    None
}

/// The version text, such as "12.4.3", or None when this isn't a working QPDF.
pub fn version(exe: &Path) -> Option<String> {
    let out = command(exe).arg("--version").output().ok()?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&out.stdout);
    text.lines()
        .next()?
        .split_whitespace()
        .last()
        .map(|v| v.to_string())
}

/// How many pages a PDF has, or why QPDF couldn't tell.
pub enum Inspection {
    Pages(u32),
    NeedsPassword,
    Unreadable(String),
}

pub fn inspect(exe: &Path, pdf: &Path, password: Option<&str>) -> Inspection {
    let mut cmd = command(exe);
    if let Some(p) = password.filter(|p| !p.is_empty()) {
        cmd.arg(format!("--password={p}"));
    }
    cmd.arg("--show-npages").arg(pdf);
    match cmd.output() {
        Ok(out) => {
            let stdout = String::from_utf8_lossy(&out.stdout);
            let stderr = String::from_utf8_lossy(&out.stderr);
            let ok = out.status.success() || out.status.code() == Some(3);
            if ok {
                if let Some(n) = stdout.lines().last().and_then(|l| l.trim().parse().ok()) {
                    return Inspection::Pages(n);
                }
            }
            if stderr.to_lowercase().contains("invalid password") {
                Inspection::NeedsPassword
            } else {
                let first = stderr.lines().next().unwrap_or("QPDF couldn't read this file.");
                Inspection::Unreadable(first.trim().to_string())
            }
        }
        Err(e) => Inspection::Unreadable(e.to_string()),
    }
}

/// What QPDF said and how it ended.
#[derive(Clone, Debug)]
pub struct QpdfResult {
    pub exit_code: i32,
    pub output: String,
}

impl QpdfResult {
    /// QPDF exits with 0 when all is well, 3 when it finished with warnings and 2 on errors.
    pub fn succeeded(&self) -> bool {
        self.exit_code == 0 || self.exit_code == 3
    }
    pub fn has_warnings(&self) -> bool {
        self.exit_code == 3
    }
    /// The most useful line of what QPDF printed, for showing to a person.
    pub fn first_line(&self) -> String {
        self.output.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or("").to_string()
    }
}

/// Runs QPDF with its instructions in a short-lived file, not on the command line. That keeps
/// passwords out of the process list and removes the limit on how many files fit. `should_stop`
/// is asked every few milliseconds; when it says yes, QPDF is stopped.
pub fn run(exe: &Path, args: &[String], work: &Path, should_stop: impl Fn() -> bool) -> QpdfResult {
    use std::io::{Read, Write};
    use std::process::Stdio;
    static COUNTER: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let arg_file = work.join(format!("{}.args", COUNTER.fetch_add(1, std::sync::atomic::Ordering::SeqCst)));
    // One argument per line, in UTF-8, so non-English names and passwords survive.
    let written = std::fs::File::create(&arg_file).and_then(|mut f| {
        for a in args {
            f.write_all(a.as_bytes())?;
            f.write_all(b"\n")?;
        }
        Ok(())
    });
    if let Err(e) = written {
        return QpdfResult { exit_code: 2, output: e.to_string() };
    }
    let spawned = command(exe)
        .arg(format!("@{}", arg_file.to_string_lossy()))
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn();
    let mut child = match spawned {
        Ok(c) => c,
        Err(e) => {
            let _ = std::fs::remove_file(&arg_file);
            return QpdfResult { exit_code: 2, output: e.to_string() };
        }
    };
    let mut out = child.stdout.take();
    let mut err = child.stderr.take();
    let out_thread = std::thread::spawn(move || {
        let mut s = String::new();
        if let Some(o) = out.as_mut() {
            let _ = o.read_to_string(&mut s);
        }
        s
    });
    let err_thread = std::thread::spawn(move || {
        let mut s = String::new();
        if let Some(e) = err.as_mut() {
            let _ = e.read_to_string(&mut s);
        }
        s
    });
    let status = loop {
        match child.try_wait() {
            Ok(Some(s)) => break Some(s),
            Ok(None) => {
                if should_stop() {
                    let _ = child.kill();
                    let _ = child.wait();
                    break None;
                }
                std::thread::sleep(std::time::Duration::from_millis(15));
            }
            Err(_) => break None,
        }
    };
    let stdout = out_thread.join().unwrap_or_default();
    let stderr = err_thread.join().unwrap_or_default();
    let _ = std::fs::remove_file(&arg_file);
    QpdfResult {
        exit_code: status.and_then(|s| s.code()).unwrap_or(-1),
        output: format!("{stderr}\n{stdout}").trim().to_string(),
    }
}

/// Whether a file has a password or limits: QPDF's `--is-encrypted` ends with 0 when it does
/// and 2 when it doesn't, and needs no password to tell.
pub fn is_encrypted(exe: &Path, pdf: &Path) -> Option<bool> {
    let out = command(exe).arg("--is-encrypted").arg(pdf).output().ok()?;
    match out.status.code() {
        Some(0) => Some(true),
        Some(2) => Some(false),
        _ => None,
    }
}


//! Carries out a plan. Every result is written to a private working folder first and only moved
//! to the output folder once all of it has worked, so a failure can't damage an existing file.
//! Several QPDF runs go at once. A port of the Windows version's `OperationRunner`.

use crate::planner::{describe_command, Job, Plan, OUTPUT_TOKEN};
use crate::qpdf::{self, QpdfResult};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Outcome {
    Succeeded,
    Failed,
    Cancelled,
}

#[derive(Clone, Debug)]
pub struct OperationResult {
    pub outcome: Outcome,
    pub had_warnings: bool,
    pub message: String,
    pub output_files: Vec<PathBuf>,
}

impl OperationResult {
    fn failed(message: impl Into<String>) -> Self {
        OperationResult { outcome: Outcome::Failed, had_warnings: false, message: message.into(), output_files: Vec::new() }
    }
    fn cancelled() -> Self {
        OperationResult { outcome: Outcome::Cancelled, had_warnings: false, message: "Cancelled. Nothing was saved.".into(), output_files: Vec::new() }
    }
}

/// What a running job tells the window.
pub enum Event {
    Log(String),
    Progress(usize, usize),
    Done(OperationResult),
}

/// Each QPDF run uses one processor core and spends part of its time waiting for the disk, so a
/// few at once finish a batch much sooner. Kept below the core count so the PC stays responsive.
pub fn default_parallelism() -> usize {
    let cores = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(2);
    cores.saturating_sub(1).clamp(1, 8)
}

pub fn run(plan: Plan, exe: PathBuf, cancel: Arc<AtomicBool>, tx: Sender<Event>, max_parallel: usize) {
    let result = run_inner(&plan, &exe, &cancel, &tx, max_parallel.max(1));
    let _ = tx.send(Event::Done(result));
}

fn work_folder() -> std::io::Result<PathBuf> {
    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    let dir = std::env::temp_dir().join("PdfManager").join(format!("{}-{nanos}", std::process::id()));
    std::fs::create_dir_all(&dir)?;
    Ok(dir)
}

/// Removes anything an earlier run couldn't clean up, such as after a power cut.
pub fn clean_up_leftovers() {
    let root = std::env::temp_dir().join("PdfManager");
    let cutoff = std::time::SystemTime::now() - std::time::Duration::from_secs(24 * 3600);
    if let Ok(read) = std::fs::read_dir(root) {
        for e in read.flatten() {
            let old = e.metadata().and_then(|m| m.modified()).map(|t| t < cutoff).unwrap_or(false);
            if old {
                let _ = if e.path().is_dir() { std::fs::remove_dir_all(e.path()) } else { std::fs::remove_file(e.path()) };
            }
        }
    }
}

fn run_inner(plan: &Plan, exe: &Path, cancel: &Arc<AtomicBool>, tx: &Sender<Event>, max_parallel: usize) -> OperationResult {
    let work = match work_folder() {
        Ok(w) => w,
        Err(e) => return OperationResult::failed(format!("Couldn't make a working folder: {e}")),
    };
    let result = run_in(plan, exe, cancel, tx, max_parallel, &work);
    let _ = std::fs::remove_dir_all(&work);
    result
}

fn run_in(plan: &Plan, exe: &Path, cancel: &Arc<AtomicBool>, tx: &Sender<Event>, max_parallel: usize, work: &Path) -> OperationResult {
    let job_count = plan.jobs.len();
    let stop = Arc::new(AtomicBool::new(false)); // set when one job fails, to stop the others
    let next = AtomicUsize::new(0);
    let done = AtomicUsize::new(0);
    let outcomes: Mutex<Vec<Option<QpdfResult>>> = Mutex::new(vec![None; job_count]);
    let first_failure: Mutex<Option<String>> = Mutex::new(None);
    let log_lock = Mutex::new(());

    // Pass 1: every QPDF run, several at once. Each writes into its own folder.
    std::thread::scope(|scope| {
        for _ in 0..max_parallel.min(job_count.max(1)) {
            scope.spawn(|| loop {
                if cancel.load(Ordering::Relaxed) || stop.load(Ordering::Relaxed) {
                    return;
                }
                let i = next.fetch_add(1, Ordering::SeqCst);
                if i >= job_count {
                    return;
                }
                let job = &plan.jobs[i];
                let job_folder = work.join(i.to_string());
                if let Err(e) = std::fs::create_dir_all(&job_folder) {
                    *first_failure.lock().unwrap() = Some(format!("{} failed: {e}", job.description));
                    stop.store(true, Ordering::Relaxed);
                    return;
                }
                // Working names are plain on purpose; the real names are applied when results are moved.
                let work_output = job_folder.join(if job.target.split { "out-%d.pdf" } else { "out.pdf" });
                let args: Vec<String> = job
                    .args
                    .iter()
                    .map(|a| if a == OUTPUT_TOKEN { work_output.to_string_lossy().into_owned() } else { a.clone() })
                    .collect();

                let stopper = StopWatcher { cancel: cancel.clone(), stop: stop.clone() };
                let result = qpdf::run(exe, &args, work, || stopper.should_stop());

                {
                    let _g = log_lock.lock().unwrap();
                    let mut block = format!("{}:\n{}", job.description, describe_command(&args));
                    if !result.output.is_empty() {
                        block.push('\n');
                        block.push_str(&result.output);
                    }
                    let _ = tx.send(Event::Log(block));
                }
                if cancel.load(Ordering::Relaxed) {
                    return;
                }
                if !result.succeeded() {
                    let mut f = first_failure.lock().unwrap();
                    if f.is_none() {
                        *f = Some(format!("{} failed: {}", job.description, result.first_line()));
                    }
                    stop.store(true, Ordering::Relaxed);
                    outcomes.lock().unwrap()[i] = Some(result);
                    return;
                }
                outcomes.lock().unwrap()[i] = Some(result);
                let n = done.fetch_add(1, Ordering::SeqCst) + 1;
                let _ = tx.send(Event::Progress(n, job_count));
            });
        }
    });

    if cancel.load(Ordering::Relaxed) {
        let _ = tx.send(Event::Log("Cancelled. Nothing was saved.".into()));
        return OperationResult::cancelled();
    }
    if let Some(f) = first_failure.lock().unwrap().take() {
        return OperationResult::failed(f);
    }

    // Results in list order; a split run's pieces in page order (QPDF zero-pads their numbers).
    let outcomes = outcomes.into_inner().unwrap();
    let had_warnings = outcomes.iter().flatten().any(|r| r.has_warnings());
    let mut finished: Vec<(PathBuf, PathBuf, Option<String>)> = Vec::new();
    for (i, job) in plan.jobs.iter().enumerate() {
        let mut produced: Vec<PathBuf> = std::fs::read_dir(work.join(i.to_string()))
            .map(|r| r.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "pdf")).collect())
            .unwrap_or_default();
        produced.sort();
        for p in produced {
            let dest = plan.output_folder.join(final_name(job, &p));
            let read_pw = job.read_password.clone().or_else(|| plan.result_password.clone());
            finished.push((p, dest, read_pw));
        }
    }
    if finished.is_empty() {
        return OperationResult::failed("QPDF finished but didn't produce a file. See the details below.");
    }

    // Pass 2: read every result back before anything reaches the output folder, also several at once.
    let output_bytes: u64 = finished.iter().map(|(s, _, _)| std::fs::metadata(s).map(|m| m.len()).unwrap_or(0)).sum();
    let counts: Mutex<Vec<Option<u32>>> = Mutex::new(vec![None; finished.len()]);
    let next = AtomicUsize::new(0);
    std::thread::scope(|scope| {
        for _ in 0..max_parallel.min(finished.len()) {
            scope.spawn(|| loop {
                let i = next.fetch_add(1, Ordering::SeqCst);
                if i >= finished.len() || cancel.load(Ordering::Relaxed) {
                    return;
                }
                let (src, _, pw) = &finished[i];
                let n = match qpdf::inspect(exe, src, pw.as_deref()) {
                    qpdf::Inspection::Pages(n) => Some(n),
                    _ => None,
                };
                counts.lock().unwrap()[i] = n;
            });
        }
    });
    if cancel.load(Ordering::Relaxed) {
        return OperationResult::cancelled();
    }
    let counts = counts.into_inner().unwrap();
    if counts.iter().any(|c| c.is_none()) {
        return OperationResult::failed("The new PDF didn't read back correctly, so it wasn't saved. See the details below.");
    }
    let total_pages: u32 = counts.iter().flatten().sum();

    if let Err(e) = std::fs::create_dir_all(&plan.output_folder) {
        let _ = tx.send(Event::Log(e.to_string()));
        return OperationResult::failed("Couldn't save the result. Check the folder is writable and the file isn't open in another program.");
    }
    let mut saved = Vec::new();
    for (src, dest, _) in &finished {
        if let Err(e) = move_file(src, dest) {
            let _ = tx.send(Event::Log(e.to_string()));
            return OperationResult::failed("Couldn't save the result. Check the folder is writable and the file isn't open in another program.");
        }
        saved.push(dest.clone());
    }
    OperationResult {
        outcome: Outcome::Succeeded,
        had_warnings,
        message: describe_success(&saved, total_pages, had_warnings) + &describe_saving(plan.input_bytes, output_bytes),
        output_files: saved,
    }
}

struct StopWatcher {
    cancel: Arc<AtomicBool>,
    stop: Arc<AtomicBool>,
}

impl StopWatcher {
    fn should_stop(&self) -> bool {
        self.cancel.load(Ordering::Relaxed) || self.stop.load(Ordering::Relaxed)
    }
}

fn final_name(job: &Job, produced: &Path) -> String {
    if !job.target.split {
        return format!("{}.pdf", job.target.base);
    }
    // out-03.pdf becomes myname-03.pdf
    let name = produced.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    format!("{}{}", job.target.base, &name["out".len()..])
}

fn move_file(src: &Path, dest: &Path) -> std::io::Result<()> {
    if std::fs::rename(src, dest).is_ok() {
        return Ok(());
    }
    // A different disk: copy, then remove the original.
    std::fs::copy(src, dest)?;
    let _ = std::fs::remove_file(src);
    Ok(())
}

fn describe_success(saved: &[PathBuf], total_pages: u32, warnings: bool) -> String {
    let pages = if total_pages == 1 { "1 page".to_string() } else { format!("{total_pages} pages") };
    let mut m = if saved.len() == 1 {
        let name = saved[0].file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        format!("Created {name} ({pages}).")
    } else {
        format!("Created {} files ({pages} in total).", saved.len())
    };
    if warnings {
        m.push_str(" QPDF noted some minor issues; see the details.");
    }
    m
}

/// For Reduce Size: how much smaller the result is.
fn describe_saving(input: Option<u64>, output: u64) -> String {
    let Some(input) = input.filter(|i| *i > 0) else { return String::new() };
    if output >= input {
        return format!(" It's already as small as this level can make it ({}); try a stronger level.", crate::model::size_text(output));
    }
    let percent = (100.0 * (input - output) as f64 / input as f64).round();
    format!(" {} → {}, {percent}% smaller.", crate::model::size_text(input), crate::model::size_text(output))
}

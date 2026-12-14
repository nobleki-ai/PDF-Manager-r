//! PDF Manager for Windows, macOS and Linux. The PDF work is done by QPDF.
// No console window behind the program on Windows.
#![cfg_attr(windows, windows_subsystem = "windows")]

mod app;
mod help;
mod settings;
mod model;
mod pagerange;
mod pageview;
mod planner;
mod runner;
#[cfg(test)]
mod runner_tests;
mod qpdf;
mod render;
mod theme;

use eframe::egui;

/// What the program was started with.
#[derive(Default, Clone)]
pub struct Startup {
    pub paths: Vec<String>,
    pub tab: Option<String>,
    pub theme: Option<String>,
    pub screenshot: Option<String>,
    pub show_pages: bool,
    /// --show-help[=topic]: open the Help window at start (empty means the first topic).
    pub help: Option<String>,
    pub demo: bool,
}

fn parse_args() -> Startup {
    let mut s = Startup::default();
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        let lower = arg.to_ascii_lowercase();
        if lower == "--screenshot" {
            s.screenshot = args.next();
        } else if let Some(v) = lower.strip_prefix("--screenshot=") {
            s.screenshot = Some(arg[arg.len() - v.len()..].to_string());
        } else if lower == "--tab" {
            s.tab = args.next();
        } else if let Some(v) = lower.strip_prefix("--tab=") {
            s.tab = Some(v.to_string());
        } else if let Some(v) = lower.strip_prefix("--theme=") {
            s.theme = Some(v.to_string());
        } else if lower == "--show-pages" {
            s.show_pages = true;
        } else if lower == "--show-help" {
            s.help = Some(String::new());
        } else if lower.starts_with("--show-help=") {
            s.help = Some(arg["--show-help=".len()..].to_string());
        } else if lower == "--demo" {
            s.demo = true;
        } else if !arg.starts_with("--") {
            s.paths.push(arg);
        }
    }
    s
}

/// The window and taskbar icon: the same logo as the header, from a small embedded picture.
fn window_icon() -> egui::IconData {
    let png = include_bytes!("../assets/icon.png");
    match image::load_from_memory_with_format(png, image::ImageFormat::Png) {
        Ok(img) => {
            let img = img.to_rgba8();
            let (width, height) = img.dimensions();
            egui::IconData { rgba: img.into_raw(), width, height }
        }
        Err(_) => egui::IconData::default(),
    }
}

fn main() -> eframe::Result {
    let startup = parse_args();
    let quiet = startup.screenshot.is_some();

    let mut viewport = egui::ViewportBuilder::default()
        .with_icon(window_icon())
        .with_title("PDF Manager -R")
        .with_inner_size([1180.0, 940.0])
        .with_min_inner_size([1000.0, 760.0])
        .with_drag_and_drop(true);
    if quiet {
        // A picture is being taken: open without taking focus, and (on Windows) behind other windows.
        viewport = viewport.with_active(false);
        #[cfg(windows)]
        {
            viewport = viewport.with_window_level(egui::WindowLevel::AlwaysOnBottom);
        }
    }
    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };

    eframe::run_native(
        "PDF Manager -R",
        options,
        Box::new(move |cc| Ok(Box::new(app::PdfManagerApp::new(cc, startup.clone())))),
    )
}







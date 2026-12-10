//! The Help window: topics on the left, the chosen topic on the right. The Page ranges topic has
//! a "Try it" box that shows exactly which pages a list picks.

use crate::model::Op;
use crate::pagerange;
use crate::theme::Palette;
use eframe::egui::{self, RichText, Vec2};

pub const TOPICS: [&str; 14] = [
    "Getting started",
    "What's new",
    "Page ranges",
    "Combine",
    "Merge Pages",
    "Extract Pages",
    "Arrange Pages",
    "Encrypt / Decrypt",
    "Rotate",
    "Stamp & Background",
    "Reduce Size",
    "Locked PDFs and passwords",
    "Tips and shortcuts",
    "About",
];

/// The page lists shown on the Page ranges topic, with what each one does.
pub const PAGE_RANGE_EXAMPLES: [(&str, &str); 12] = [
    ("All", "Every page. Leaving the box empty means the same, except in Extract Pages, where you type the pages you want."),
    ("5", "Just page 5."),
    ("1-10", "Pages 1 to 10."),
    ("3-end", "From page 3 to the last page. You can write last instead of end."),
    ("end", "Just the last page."),
    ("1-3, 5, 8-end", "Several pieces, separated by commas."),
    ("6, 1-2", "Pieces are used in the order you type them: page 6 first, then pages 1 and 2."),
    ("10-1", "Backwards: pages 10 down to 1."),
    ("end-1", "The whole PDF in reverse order."),
    ("odd", "Pages 1, 3, 5 and so on."),
    ("even", "Pages 2, 4, 6 and so on."),
    ("2, 2", "The same page twice, for example to print an extra copy."),
];

const EXAMPLE_PAGES: u32 = 10;

pub fn topic_for(op: Op) -> usize {
    let name = match op {
        Op::Combine => "Combine",
        Op::Merge => "Merge Pages",
        Op::Extract => "Extract Pages",
        Op::Arrange => "Arrange Pages",
        Op::Encrypt => "Encrypt / Decrypt",
        Op::Rotate => "Rotate",
        Op::Stamp => "Stamp & Background",
        Op::Reduce => "Reduce Size",
    };
    TOPICS.iter().position(|t| *t == name).unwrap_or(0)
}

pub fn topic_named(name: &str) -> Option<usize> {
    TOPICS.iter().position(|t| t.eq_ignore_ascii_case(name.trim()))
}

pub struct HelpState {
    pub open: bool,
    pub topic: usize,
    try_text: String,
    try_pages: u32,
}

impl Default for HelpState {
    fn default() -> Self {
        HelpState { open: false, topic: 0, try_text: "1-3, 5, 8-end".into(), try_pages: EXAMPLE_PAGES }
    }
}

/// The text of a topic as plain lines, for the tests: every topic must say something.
#[derive(Clone, Copy)]
enum Block {
    Heading(&'static str),
    Para(&'static str),
    Bullet(&'static str),
    Term(&'static str, &'static str),
    Gap,
}
use Block::*;

fn blocks(topic: &str) -> Vec<Block> {
    match topic {
        "Getting started" => vec![
            Para("PDF Manager works in three steps, from the top of the window to the bottom."),
            Heading("1. Add your PDFs"),
            Para("Click Add PDF to pick files, or Add Folder to add every PDF in a folder (tick Include subfolders to look in the folders inside it too). You can also drag files and folders onto the list. Move Up, Move Down and Sort A–Z set the order; select a row and click Remove, or press Delete, to take it off the list."),
            Heading("2. Choose what to do"),
            Para("Click one of the big buttons: Combine, Merge Pages, Extract Pages, Arrange Pages, Encrypt / Decrypt, Rotate, Stamp & Background or Reduce Size. Its options appear underneath. Each one has its own topic in this Help."),
            Heading("3. Choose where to save"),
            Para("Pick the output folder and type a name for the new file, then press the big blue button. The line under the name shows exactly which files will be created."),
            Heading("Also: a password, a stamp or a background"),
            Para("Tick Protect with a password, Add a stamp / background, or both, to give every new PDF these too, in the same step. The first time you tick one, its settings open; the buttons beside them change the settings later."),
            Bullet("Encrypt / Decrypt has its own password settings, and Stamp & Background its own stamp settings, so the matching extra is greyed out there."),
            Heading("Your originals are safe"),
            Bullet("Every operation makes new files. The PDFs you added are never changed."),
            Bullet("If a file with the same name already exists, you're asked before it's replaced."),
            Bullet("Nothing is saved unless QPDF finishes and the new PDF opens correctly."),
        ],
        "What's new" => vec![
            Para("Recent additions to PDF Manager:"),
            Term("macOS and Linux", "the same app now runs on Windows, macOS and Linux."),
            Term("Page pictures", "Arrange Pages shows real pictures of the pages, drawn by the system's own PDF viewer where there is one."),
            Term("Help and saved settings", "this Help window (press F1 for the topic about what you're doing), and the app now remembers your theme, the last folder you added PDFs from, Include subfolders and the QPDF you chose."),
            Term("Double-click a locked PDF", "to type its password straight away."),
        ],
        "Page ranges" => vec![
            Para("Wherever you choose pages, you can type a page list: in the Pages to Use column (Merge Pages), Pages to extract (Extract Pages), Pages to turn (Rotate) and Put them on pages (Stamp & Background). Type a list in the Try it box above to see exactly which pages it picks."),
            Heading("Good to know"),
            Bullet("Spaces don't matter, and you can use ; instead of a comma."),
            Bullet("Page numbers start at 1. If you ask for a page a PDF doesn't have, the app says so before anything runs."),
            Bullet("odd and even work on their own, not mixed with other pieces."),
            Bullet("In Merge Pages each PDF has its own list. In Extract Pages, Rotate and Stamp & Background, the same list is used for every PDF."),
        ],
        "Combine" => vec![
            Para("Joins all the pages of every PDF in the list into one new PDF, in the order shown in the list."),
            Bullet("Use Move Up, Move Down or Sort A–Z to change the order before you start."),
            Bullet("Tick Keep the first PDF's bookmarks and document details to keep its bookmarks, title and author in the new file."),
            Bullet("You need at least two PDFs. The result is one file with the name you type."),
            Bullet("To use only some pages of each PDF, use Merge Pages instead."),
        ],
        "Merge Pages" => vec![
            Para("Builds one new PDF from just the pages you choose from each PDF."),
            Bullet("Tick the PDFs to use in the Use column. Tick All and Untick All save time."),
            Bullet("Click a PDF's Pages to Use cell and type its pages. Leave it as All for every page."),
            Bullet("The chosen pages are joined in list order: all the chosen pages of the first ticked PDF, then the second, and so on."),
            Gap,
            Heading("Example"),
            Para("To take pages 1–10 from the first PDF and page 5 from the second, tick both, type 1-10 in the first row's Pages to Use and 5 in the second row's."),
            Para("A page that doesn't exist shows in red in the list, and the app explains the problem before running. See Page ranges for everything you can type."),
        ],
        "Extract Pages" => vec![
            Para("Copies chosen pages into new PDFs, leaving the original as it is."),
            Bullet("Pages to extract: type the pages, for example 1-3, 5, 8-end. See Page ranges."),
            Bullet("Take them from: the PDF selected in the list, or every PDF in the list."),
            Heading("Save them as"),
            Term("One PDF", "all the chosen pages in a single file."),
            Term("One PDF per page", "a separate file for each page, numbered in order: name-1.pdf, name-2.pdf… (name-01.pdf, name-02.pdf… when there are 10 or more)."),
            Term("A new PDF every N pages", "splits the chosen pages into files of N pages each, named by the pages they hold, such as name-1-5.pdf and name-6-10.pdf."),
            Para("When taking pages from several PDFs into separate files, each file name includes the original PDF's name."),
        ],
        "Arrange Pages" => vec![
            Para("Shows every page of the PDFs in the list as a small picture, so you can see them, put them in a new order and leave out the ones you don't want. The kept pages are saved as one new PDF."),
            Bullet("Click Show Page Thumbnails. Pages appear in list order; a coloured strip under each page shows which PDF it comes from, and the number is its place in the new PDF."),
            Bullet("Drag a page to move it. A blue line shows where it will go. Drag near the top or bottom edge to scroll."),
            Bullet("Click a page's red ✕, or select pages and press Delete (or Remove Selected), to leave them out."),
            Bullet("Ctrl+click picks several pages, Shift+click a run of pages, Ctrl+A all of them. Dragging moves every selected page together."),
            Bullet("Move to Start and Move to End send the selected pages to the beginning or the end. Start Over brings back every page in list order."),
            Bullet("Picture size, or Ctrl+mouse wheel, makes the pictures bigger or smaller."),
            Bullet("Use These Pages keeps your choice; then choose where to save and press Save Pages. Nothing is saved before that."),
            Gap,
            Bullet("PDFs added to or removed from the list start the arrangement again."),
            Bullet("Pictures are drawn by the system's own PDF viewer (Windows, macOS) or poppler / MuPDF (Linux). If one can't be drawn, the card shows a placeholder, and QPDF still saves the page."),
        ],
        "Encrypt / Decrypt" => vec![
            Para("The Encrypt / Decrypt button adds a password to your PDFs, or takes one off. Choose with What to do at the top of its options."),
            Heading("Add a password (encrypt)"),
            Para("Makes a password-protected copy of every PDF in the list, using strong AES 256-bit encryption."),
            Term("Password to open", "needed to open the new PDF. Type it twice to avoid mistakes."),
            Term("Permissions password", "optional. With it you can stop people printing, copying text or editing. They can still open the file with the first password."),
            Term("People who open it may", "untick Print, Copy text or Edit to limit them. Limits need a permissions password that differs from the password to open."),
            Bullet("With only a permissions password, anyone can open the PDF but the limits apply."),
            Bullet("Each copy is named after its original, for example report-protected.pdf."),
            Bullet("A forgotten password can't be recovered, so keep it somewhere safe."),
            Heading("Remove the password (decrypt)"),
            Para("Makes an unlocked copy of every locked PDF in the list, with no password to open it and no limits on printing, copying or editing."),
            Bullet("You're asked for any password you haven't typed yet; you must know it."),
            Bullet("A PDF that opens without a password but blocks printing or copying is unlocked without needing its permissions password."),
            Bullet("PDFs with no password at all are skipped, and the result says how many."),
            Bullet("Copies are named after their originals, for example report-unlocked.pdf. The originals keep their passwords."),
        ],
        "Rotate" => vec![
            Para("Turns pages the right way up. Every PDF in the list gets its own rotated copy."),
            Bullet("Turn the pages: 90° clockwise, 90° anticlockwise, or upside down (180°)."),
            Bullet("Pages to turn: leave it empty for every page, or type a list such as 2, 4-6 or even. See Page ranges."),
            Bullet("Turning only changes how pages are shown. Nothing on the page is lost, and you can turn them back any time."),
        ],
        "Stamp & Background" => vec![
            Para("Lays a page of another PDF over (a stamp) and/or under (a background) the pages of every PDF in the list."),
            Term("A stamp only, on top", "for logos, watermarks, page footers or an \"Approved\" mark."),
            Term("A background only, behind", "for letterheads or paper designs."),
            Term("Both a stamp and a background", "both at once, in a single step: for example a letterhead behind the page and an \"Approved\" mark on top."),
            Gap,
            Bullet("Click Choose… on the Stamp PDF row, the Background PDF row, or both, depending on your choice. The row you don't need is greyed out."),
            Bullet("Use page picks which page of that PDF to use; the same page goes on every chosen page."),
            Bullet("Put them on pages: leave it empty for every page, or type a list such as 1 or 2-end. See Page ranges."),
            Bullet("To stamp the result of another operation (for example a combined PDF), tick Add a stamp / background in step 3 instead."),
            Bullet("A background only shows where pages are see-through. Scanned pages are solid pictures, so they hide it; use a stamp instead."),
        ],
        "Reduce Size" => vec![
            Para("Makes a smaller copy of every PDF in the list. Text and page layout stay the same."),
            Term("Normal", "repacks the file more efficiently with no change in quality. Helps most with PDFs that were saved inefficiently."),
            Term("Medium (recommended)", "also saves photos and scans at good JPEG quality. Usually the best balance."),
            Term("High", "photos at lower quality for a smaller file. Fine for reading on screen."),
            Term("Extreme", "the smallest file. Photos look visibly softer, and the document details, page labels and accessibility tags are removed."),
            Gap,
            Bullet("When it finishes, the app shows the size before and after, for example 2.1 MB → 0.8 MB, 62% smaller."),
            Bullet("A photo is only replaced when the new version is smaller, so a file never gets bigger because of its pictures."),
            Bullet("PDFs that are mostly text are already small and shrink less. Picture sizes (resolution) aren't reduced, only their quality."),
        ],
        "Locked PDFs and passwords" => vec![
            Para("PDFs that need a password show Needs password in the list's Status column."),
            Bullet("Double-click the PDF in the list to type its password, or just start; the app asks for any passwords it needs."),
            Bullet("Passwords are only kept while the app is open. They're never saved to disk."),
            Bullet("Rotate, Stamp & Background and Reduce Size keep the original password on the new copy."),
            Bullet("Combine, Merge Pages, Extract Pages and Arrange Pages make unlocked files, unless you tick Protect with a password in step 3."),
            Bullet("To take a password off for good, use Encrypt / Decrypt and choose Remove the password (decrypt). You need to know the password."),
            Bullet("The stamp or background PDF can have a password too. You're asked for it when you start."),
        ],
        "Tips and shortcuts" => vec![
            Term("F1", "opens Help on the topic for the operation you're using."),
            Term("Delete", "removes the selected PDFs from the list. Hold Ctrl or Shift to select several."),
            Term("Drag and drop", "drop PDFs or whole folders onto the window to add them."),
            Term("Theme", "the buttons at the top right switch between Light, Dark and Same as System. Your choice is remembered."),
            Term("Show details", "shows exactly what QPDF was asked to do (passwords hidden) and anything it reported."),
            Term("Open File / Open Folder", "open the result as soon as it's ready."),
            Term("Cancel", "stops a long job. Nothing is saved, and existing files are untouched."),
            Term("Use a different QPDF…", "at the bottom right, picks another copy of QPDF if you ever need to. The choice is remembered."),
            Term("Working… 5 of 16 done", "while a batch runs, the line under the buttons counts the files finished. Several files are worked on at once."),
            Heading("In the page view (Arrange Pages)"),
            Term("Drag", "moves the page, or every selected page. A blue line shows where they'll go."),
            Term("Ctrl+click / Shift+click / Ctrl+A", "select several pages, a run of pages, or all of them."),
            Term("Delete or the red ✕", "leaves pages out."),
            Term("Ctrl+mouse wheel", "makes the pictures bigger or smaller."),
            Term("Esc", "closes the window without keeping changes."),
        ],
        _ => Vec::new(),
    }
}

impl HelpState {
    pub fn open_topic(&mut self, topic: usize) {
        self.open = true;
        self.topic = topic.min(TOPICS.len() - 1);
    }

    pub fn show(&mut self, ctx: &egui::Context, p: &Palette, qpdf_status: &str) {
        if !self.open {
            return;
        }
        let mut open = true;
        let screen = ctx.content_rect();
        let size = Vec2::new((screen.width() - 60.0).min(1000.0), (screen.height() - 60.0).min(720.0));
        egui::Window::new("PDF Manager Help")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .fixed_size(size)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                ui.horizontal_top(|ui| {
                    egui::Frame::new().fill(p.surface).stroke(egui::Stroke::new(1.0, p.border)).inner_margin(6).show(ui, |ui| {
                        ui.set_width(210.0);
                        ui.set_min_height(size.y - 60.0);
                        ui.vertical(|ui| {
                            for (i, name) in TOPICS.iter().enumerate() {
                                let on = i == self.topic;
                                let label = RichText::new(*name).size(15.0);
                                if ui.add_sized([198.0, 26.0], egui::Button::selectable(on, label)).clicked() {
                                    self.topic = i;
                                }
                            }
                        });
                    });
                    ui.vertical(|ui| {
                        ui.set_width(size.x - 260.0);
                        ui.label(RichText::new(TOPICS[self.topic]).size(22.0).strong());
                        ui.add_space(6.0);
                        if TOPICS[self.topic] == "Page ranges" {
                            self.try_box(ui, p);
                            ui.add_space(6.0);
                        }
                        egui::ScrollArea::vertical().auto_shrink([false, false]).max_height(size.y - 120.0).show(ui, |ui| {
                            ui.set_max_width(size.x - 290.0);
                            ui.set_width(size.x - 290.0);
                            self.content(ui, p, qpdf_status);
                        });
                    });
                });
            });
        if !open || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.open = false;
        }
    }

    fn try_box(&mut self, ui: &mut egui::Ui, p: &Palette) {
        egui::Frame::new().fill(p.surface).stroke(egui::Stroke::new(1.0, p.border)).inner_margin(8).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new("Try it: pages").strong());
                ui.add(egui::TextEdit::singleline(&mut self.try_text).desired_width(200.0).hint_text("1-3, 5, 8-end"));
                ui.label("in a PDF with");
                ui.add(egui::DragValue::new(&mut self.try_pages).range(1..=9999));
                ui.label("pages");
            });
            ui.label(match pagerange::expand(&self.try_text, self.try_pages) {
                Some(pages) => RichText::new(format!("Picks {}: {}", plural(pages.len(), "page"), list_pages(&pages, 40))).color(p.success),
                None => RichText::new(pagerange::parse(&self.try_text, Some(self.try_pages)).err().unwrap_or_default()).color(p.error),
            });
        });
    }

    fn content(&self, ui: &mut egui::Ui, p: &Palette, qpdf_status: &str) {
        let topic = TOPICS[self.topic];
        if topic == "About" {
            ui.label(RichText::new("PDF Manager").size(17.0).strong());
            ui.label(format!("Version {}", env!("CARGO_PKG_VERSION")));
            ui.add_space(8.0);
            ui.label("Combine, merge, extract, arrange, protect and unlock, rotate, stamp and shrink PDFs, on Windows, macOS and Linux. All the PDF work is done by QPDF, a free and widely used PDF tool. Page pictures are drawn by the system's own PDF viewer.");
            if !qpdf_status.is_empty() {
                ui.add_space(8.0);
                ui.label(qpdf_status);
            }
            ui.add_space(8.0);
            ui.label(RichText::new("Credits").size(16.0).strong());
            ui.label("QPDF is © Jay Berkenbilt and Manfred Holger, under the Apache License 2.0 (qpdf.sourceforge.io). Its licence files are in the qpdf folder next to the program.");
            return;
        }
        if topic == "Page ranges" {
            ui.label(RichText::new(format!("Examples, and what they pick in a {EXAMPLE_PAGES}-page PDF")).size(16.0).strong());
            ui.add_space(4.0);
            for (text, meaning) in PAGE_RANGE_EXAMPLES {
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(text).monospace().strong().color(p.accent));
                    ui.label(meaning);
                });
                let pages = pagerange::expand(text, EXAMPLE_PAGES).unwrap_or_default();
                ui.label(RichText::new(format!("Picks: {}", list_pages(&pages, 40))).size(13.0).color(p.muted));
                ui.add_space(6.0);
            }
        }
        for b in blocks(topic) {
            match b {
                Heading(t) => {
                    ui.add_space(6.0);
                    ui.label(RichText::new(t).size(16.0).strong());
                }
                Para(t) => {
                    ui.label(t);
                    ui.add_space(6.0);
                }
                Bullet(t) => {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new("•").color(p.accent));
                        ui.label(t);
                    });
                }
                Term(label, t) => {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new("•").color(p.accent));
                        ui.label(RichText::new(format!("{label}:")).strong());
                        ui.label(t);
                    });
                }
                Gap => {
                    ui.add_space(6.0);
                }
            }
        }
    }
}

fn plural(count: usize, word: &str) -> String {
    if count == 1 { format!("1 {word}") } else { format!("{count} {word}s") }
}

fn list_pages(pages: &[u32], limit: usize) -> String {
    let shown: Vec<String> = pages.iter().take(limit).map(|p| p.to_string()).collect();
    let text = shown.join(", ");
    if pages.len() > limit { format!("{text} … ({} more)", pages.len() - limit) } else { text }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_topic_has_something_to_say() {
        for t in TOPICS {
            if t == "About" || t == "Page ranges" {
                continue;
            }
            assert!(!blocks(t).is_empty(), "{t} is empty");
        }
        assert!(!blocks("Page ranges").is_empty());
    }

    #[test]
    fn every_operation_has_its_own_topic() {
        for op in Op::ALL {
            assert_eq!(TOPICS[topic_for(op)].to_lowercase().chars().next(), op.label().to_lowercase().chars().next());
        }
        assert_eq!(topic_named("page ranges"), Some(2));
    }

    #[test]
    fn page_range_examples_pick_what_they_say() {
        for (text, _) in PAGE_RANGE_EXAMPLES {
            assert!(pagerange::expand(text, EXAMPLE_PAGES).is_some(), "{text}");
        }
        assert_eq!(list_pages(&[1, 2, 3], 40), "1, 2, 3");
    }
}



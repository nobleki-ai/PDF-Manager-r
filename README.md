# PDF Manager (Rust, for Windows, macOS and Linux)

A port of the Windows PDF Manager (in the folder above) to **Rust with egui**, so the same app runs on Windows, macOS (Apple silicon and Intel) and Linux (x86_64 and aarch64). Like the original, all the PDF work is done by [QPDF](https://qpdf.sourceforge.io/), which is called as a command-line program.

![Layout, light](docs/main-combine.png)

## Where this stands

**The layout and the operations are done.** Every operation runs through QPDF, the same way as in the Windows version:

- **Combine, Merge Pages, Extract Pages** (one PDF, one per page, or every N pages), **Arrange Pages**, **Encrypt / Decrypt**, **Rotate**, **Stamp & Background** (stamp, background or both), **Reduce Size** (four levels, with before / after sizes).
- The **Also** row: a password and/or a stamp and background on any result, added in the same QPDF run (including each piece of a split result).
- Several PDFs are worked on at once (one fewer than the processor cores, at most 8), results come out in list order, and if one fails the rest stop and nothing is saved. Nothing reaches the output folder until every new PDF has been read back.
- Locked PDFs and locked stamp / background PDFs ask for their password when you press the big button; existing files are only replaced after you confirm; **Cancel** stops QPDF and saves nothing; Open File / Open Folder show the result; Show details lists the QPDF commands (passwords hidden).
- The window itself: header and themes, the file list with drag and drop, the eight big buttons and each options page, the output section, and the page thumbnail window (select, drag to reorder, ✕, Move to Start / End, Start Over, size slider).
- 17 tests (`cargo test`) run each operation through the real QPDF on small generated PDFs and check which pages come out, plus the page-range rules.

**Still to do:**

1. Pictures of the window inside the Help topics (the Windows version has them), and a licence for the app's own code before publishing.
2. Checking the macOS and Linux packages, and the macOS page pictures, on real computers.

**Help and saved settings.** **Help** (the button, or **F1** for the topic about what you're doing) has 14 topics and the page-range **Try it** box. The app remembers the theme, the last folder PDFs were added from, Include subfolders and the QPDF you chose, in a small text file (`%APPDATA%\PdfManager\settings.txt` on Windows, `~/Library/Application Support/PdfManager/` on macOS, `~/.config/pdfmanager/` on Linux). Passwords are never saved. Double-click a locked PDF in the list to type its password. `--show-help[=topic]` opens Help at start (for pictures).

![Help](docs/help-page-ranges.png)

**Page pictures** (the Arrange Pages window) are drawn by what each system already has for free, on a background thread so the window stays responsive, and only for the pages on screen:

| System | Renderer |
|---|---|
| Windows | its built-in PDF renderer (Windows.Data.Pdf). Checked here. |
| macOS | PDFKit, through the `osascript` program every Mac has. Not run on a Mac yet. |
| Linux | poppler's `pdftoppm` (`sudo apt install poppler-utils`), or MuPDF's `mutool` as a fallback |

`pdftoppm` or `mutool` are also used as a fallback on Windows and macOS when installed. Locked PDFs are unlocked into a private temporary copy by QPDF first (never saved), and if no renderer can draw a page the card shows a placeholder and QPDF still saves the page.

## Running it

```
cargo run -- [files or folders…] [--tab=combine|merge|extract|arrange|encrypt|decrypt|rotate|stamp|compress]
             [--theme=light|dark|auto] [--show-pages] [--demo] [--screenshot picture.png]
```

- `--demo` fills the list with three sample entries, for pictures of the layout.
- `--show-pages` opens the page thumbnail window.
- `--screenshot picture.png` opens the window without taking focus (and behind other windows on Windows), draws about 120 frames, saves a picture and exits.

On Linux, install the usual windowing libraries first (for example `libxkbcommon-dev libwayland-dev libx11-dev libgtk-3-dev` on Debian/Ubuntu; GTK is used by the file pickers).

## QPDF on each system

The program looks for QPDF in this order: a `qpdf` folder next to the program (`qpdf/bin/qpdf`), `tools/qpdf/bin/qpdf` in the source folder, the Windows version's bundled copy, then your `PATH`.

`scripts/fetch-qpdf.sh` (macOS, Linux) and `scripts/fetch-qpdf.ps1` (Windows) download [QPDF 12.4.2](https://github.com/qpdf/qpdf/releases/tag/v12.4.2) for your computer, check its SHA-256 and unpack it to `tools/qpdf`:

| System | Download used |
|---|---|
| Windows, x86_64 | `qpdf-12.4.2-mingw64.zip` |
| Windows, ARM64 | `qpdf-12.4.2-msvc-arm64.zip` |
| macOS, Apple silicon | `qpdf-12.4.2-bin-macos-arm64.zip` |
| macOS, Intel | `qpdf-12.4.2-bin-macos-x86_64.zip` |
| Linux, x86_64 | `qpdf-12.4.2-bin-linux-x86_64.zip` |
| Linux, aarch64 | `qpdf-12.4.2-bin-linux-aarch64.zip` |

## Packages for every system

| System | Command | Result |
|---|---|---|
| Windows x86_64 / ARM64 | `scripts\package.ps1` | `dist\pdfmanager-windows-<arch>.zip` |
| macOS Apple silicon / Intel | `scripts/package.sh` | `dist/pdfmanager-macos-<arch>.tar.gz` |
| Linux x86_64 / aarch64 | `scripts/package.sh` | `dist/pdfmanager-linux-<arch>.tar.gz` |

Each holds the program and QPDF 12.4.2 (`qpdf/bin/qpdf`), so there is nothing else to install: unzip and run. Build each system's package on a matching computer. The Windows script was run here and its package checked (33 MB, bundled QPDF found and running). The macOS and Linux scripts could not be run on real machines yet; their download names and checksums come from the release page, and the zip layout was checked on the macOS arm64 file.

**GitHub Actions:** `.github/workflows/build.yml` builds, tests and packages all six targets (Windows, macOS and Linux, each on x86_64 and ARM) on every push and pull request, and attaches the packages to a GitHub release when you push a tag such as `v0.2.0`. Put this folder at the root of the repository, or move the workflow to the repository's `.github/workflows` and add a `working-directory` default. It hasn't run on GitHub yet.

## Building on Windows

Rust's usual Windows setup needs the Visual C++ build tools **and the Windows SDK**. If you have only the compiler half of Visual Studio, `link.exe` fails with `cannot open input file 'kernel32.lib'`. Either add the "Windows 11 SDK" component in the Visual Studio Installer, or use the GNU toolchain (`rustup toolchain install stable-x86_64-pc-windows-gnu`, then `cargo +stable-x86_64-pc-windows-gnu build`, or `scripts\package.ps1 -Toolchain stable-x86_64-pc-windows-gnu`). With TDM-GCC, whose gcc has no `libgcc_eh`, an empty `libgcc_eh.a` in a folder passed with `-L` is enough (set `CARGO_ENCODED_RUSTFLAGS` to `-L`, a 0x1f character, and that folder; the folder `.link-stubs` is ignored by git).

## Layout of the code

```
src/main.rs         startup options, window setup
src/app.rs          the main window: header, the three steps, the Also row, dialogs
src/app/runflow.rs  from the big button to the result: passwords, replace question, background run
src/pageview.rs     the page thumbnail window
src/help.rs         the Help window and its topics
src/settings.rs     what the app remembers between runs
src/render.rs       page pictures: Windows renderer, PDFKit, pdftoppm / mutool
src/model.rs        the PDFs in the list and each operation's options
src/planner.rs      what QPDF must be told, and the checks before it runs
src/runner.rs       runs the plan, several PDFs at once, saves only on success
src/pagerange.rs    page lists → QPDF ranges
src/qpdf.rs         finds and runs qpdf
src/theme.rs        light and dark looks
src/runner_tests.rs end-to-end tests through the real QPDF
scripts/            fetch-qpdf and package, for Windows (.ps1) and macOS / Linux (.sh)
.github/workflows/  build, test and package on GitHub
```

//! What the person has chosen: the PDFs in the list and the options of each operation.

use std::path::PathBuf;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Op {
    Combine,
    Merge,
    Extract,
    Arrange,
    Encrypt,
    Rotate,
    Stamp,
    Reduce,
}

impl Op {
    pub const ALL: [Op; 8] = [
        Op::Combine,
        Op::Merge,
        Op::Extract,
        Op::Arrange,
        Op::Encrypt,
        Op::Rotate,
        Op::Stamp,
        Op::Reduce,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Op::Combine => "Combine",
            Op::Merge => "Merge Pages",
            Op::Extract => "Extract Pages",
            Op::Arrange => "Arrange Pages",
            Op::Encrypt => "Encrypt / Decrypt",
            Op::Rotate => "Rotate",
            Op::Stamp => "Stamp & Background",
            Op::Reduce => "Reduce Size",
        }
    }

    pub fn icon(self) -> &'static str {
        match self {
            Op::Combine => "⧉",
            Op::Merge => "☑",
            Op::Extract => "✂",
            Op::Arrange => "▦",
            Op::Encrypt => "🔒",
            Op::Rotate => "⟳",
            Op::Stamp => "◈",
            Op::Reduce => "⇲",
        }
    }

    /// The word used by `--tab=`.
    pub fn slug(self) -> &'static str {
        match self {
            Op::Combine => "combine",
            Op::Merge => "merge",
            Op::Extract => "extract",
            Op::Arrange => "arrange",
            Op::Encrypt => "encrypt",
            Op::Rotate => "rotate",
            Op::Stamp => "stamp",
            Op::Reduce => "compress",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum FileState {
    Checking,
    Ready,
    NeedsPassword,
    Unreadable,
}

#[derive(Clone, Debug)]
pub struct PdfFile {
    pub path: PathBuf,
    pub pages: Option<u32>,
    pub size: u64,
    pub state: FileState,
    pub problem: String,
    /// Merge Pages: whether this PDF is used, and which of its pages.
    pub include: bool,
    pub pages_text: String,
    /// The password that opens this file. Kept in memory only, never saved.
    pub password: Option<String>,
    /// Whether the file has a password or limits (None until asked).
    pub encrypted: Option<bool>,
}

impl PdfFile {
    pub fn new(path: PathBuf) -> Self {
        let size = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
        PdfFile {
            path,
            pages: None,
            size,
            state: FileState::Checking,
            problem: String::new(),
            include: true,
            pages_text: "All".into(),
            password: None,
            encrypted: None,
        }
    }

    pub fn name(&self) -> String {
        self.path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default()
    }

    pub fn base_name(&self) -> String {
        self.path
            .file_stem()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default()
    }

    pub fn folder(&self) -> String {
        self.path
            .parent()
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_default()
    }

    pub fn status_text(&self) -> &'static str {
        match self.state {
            FileState::Checking => "Reading…",
            FileState::Ready => "Ready",
            FileState::NeedsPassword => "Needs password",
            FileState::Unreadable => "Can't be read",
        }
    }

    pub fn size_text(&self) -> String {
        size_text(self.size)
    }
}

pub fn size_text(bytes: u64) -> String {
    if bytes < 1024 {
        format!("{bytes} B")
    } else if bytes < 1024 * 1024 {
        format!("{:.0} KB", bytes as f64 / 1024.0)
    } else if bytes < 1024 * 1024 * 1024 {
        format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
    } else {
        format!("{:.2} GB", bytes as f64 / (1024.0 * 1024.0 * 1024.0))
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ExtractOutput {
    OnePdf,
    EachPage,
    EveryN,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum EncryptMode {
    Add,
    Remove,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum RotateAngle {
    Right,
    Left,
    Half,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum StampMode {
    StampOnly,
    BackgroundOnly,
    Both,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CompressLevel {
    Normal,
    Medium,
    High,
    Extreme,
}

/// A password and optional limits for new PDFs.
#[derive(Clone, Debug)]
pub struct Protection {
    pub open_password: String,
    pub confirm_password: String,
    pub permissions_password: String,
    pub allow_print: bool,
    pub allow_copy: bool,
    pub allow_edit: bool,
    pub show: bool,
}

impl Default for Protection {
    fn default() -> Self {
        Protection {
            open_password: String::new(),
            confirm_password: String::new(),
            permissions_password: String::new(),
            allow_print: true,
            allow_copy: true,
            allow_edit: true,
            show: false,
        }
    }
}

/// A stamp on top and/or a background behind the pages of new PDFs.
#[derive(Clone, Debug)]
pub struct Layers {
    pub mode: StampMode,
    pub stamp_file: String,
    pub stamp_page: u32,
    pub background_file: String,
    pub background_page: u32,
    pub pages: String,
}

impl Default for Layers {
    fn default() -> Self {
        Layers {
            mode: StampMode::StampOnly,
            stamp_file: String::new(),
            stamp_page: 1,
            background_file: String::new(),
            background_page: 1,
            pages: String::new(),
        }
    }
}

/// One page of one PDF in the list, as shown in the page thumbnail view.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct PageRef {
    /// Index of the file in the list.
    pub file: usize,
    /// Counting from 1.
    pub page: u32,
}



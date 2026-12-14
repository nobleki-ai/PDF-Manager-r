//! What the app remembers between runs: the theme, the last folder PDFs were added from,
//! whether to look in subfolders, and which QPDF to use. A plain `key=value` text file in the
//! system's usual place for an app's settings. Passwords are never saved.

use crate::theme::ThemeChoice;
use std::path::PathBuf;

#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    pub theme: ThemeChoice,
    pub last_input_folder: Option<PathBuf>,
    pub include_subfolders: bool,
    pub qpdf_path: Option<PathBuf>,
    /// Window zoom in percent (100, 120, 130 …).
    pub zoom: u32,
}

/// The zoom levels offered next to the theme.
pub const ZOOMS: [u32; 4] = [100, 120, 130, 150];

impl Default for Settings {
    fn default() -> Self {
        Settings { theme: ThemeChoice::Auto, last_input_folder: None, include_subfolders: false, qpdf_path: None, zoom: 100 }
    }
}

/// Where the settings file lives.
pub fn settings_file() -> Option<PathBuf> {
    #[cfg(windows)]
    let base = std::env::var_os("APPDATA").map(PathBuf::from)?.join("PdfManager");
    #[cfg(target_os = "macos")]
    let base = PathBuf::from(std::env::var_os("HOME")?).join("Library").join("Application Support").join("PdfManager");
    #[cfg(all(unix, not(target_os = "macos")))]
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))?
        .join("pdfmanager");
    Some(base.join("settings.txt"))
}

impl Settings {
    pub fn parse(text: &str) -> Settings {
        let mut s = Settings::default();
        for line in text.lines() {
            let Some((key, value)) = line.split_once('=') else { continue };
            let value = value.trim();
            match key.trim() {
                "theme" => s.theme = ThemeChoice::parse(value),
                "last_input_folder" if !value.is_empty() => s.last_input_folder = Some(PathBuf::from(value)),
                "include_subfolders" => s.include_subfolders = value == "true",
                "qpdf_path" if !value.is_empty() => s.qpdf_path = Some(PathBuf::from(value)),
                "zoom" => s.zoom = value.parse().ok().filter(|z| ZOOMS.contains(z)).unwrap_or(100),
                _ => {}
            }
        }
        s
    }

    pub fn to_text(&self) -> String {
        let theme = match self.theme {
            ThemeChoice::Light => "light",
            ThemeChoice::Dark => "dark",
            ThemeChoice::Auto => "auto",
        };
        format!(
            "theme={theme}\nlast_input_folder={}\ninclude_subfolders={}\nqpdf_path={}\nzoom={}\n",
            self.last_input_folder.as_ref().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default(),
            self.include_subfolders,
            self.qpdf_path.as_ref().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default(),
            self.zoom,
        )
    }

    pub fn load() -> Settings {
        settings_file().and_then(|f| std::fs::read_to_string(f).ok()).map(|t| Settings::parse(&t)).unwrap_or_default()
    }

    /// Saves quietly: a settings file that can't be written is not worth interrupting anyone for.
    pub fn save(&self) {
        if let Some(file) = settings_file() {
            if let Some(dir) = file.parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            let _ = std::fs::write(file, self.to_text());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_survive_a_round_trip() {
        let s = Settings {
            theme: ThemeChoice::Dark,
            last_input_folder: Some(PathBuf::from("/some/folder with spaces")),
            include_subfolders: true,
            qpdf_path: Some(PathBuf::from("/opt/qpdf/bin/qpdf")),
            zoom: 130,
        };
        assert_eq!(Settings::parse(&s.to_text()), s);
        assert_eq!(Settings::parse(""), Settings::default());
        assert_eq!(Settings::parse("theme=nonsense\nbroken line").theme, ThemeChoice::Auto);
    }
}

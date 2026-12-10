//! Light and dark looks, matching the Windows version.

use eframe::egui::{self, Color32, CornerRadius, Stroke};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ThemeChoice {
    Light,
    Dark,
    Auto,
}

impl ThemeChoice {
    pub fn parse(text: &str) -> ThemeChoice {
        match text.to_ascii_lowercase().as_str() {
            "light" => ThemeChoice::Light,
            "dark" => ThemeChoice::Dark,
            _ => ThemeChoice::Auto,
        }
    }
}

#[derive(Clone, Copy)]
pub struct Palette {
    pub dark: bool,
    pub back: Color32,
    pub surface: Color32,
    pub border: Color32,
    pub text: Color32,
    pub muted: Color32,
    pub accent: Color32,
    pub accent_text: Color32,
    pub accent_soft: Color32,
    pub button: Color32,
    pub button_hover: Color32,
    pub input: Color32,
    pub header: Color32,
    pub selection: Color32,
    pub error: Color32,
    pub success: Color32,
    pub warning_back: Color32,
}

impl Palette {
    pub fn light() -> Palette {
        Palette {
            dark: false,
            back: Color32::from_rgb(243, 245, 249),
            surface: Color32::WHITE,
            border: Color32::from_rgb(200, 205, 214),
            text: Color32::from_rgb(28, 32, 40),
            muted: Color32::from_rgb(100, 108, 122),
            accent: Color32::from_rgb(15, 95, 184),
            accent_text: Color32::WHITE,
            accent_soft: Color32::from_rgb(213, 230, 250),
            button: Color32::from_rgb(250, 251, 253),
            button_hover: Color32::from_rgb(233, 238, 246),
            input: Color32::WHITE,
            header: Color32::from_rgb(238, 241, 246),
            selection: Color32::from_rgb(208, 226, 248),
            error: Color32::from_rgb(190, 40, 40),
            success: Color32::from_rgb(24, 128, 56),
            warning_back: Color32::from_rgb(255, 244, 214),
        }
    }

    pub fn dark() -> Palette {
        Palette {
            dark: true,
            back: Color32::from_rgb(30, 32, 38),
            surface: Color32::from_rgb(38, 41, 48),
            border: Color32::from_rgb(70, 75, 86),
            text: Color32::from_rgb(232, 235, 241),
            muted: Color32::from_rgb(146, 153, 168),
            accent: Color32::from_rgb(47, 128, 224),
            accent_text: Color32::WHITE,
            accent_soft: Color32::from_rgb(34, 62, 100),
            button: Color32::from_rgb(48, 52, 61),
            button_hover: Color32::from_rgb(60, 65, 77),
            input: Color32::from_rgb(28, 30, 35),
            header: Color32::from_rgb(45, 49, 57),
            selection: Color32::from_rgb(38, 70, 112),
            error: Color32::from_rgb(255, 128, 120),
            success: Color32::from_rgb(110, 205, 140),
            warning_back: Color32::from_rgb(76, 62, 24),
        }
    }

    pub fn resolve(choice: ThemeChoice, system_dark: Option<bool>) -> Palette {
        let dark = match choice {
            ThemeChoice::Dark => true,
            ThemeChoice::Light => false,
            ThemeChoice::Auto => system_dark.unwrap_or(false),
        };
        if dark {
            Palette::dark()
        } else {
            Palette::light()
        }
    }
}

pub fn apply(ctx: &egui::Context, p: &Palette) {
    let mut visuals = if p.dark { egui::Visuals::dark() } else { egui::Visuals::light() };
    visuals.panel_fill = p.back;
    visuals.window_fill = p.surface;
    visuals.extreme_bg_color = p.input;
    visuals.faint_bg_color = p.header;
    visuals.override_text_color = Some(p.text);
    visuals.hyperlink_color = p.accent;
    visuals.selection.bg_fill = p.selection;
    visuals.selection.stroke = Stroke::new(1.0, p.accent);
    visuals.window_stroke = Stroke::new(1.0, p.border);
    let radius = CornerRadius::same(4);
    for w in [
        &mut visuals.widgets.noninteractive,
        &mut visuals.widgets.inactive,
        &mut visuals.widgets.hovered,
        &mut visuals.widgets.active,
        &mut visuals.widgets.open,
    ] {
        w.corner_radius = radius;
    }
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, p.border);
    visuals.widgets.inactive.bg_fill = p.button;
    visuals.widgets.inactive.weak_bg_fill = p.button;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0, p.border);
    visuals.widgets.hovered.bg_fill = p.button_hover;
    visuals.widgets.hovered.weak_bg_fill = p.button_hover;
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0, p.accent);
    visuals.widgets.active.bg_fill = p.accent_soft;
    visuals.widgets.active.weak_bg_fill = p.accent_soft;
    ctx.set_visuals(visuals);

    ctx.global_style_mut(|style| {
        style.spacing.item_spacing = egui::vec2(8.0, 6.0);
        style.spacing.button_padding = egui::vec2(12.0, 7.0);
        style.spacing.interact_size.y = 28.0;
        style.text_styles.insert(egui::TextStyle::Body, egui::FontId::proportional(14.5));
        style.text_styles.insert(egui::TextStyle::Button, egui::FontId::proportional(14.5));
        style.text_styles.insert(egui::TextStyle::Small, egui::FontId::proportional(12.5));
        style.text_styles.insert(egui::TextStyle::Heading, egui::FontId::proportional(20.0));
    });
}

//! Theme: resolves tokens into egui styles. The palette is passed explicitly; there is no global theme state.

pub mod fonts;
pub mod tokens;

use egui::{Color32, CornerRadius, Stroke, Theme, Visuals};
pub use tokens::Palette;
use tokens::{radius, size, space, text};

/// User preference for the color theme.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ThemeMode {
    #[default]
    System,
    Light,
    Dark,
}

impl ThemeMode {
    /// "light", "dark" or anything else (system). Lets `PLANNER_THEME` force a theme.
    pub fn parse(value: &str) -> Self {
        match value.trim().to_lowercase().as_str() {
            "light" => ThemeMode::Light,
            "dark" => ThemeMode::Dark,
            _ => ThemeMode::System,
        }
    }

    /// The name kept in the settings file.
    pub fn name(self) -> &'static str {
        match self {
            ThemeMode::System => "system",
            ThemeMode::Light => "light",
            ThemeMode::Dark => "dark",
        }
    }

    pub fn preference(self) -> egui::ThemePreference {
        match self {
            ThemeMode::System => egui::ThemePreference::System,
            ThemeMode::Light => egui::ThemePreference::Light,
            ThemeMode::Dark => egui::ThemePreference::Dark,
        }
    }
}

/// The palette for the theme egui currently resolves to.
pub fn resolve(ctx: &egui::Context) -> &'static Palette {
    Palette::for_dark(ctx.theme() == Theme::Dark)
}

pub fn apply_mode(ctx: &egui::Context, mode: ThemeMode) {
    ctx.set_theme(mode.preference());
}

/// Installs fonts, text styles and both visuals. Call once at startup.
pub fn install(ctx: &egui::Context) {
    ctx.set_fonts(fonts::definitions());
    ctx.set_visuals_of(Theme::Light, visuals(&tokens::LIGHT));
    ctx.set_visuals_of(Theme::Dark, visuals(&tokens::DARK));
    ctx.all_styles_mut(|s| {
        use egui::{FontFamily::Proportional, FontId, TextStyle};
        s.spacing.item_spacing = egui::vec2(space::S, space::S);
        s.spacing.button_padding = egui::vec2(space::S, space::S);
        s.spacing.interact_size.y = size::CONTROL_HEIGHT;
        s.spacing.menu_margin = egui::Margin::same(space::S as i8);
        s.interaction.tooltip_delay = 0.2;
        #[cfg(debug_assertions)]
        {
            s.debug.show_unaligned = false;
        }
        s.text_styles
            .insert(TextStyle::Body, FontId::new(text::BODY, Proportional));
        s.text_styles
            .insert(TextStyle::Button, FontId::new(text::BODY, fonts::medium()));
        s.text_styles
            .insert(TextStyle::Small, FontId::new(text::SECONDARY, Proportional));
        s.text_styles
            .insert(TextStyle::Monospace, FontId::monospace(text::SECONDARY));
        s.text_styles
            .insert(TextStyle::Heading, FontId::new(text::TITLE, fonts::semibold()));
    });
}

fn visuals(p: &Palette) -> Visuals {
    let mut v = if p.dark { Visuals::dark() } else { Visuals::light() };
    let r = CornerRadius::same(radius::CONTROL);
    v.panel_fill = p.canvas;
    v.window_fill = p.surface;
    v.extreme_bg_color = p.surface;
    v.faint_bg_color = p.sunken;
    v.code_bg_color = p.sunken;
    v.hyperlink_color = p.accent;
    v.window_stroke = Stroke::new(1.0, p.hairline_strong);
    v.window_corner_radius = CornerRadius::same(radius::CARD);
    v.menu_corner_radius = CornerRadius::same(radius::CARD);
    v.popup_shadow = egui::Shadow {
        offset: [0, 4],
        blur: 16,
        spread: 0,
        color: Color32::from_black_alpha(if p.dark { 90 } else { 28 }),
    };
    v.window_shadow = v.popup_shadow;
    v.selection.bg_fill = p.accent_soft;
    v.selection.stroke = Stroke::new(size::FOCUS_RING, p.accent);
    v.override_text_color = Some(p.ink);
    let w = &mut v.widgets;
    w.noninteractive.bg_fill = p.surface;
    w.noninteractive.weak_bg_fill = p.surface;
    w.noninteractive.bg_stroke = Stroke::new(1.0, p.hairline);
    w.noninteractive.fg_stroke = Stroke::new(1.0, p.ink_2);
    w.noninteractive.corner_radius = r;
    for (wv, fill, stroke) in [
        (&mut w.inactive, p.surface, p.edge),
        (&mut w.hovered, p.sunken, p.edge),
        (&mut w.active, p.accent_soft, p.accent),
        (&mut w.open, p.sunken, p.edge),
    ] {
        wv.bg_fill = fill;
        wv.weak_bg_fill = fill;
        wv.bg_stroke = Stroke::new(1.0, stroke);
        wv.fg_stroke = Stroke::new(1.0, p.ink);
        wv.corner_radius = r;
        wv.expansion = 0.0;
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lin(c: u8) -> f64 {
        let s = f64::from(c) / 255.0;
        if s <= 0.039_28 {
            s / 12.92
        } else {
            ((s + 0.055) / 1.055).powf(2.4)
        }
    }

    fn lum(c: Color32) -> f64 {
        0.2126 * lin(c.r()) + 0.7152 * lin(c.g()) + 0.0722 * lin(c.b())
    }

    fn ratio(a: Color32, b: Color32) -> f64 {
        let (x, y) = (lum(a), lum(b));
        (x.max(y) + 0.05) / (x.min(y) + 0.05)
    }

    #[test]
    fn palettes_meet_wcag_aa() {
        for p in [&tokens::LIGHT, &tokens::DARK] {
            for (name, fg, bg) in p.text_pairs() {
                let r = ratio(fg, bg);
                assert!(
                    r >= 4.5,
                    "{} {name}: contrast {r:.2} < 4.5",
                    if p.dark { "dark" } else { "light" }
                );
            }
        }
    }

    /// WCAG 1.4.11: the edge of a field or a button is seen on every ground it stands on.
    #[test]
    fn control_edges_are_seen() {
        for p in [&tokens::LIGHT, &tokens::DARK] {
            for bg in [p.canvas, p.surface, p.sunken] {
                let r = ratio(p.edge, bg);
                assert!(
                    r >= 3.0,
                    "{}: edge contrast {r:.2} < 3",
                    if p.dark { "dark" } else { "light" }
                );
            }
        }
    }

    #[test]
    fn theme_mode_names() {
        assert_eq!(ThemeMode::parse("Dark"), ThemeMode::Dark);
        assert_eq!(ThemeMode::parse(" light "), ThemeMode::Light);
        assert_eq!(ThemeMode::parse("whatever"), ThemeMode::System);
    }

    #[test]
    fn contrast_math_matches_known_values() {
        assert!((ratio(Color32::BLACK, Color32::WHITE) - 21.0).abs() < 0.01);
        assert!((ratio(Color32::WHITE, Color32::WHITE) - 1.0).abs() < 0.001);
    }
}

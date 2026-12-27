//! Design tokens: the ONLY place where colors, radii, spacing and type sizes are defined.

use egui::Color32;
use planner_core::IdeaColor;

const fn hex(rgb: u32) -> Color32 {
    Color32::from_rgb((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8)
}

pub mod radius {
    /// Inputs and small controls.
    pub const CONTROL: u8 = 8;
    /// Rows and inner cards.
    pub const ROW: u8 = 12;
    /// Cards and dialogs.
    pub const CARD: u8 = 16;
    /// Tags and buttons.
    pub const PILL: u8 = 22;
}

/// The one spacing scale: 4, 8, 16, 24.
pub mod space {
    pub const XS: f32 = 4.0;
    pub const S: f32 = 8.0;
    pub const L: f32 = 16.0;
    pub const XL: f32 = 24.0;
}

pub mod size {
    pub const CONTROL_HEIGHT: f32 = 32.0;
    /// One day in the small calendar.
    pub const CALENDAR_CELL: f32 = 32.0;
    pub const FOCUS_RING: f32 = 2.0;
    pub const SIDEBAR: f32 = 236.0;
    pub const SIDEBAR_COMPACT: f32 = 56.0;
    /// Below this window width the sidebar shows icons only.
    pub const COMPACT_BELOW: f32 = 760.0;
    pub const HEADER_HEIGHT: f32 = 80.0;
    pub const MENU_WIDTH: f32 = 240.0;
    pub const SEARCH_WIDTH: f32 = 280.0;
    pub const SEARCH_WIDTH_COMPACT: f32 = 160.0;
    pub const NAV_ROW: f32 = 44.0;
    pub const TREE_ROW: f32 = 40.0;
    /// Between two lines of a note's list: the day on the left.
    pub const DAY_COLUMN: f32 = 76.0;
    /// One color in the row a theme chooses from.
    pub const SWATCH: f32 = 26.0;
    /// The one list row used by every screen.
    pub const ITEM_ROW: f32 = 52.0;
    pub const ICON: f32 = 18.0;
    /// The dot of an idea, as a radius.
    pub const DOT: f32 = 4.0;
    pub const CHECKBOX: f32 = 18.0;
    /// Tree indent per level (theme, subtheme, topic).
    /// Horizontal distance between tree levels, and the size of the round expand button.
    pub const TREE_STEP: f32 = 26.0;
    pub const TREE_BUTTON: f32 = 20.0;
    /// A theme on Azi: how tall its card is, and how narrow it may get.
    pub const THEME_CARD: f32 = 128.0;
    pub const THEME_CARD_MIN: f32 = 320.0;
    /// The day beside its tasks, and the width from which there is room for it there.
    pub const DAY_HEAD: f32 = 148.0;
    pub const DAY_BESIDE_FROM: f32 = 560.0;
    /// Below this width a task keeps its day under the title.
    pub const TASK_NARROW: f32 = 400.0;
    /// The tallest the list of labels gets before it scrolls.
    pub const LABEL_LIST: f32 = 256.0;
    pub const SETTINGS_WIDTH: f32 = 640.0;
    /// The widest a list of cards gets.
    pub const LIST_WIDTH: f32 = 820.0;
    pub const DIALOG_WIDTH: f32 = 380.0;
    pub const TOAST_WIDTH: f32 = 340.0;
    /// Below this width a side panel replaces the list instead of sitting beside it.
    pub const NARROW_BELOW: f32 = 900.0;
}

/// Four sizes on the screens: small (captions, pills, meta lines), body, the title of an open item, the page title.
/// The headings inside a note's own text stay below the title of the item they belong to.
pub mod text {
    pub const SECONDARY: f32 = 12.5;
    pub const BODY: f32 = 14.0;
    pub const TITLE: f32 = 22.0;
    pub const HEADING_1: f32 = 18.0;
    pub const HEADING_2: f32 = 16.0;
    pub const HEADING_3: f32 = 15.0;
    /// Page title (Fraunces).
    pub const SCREEN_TITLE: f32 = 32.0;
}

/// How long a toast stays, in seconds.
pub const TOAST_SECONDS: f64 = 6.0;

/// How often the app checks whether another program changed the database, in seconds.
pub const POLL_SECONDS: f64 = 1.0;

/// Laid over the screen while a dialog waits for an answer.
pub const SCRIM: Color32 = Color32::from_rgba_premultiplied(0, 0, 0, 80);

/// The label color of a theme: `ink` for text, dots and circles, `soft` for the ground behind it.
#[derive(Debug, Clone, Copy)]
pub struct Label {
    pub ink: Color32,
    pub soft: Color32,
}

const fn label(ink: u32, soft: u32) -> Label {
    Label {
        ink: hex(ink),
        soft: hex(soft),
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Palette {
    pub dark: bool,
    pub canvas: Color32,
    pub sidebar: Color32,
    pub surface: Color32,
    pub sunken: Color32,
    pub hairline: Color32,
    pub hairline_strong: Color32,
    /// The edge of a field or a button: 3:1 on the grounds it stands on.
    pub edge: Color32,
    pub ink: Color32,
    pub ink_2: Color32,
    pub muted: Color32,
    pub accent: Color32,
    pub accent_hover: Color32,
    pub on_accent: Color32,
    pub accent_soft: Color32,
    /// Behind the selected row or screen.
    pub selected: Color32,
    /// In the order of [`IdeaColor::ALL`].
    labels: [Label; 8],
    pub accent_ink: Color32,
    pub warn_ink: Color32,
}

impl Palette {
    pub fn for_dark(dark: bool) -> &'static Palette {
        if dark {
            &DARK
        } else {
            &LIGHT
        }
    }

    pub fn label(&self, color: IdeaColor) -> Label {
        let n = IdeaColor::ALL.iter().position(|c| *c == color).unwrap_or(0);
        self.labels[n]
    }

    /// All (name, foreground, background) pairs that carry readable text; used by the contrast test.
    #[cfg(test)]
    pub fn text_pairs(&self) -> Vec<(String, Color32, Color32)> {
        let mut v = vec![];
        for (bn, bg) in [
            ("canvas", self.canvas),
            ("surface", self.surface),
            ("sunken", self.sunken),
            ("sidebar", self.sidebar),
        ] {
            for (fname, fg) in [
                ("ink", self.ink),
                ("ink_2", self.ink_2),
                ("muted", self.muted),
                ("accent_ink", self.accent_ink),
                ("warn_ink", self.warn_ink),
            ] {
                v.push((format!("{fname}/{bn}"), fg, bg));
            }
        }
        for (n, l) in self.labels.iter().enumerate() {
            for (bn, bg) in [
                ("surface", self.surface),
                ("canvas", self.canvas),
                ("selected", self.selected),
            ] {
                v.push((format!("label {n}/{bn}"), l.ink, bg));
            }
            v.push((format!("label {n}/soft"), l.ink, l.soft));
            v.push((format!("canvas/label {n}"), self.canvas, l.ink));
            v.push((format!("ink/label {n} soft"), self.ink, l.soft));
            v.push((format!("muted/label {n} soft"), self.muted, l.soft));
            v.push((format!("ink_2/label {n} soft"), self.ink_2, l.soft));
            v.push((format!("warn_ink/label {n} soft"), self.warn_ink, l.soft));
        }
        v.push(("canvas/ink".into(), self.canvas, self.ink));
        v.push(("ink/selected".into(), self.ink, self.selected));
        v.push(("muted/selected".into(), self.muted, self.selected));
        v.push(("warn_ink/selected".into(), self.warn_ink, self.selected));
        v.push(("on_accent/accent".into(), self.on_accent, self.accent));
        v.push(("on_accent/accent_hover".into(), self.on_accent, self.accent_hover));
        v.push(("accent_ink/accent_soft".into(), self.accent_ink, self.accent_soft));
        v.push(("ink/accent_soft".into(), self.ink, self.accent_soft));
        v.push(("ink_2/accent_soft".into(), self.ink_2, self.accent_soft));
        v.push(("muted/accent_soft".into(), self.muted, self.accent_soft));
        v.push(("warn_ink/accent_soft".into(), self.warn_ink, self.accent_soft));
        v.push(("accent/surface".into(), self.accent, self.surface));
        v.push(("accent_ink/sidebar".into(), self.accent_ink, self.sidebar));
        v
    }
}

pub static LIGHT: Palette = Palette {
    dark: false,
    canvas: hex(0xf4f1ea),
    sidebar: hex(0xece8dc),
    surface: hex(0xfbf9f4),
    sunken: hex(0xece8dc),
    hairline: hex(0xddd7c7),
    hairline_strong: hex(0xc4bca6),
    edge: hex(0x857e69),
    ink: hex(0x2b3328),
    ink_2: hex(0x3f4a3c),
    muted: hex(0x5c6659),
    accent: hex(0x4a7556),
    accent_hover: hex(0x3d6247),
    on_accent: hex(0xffffff),
    accent_soft: hex(0xdde9da),
    selected: hex(0xe4dfd1),
    labels: [
        label(0x664e0c, 0xf3e8c4),
        label(0x8c3820, 0xf8e0d6),
        label(0x20548a, 0xdce8f6),
        label(0x553d96, 0xe9e2f7),
        label(0x175a4d, 0xd6ece6),
        label(0x8a2f5f, 0xf7dfea),
        label(0x2f5a3c, 0xdde9da),
        label(0x4c5449, 0xe6e2d8),
    ],
    accent_ink: hex(0x2f5a3c),
    warn_ink: hex(0x8a4a26),
};

pub static DARK: Palette = Palette {
    dark: true,
    canvas: hex(0x151412),
    sidebar: hex(0x1c1b19),
    surface: hex(0x262422),
    sunken: hex(0x1c1b19),
    hairline: hex(0x383531),
    hairline_strong: hex(0x4d4943),
    edge: hex(0x7d776d),
    ink: hex(0xece9e2),
    ink_2: hex(0xcfcbc3),
    muted: hex(0xaba79d),
    accent: hex(0x8dbb9a),
    accent_hover: hex(0xa5cdb0),
    on_accent: hex(0x14201a),
    accent_soft: hex(0x2a3a2f),
    selected: hex(0x34312d),
    labels: [
        label(0xe8c765, 0x38311b),
        label(0xf29b82, 0x3d2822),
        label(0x86b8f3, 0x212f40),
        label(0xbda6f5, 0x2f2941),
        label(0x72cdbb, 0x1d3531),
        label(0xee9cc4, 0x3c2632),
        label(0xa5cdb0, 0x2a3a2f),
        label(0xcfcbc3, 0x3a3733),
    ],
    accent_ink: hex(0xb7d8c0),
    warn_ink: hex(0xe6b08a),
};

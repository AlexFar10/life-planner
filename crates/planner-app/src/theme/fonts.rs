//! Bundled fonts: Inter (UI), JetBrains Mono (numbers/code), DejaVu (wide-coverage fallback).

use egui::epaint::text::{FontTweak, VariationCoords};
use egui::{FontData, FontDefinitions, FontFamily};
use std::sync::Arc;

const INTER_REGULAR: &[u8] = include_bytes!("../../../../assets/fonts/Inter-Regular.ttf");
const INTER_MEDIUM: &[u8] = include_bytes!("../../../../assets/fonts/Inter-Medium.ttf");
const INTER_SEMIBOLD: &[u8] = include_bytes!("../../../../assets/fonts/Inter-SemiBold.ttf");
const JETBRAINS_MONO: &[u8] = include_bytes!("../../../../assets/fonts/JetBrainsMono-Regular.ttf");
const FRAUNCES: &[u8] = include_bytes!("../../../../assets/fonts/Fraunces.ttf");
const DEJAVU_SANS: &[u8] = include_bytes!("../../../../assets/fonts/DejaVuSans.ttf");
const DEJAVU_MONO: &[u8] = include_bytes!("../../../../assets/fonts/DejaVuSansMono.ttf");

/// Weight and optical size of the display font (Fraunces axes).
const DISPLAY_WEIGHT: f32 = 500.0;
const DISPLAY_OPTICAL_SIZE: f32 = 48.0;

pub fn medium() -> FontFamily {
    FontFamily::Name("Medium".into())
}

/// The font of page titles and of the title of the open note, trip or idea.
pub fn display() -> FontFamily {
    FontFamily::Name("Display".into())
}

pub fn semibold() -> FontFamily {
    FontFamily::Name("SemiBold".into())
}

pub fn definitions() -> FontDefinitions {
    let mut fonts = FontDefinitions::default();
    for (name, data) in [
        ("Inter", INTER_REGULAR),
        ("InterMedium", INTER_MEDIUM),
        ("InterSemiBold", INTER_SEMIBOLD),
        ("Fraunces", FRAUNCES),
        ("JetBrainsMono", JETBRAINS_MONO),
        ("DejaVuSans", DEJAVU_SANS),
        ("DejaVuSansMono", DEJAVU_MONO),
    ] {
        fonts
            .font_data
            .insert(name.into(), Arc::new(FontData::from_static(data)));
    }
    // Fraunces is a variable font whose default instance is the heaviest (wght 900, opsz 9). Titles look
    // lighter at a medium weight and the optical size meant for large text.
    fonts.font_data.insert(
        "Fraunces".into(),
        Arc::new(FontData::from_static(FRAUNCES).tweak(FontTweak {
            coords: VariationCoords::new([(b"wght", DISPLAY_WEIGHT), (b"opsz", DISPLAY_OPTICAL_SIZE)]),
            ..Default::default()
        })),
    );
    let list = |head: &[&str]| -> Vec<String> { head.iter().map(|s| s.to_string()).collect() };
    fonts
        .families
        .insert(FontFamily::Proportional, list(&["Inter", "DejaVuSans"]));
    fonts
        .families
        .insert(FontFamily::Monospace, list(&["JetBrainsMono", "DejaVuSansMono"]));
    fonts.families.insert(medium(), list(&["InterMedium", "DejaVuSans"]));
    fonts
        .families
        .insert(display(), list(&["Fraunces", "InterSemiBold", "DejaVuSans"]));
    fonts
        .families
        .insert(semibold(), list(&["InterSemiBold", "DejaVuSans"]));
    fonts
}

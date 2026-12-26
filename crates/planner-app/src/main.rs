// No console window on Windows in release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod actions;
mod app;
mod archive_view;
mod backup;
mod buf;
mod catalog;
mod datepicker;
mod dates;
mod export;
mod i18n;
mod icons;
mod ideas_view;
mod markdown;
mod md_render;
mod notes_view;
mod report_view;
mod settings;
mod settings_view;
mod storage;
mod tasks_view;
mod theme;
mod today_view;
mod trips_view;
mod update;
mod widgets;

#[cfg(test)]
mod sample;
#[cfg(test)]
mod snapshots;

use app::PlannerApp;
use theme::ThemeMode;

fn window_icon() -> egui::IconData {
    let img = image::load_from_memory_with_format(
        include_bytes!("../../../assets/icons/icon.png"),
        image::ImageFormat::Png,
    )
    .map(|i| i.to_rgba8())
    .unwrap_or_else(|_| image::RgbaImage::new(1, 1));
    egui::IconData {
        width: img.width(),
        height: img.height(),
        rgba: img.into_raw(),
    }
}

fn main() -> eframe::Result {
    let args = match storage::Args::parse(std::env::args().skip(1), std::env::var("PLANNER_DB").ok()) {
        Ok(args) => args,
        Err(message) => {
            eprintln!("{message}");
            std::process::exit(2);
        }
    };
    if args.help {
        println!("{}", i18n::tr("cli.help"));
        return Ok(());
    }
    let today = chrono::Local::now().date_naive();
    let (engine, db_path) = match storage::open(&args, today) {
        Ok(opened) => opened,
        Err(message) => {
            eprintln!("{message}");
            std::process::exit(1);
        }
    };
    let settings_path = settings::path_for(&db_path);
    // The saved theme, unless PLANNER_THEME forces one.
    let forced = std::env::var("PLANNER_THEME").unwrap_or_default();
    let saved = settings_path.as_deref().map(settings::load);
    i18n::set_lang(saved.as_ref().and_then(|s| s.lang).unwrap_or_else(i18n::system_lang));
    let mode = if forced.trim().is_empty() {
        saved.as_ref().and_then(|s| s.theme).unwrap_or_default()
    } else {
        ThemeMode::parse(&forced)
    };
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(i18n::tr("app.name"))
            .with_inner_size([1200.0, 800.0])
            .with_min_inner_size([560.0, 480.0])
            .with_icon(window_icon()),
        ..Default::default()
    };
    eframe::run_native(
        i18n::tr("app.name"),
        options,
        Box::new(move |cc| {
            Ok(Box::new(
                PlannerApp::build(&cc.egui_ctx, engine, None, mode).with_files(db_path, settings_path, saved),
            ))
        }),
    )
}

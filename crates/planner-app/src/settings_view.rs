//! The "Setări" page: the look, the language, updates, where the data is, the assistant's server.

use egui::{RichText, Ui};

use crate::app::{open_with_system, PlannerApp};
use crate::i18n::{tr, trf, Lang};
use crate::theme::tokens::{size, space, text};
use crate::theme::{Palette, ThemeMode};
use crate::update::{Problem, State, Version, PROJECT_URL};
use crate::widgets::{self, ButtonKind};

impl PlannerApp {
    pub(crate) fn settings_page(&mut self, ui: &mut Ui, p: &Palette) {
        egui::ScrollArea::vertical()
            .id_salt("settings")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.set_max_width(size::SETTINGS_WIDTH.min(ui.available_width()));
                ui.spacing_mut().item_spacing.y = space::L;
                self.look(ui, p);
                self.updates(ui, p);
                self.data(ui, p);
                assistant(ui, p);
                about(ui, p);
            });
    }

    fn look(&mut self, ui: &mut Ui, p: &Palette) {
        section(ui, p, tr("settings.look"), |ui| {
            let modes = [ThemeMode::System, ThemeMode::Light, ThemeMode::Dark];
            let labels = [tr("theme.system"), tr("theme.light"), tr("theme.dark")];
            let current = modes.iter().position(|m| *m == self.theme_mode).unwrap_or(0);
            let picked = line(ui, p, tr("theme.label"), |ui| {
                widgets::segmented(ui, p, &labels, current)
            });
            if let Some(n) = picked {
                let ctx = ui.ctx().clone();
                self.set_theme_mode(&ctx, modes[n]);
            }
            let langs = [Lang::Ro, Lang::En];
            let labels = [tr("lang.ro"), tr("lang.en")];
            let current = langs.iter().position(|l| *l == self.lang).unwrap_or(0);
            let picked = line(ui, p, tr("settings.language"), |ui| {
                widgets::segmented(ui, p, &labels, current)
            });
            if let Some(n) = picked {
                self.set_language(langs[n]);
            }
        });
    }

    fn updates(&mut self, ui: &mut Ui, p: &Palette) {
        section(ui, p, tr("update.title"), |ui| {
            let version = trf("update.version", &[("version", &Version::current().to_string())]);
            let state = self.updater.state().clone();
            let busy = self.updater.busy();
            let can_install = self.updater.can_install();
            let ctx = ui.ctx().clone();
            line(ui, p, &version, |ui| {
                ui.add_enabled_ui(!busy, |ui| match &state {
                    State::Available(_) if can_install => {
                        if widgets::button(ui, p, ButtonKind::Primary, None, tr("update.install")).clicked() {
                            self.updater.install(&ctx);
                        }
                    }
                    State::Available(_) => {
                        if widgets::button(ui, p, ButtonKind::Primary, None, tr("update.page")).clicked() {
                            open_page(ui, "/releases/latest");
                        }
                    }
                    _ => {
                        if widgets::button(ui, p, ButtonKind::Secondary, None, tr("update.check")).clicked() {
                            self.look_for_update(&ctx);
                        }
                    }
                });
            });
            let (said, wrong) = match &state {
                State::Idle => (String::new(), false),
                State::Checking => (tr("update.checking").to_string(), false),
                State::UpToDate => (tr("update.none").to_string(), false),
                State::Available(r) => (trf("update.available", &[("version", &r.version.to_string())]), false),
                State::Downloading(n) => (trf("update.downloading", &[("n", &n.to_string())]), false),
                State::Installing | State::Installed => (tr("update.installing").to_string(), false),
                State::Failed(Problem::Offline) => (tr("update.offline").to_string(), true),
                State::Failed(Problem::Damaged) => (tr("update.damaged").to_string(), true),
                State::Failed(Problem::NotInstalled) => (tr("update.not_installed").to_string(), true),
            };
            if !said.is_empty() {
                let color = if wrong { p.warn_ink } else { p.ink_2 };
                ui.label(RichText::new(said).size(text::BODY).color(color));
            }
            let on = self.check_updates;
            if widgets::check_box(ui, p, on, tr("update.daily"), false).clicked() {
                self.set_check_updates(!on);
            }
            widgets::caption(ui, p, tr("update.privacy"));
        });
    }

    fn data(&mut self, ui: &mut Ui, p: &Palette) {
        let Some(db) = self.db_path.clone() else { return };
        section(ui, p, tr("settings.data"), |ui| {
            ui.label(RichText::new(db.display().to_string()).size(text::BODY).color(p.ink_2));
            widgets::caption(ui, p, tr("settings.data_note"));
            if let Some(folder) = db.parent() {
                if widgets::button(ui, p, ButtonKind::Secondary, None, tr("settings.open_folder")).clicked() {
                    open_with_system(&folder.display().to_string());
                }
            }
        });
    }
}

/// The assistant's server beside the app, with its path to copy. Nothing when it is not there.
fn assistant(ui: &mut Ui, p: &Palette) {
    let name = if cfg!(windows) {
        "planner-mcp.exe"
    } else {
        "planner-mcp"
    };
    let beside = std::env::current_exe().ok().map(|exe| exe.with_file_name(name));
    let Some(server) = beside.filter(|s| s.is_file()) else {
        return;
    };
    section(ui, p, tr("settings.assistant"), |ui| {
        widgets::caption(ui, p, tr("settings.assistant_note"));
        let path = server.display().to_string();
        ui.label(RichText::new(&path).size(text::BODY).color(p.ink_2));
        if widgets::button(ui, p, ButtonKind::Secondary, None, tr("settings.copy_path")).clicked() {
            ui.ctx().copy_text(path);
        }
    });
}

fn about(ui: &mut Ui, p: &Palette) {
    section(ui, p, tr("settings.about"), |ui| {
        widgets::caption(ui, p, tr("settings.about_note"));
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = space::S;
            for (label, page) in [
                (tr("settings.project"), ""),
                (tr("settings.news"), "/releases"),
                (tr("settings.report"), "/issues/new/choose"),
            ] {
                if widgets::button(ui, p, ButtonKind::Secondary, None, label).clicked() {
                    open_page(ui, page);
                }
            }
        });
    });
}

/// Opens a page of the project in the browser.
fn open_page(ui: &Ui, page: &str) {
    ui.ctx()
        .open_url(egui::OpenUrl::new_tab(format!("{PROJECT_URL}{page}")));
}

fn section(ui: &mut Ui, p: &Palette, title: &str, add: impl FnOnce(&mut Ui)) {
    widgets::card(ui, p, |ui| {
        ui.set_width(ui.available_width());
        ui.spacing_mut().item_spacing.y = space::S;
        widgets::section_title(ui, p, title);
        add(ui);
    });
}

/// A name on the left and what can be chosen on the right.
fn line<R>(ui: &mut Ui, p: &Palette, name: &str, add: impl FnOnce(&mut Ui) -> R) -> R {
    ui.horizontal(|ui| {
        ui.set_min_height(size::CONTROL_HEIGHT);
        ui.label(RichText::new(name).size(text::BODY).color(p.ink));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), add)
            .inner
    })
    .inner
}

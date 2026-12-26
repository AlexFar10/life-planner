//! The activity report: the optional report category of a task, note or trip, and the window
//! "Activități pe perioadă" that lists what was done in a period, ready to copy or export.

use chrono::{Datelike, NaiveDate};
use egui::{Context, Ui};
use planner_core::{Activity, ActivityKind, ReportCategory};

use crate::actions::Action;
use crate::buf::Buf;
use crate::dates;
use crate::i18n::{tr, trf};
use crate::theme::tokens::{size, space};
use crate::theme::Palette;
use crate::widgets::{self, ButtonKind};

pub fn category_label(category: ReportCategory) -> &'static str {
    match category {
        ReportCategory::Publication => tr("report.category.publication"),
        ReportCategory::Conference => tr("report.category.conference"),
        ReportCategory::SummerSchool => tr("report.category.summer_school"),
        ReportCategory::Research => tr("report.category.research"),
        ReportCategory::Teaching => tr("report.category.teaching"),
        ReportCategory::Supervision => tr("report.category.supervision"),
        ReportCategory::Committees => tr("report.category.committees"),
        ReportCategory::Organizing => tr("report.category.organizing"),
        ReportCategory::Outreach => tr("report.category.outreach"),
        ReportCategory::Mobility => tr("report.category.mobility"),
    }
}

/// A drop-down of the report categories plus "none". Returns the new value when it changed.
pub fn category_combo(
    ui: &mut Ui,
    p: &Palette,
    salt: impl std::hash::Hash + std::fmt::Debug,
    current: Option<ReportCategory>,
) -> Option<Option<ReportCategory>> {
    let mut changed = None;
    let shown = current.map_or(tr("report.none"), category_label);
    let resp = egui::ComboBox::from_id_salt(salt)
        .selected_text(egui::RichText::new(shown).color(p.ink))
        .width(180.0)
        .show_ui(ui, |ui| {
            if ui.selectable_label(current.is_none(), tr("report.none")).clicked() && current.is_some() {
                changed = Some(None);
            }
            for c in ReportCategory::ALL {
                if ui.selectable_label(current == Some(c), category_label(c)).clicked() && current != Some(c) {
                    changed = Some(Some(c));
                }
            }
        });
    resp.response
        .widget_info(|| egui::WidgetInfo::labeled(egui::Role::ComboBox, ui.is_enabled(), tr("report.field")));
    changed
}

/// The list as plain text: "Științifice" first, then "Restul", one line per activity, oldest first.
pub fn activities_text(list: &[Activity], from: NaiveDate, to: NaiveDate) -> String {
    let mut out = format!("{} – {}\n", from.format("%Y-%m-%d"), to.format("%Y-%m-%d"));
    for (heading, scientific) in [(tr("activities.scientific"), true), (tr("activities.other"), false)] {
        let rows: Vec<&Activity> = list
            .iter()
            .filter(|a| a.category.is_scientific() == scientific)
            .collect();
        if rows.is_empty() {
            continue;
        }
        out.push_str(&format!("\n{heading}\n"));
        for a in rows {
            out.push_str(&format!(
                "- {} · {}: {}\n",
                a.date.format("%Y-%m-%d"),
                category_label(a.category),
                a.title
            ));
        }
    }
    out
}

/// The window's state. The list is read by the app (one Engine call per period change), never while drawing.
pub struct ActivitiesWindow {
    pub open: bool,
    pub list: Vec<Activity>,
    pub period: (NaiveDate, NaiveDate),
    from_buf: Buf,
    to_buf: Buf,
}

impl Default for ActivitiesWindow {
    fn default() -> Self {
        let day = NaiveDate::from_ymd_opt(2000, 1, 1).expect("valid date");
        Self {
            open: false,
            list: Vec::new(),
            period: (day, day),
            from_buf: Buf::default(),
            to_buf: Buf::default(),
        }
    }
}

fn day(year: i32, month: u32, d: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(year, month, d).expect("valid date")
}

impl ActivitiesWindow {
    /// Opens on the current year.
    pub fn show(&mut self, today: NaiveDate) {
        self.open = true;
        self.set_period(day(today.year(), 1, 1), day(today.year(), 12, 31));
    }

    pub fn set_period(&mut self, from: NaiveDate, to: NaiveDate) {
        self.period = (from, to);
        self.from_buf.reset(&from.format("%Y-%m-%d").to_string());
        self.to_buf.reset(&to.format("%Y-%m-%d").to_string());
    }

    pub fn ui(&mut self, ctx: &Context, p: &Palette, today: NaiveDate, actions: &mut Vec<Action>) {
        if !self.open {
            return;
        }
        let mut open = true;
        let mut wanted: Option<(NaiveDate, NaiveDate)> = None;
        egui::Window::new(tr("activities.title"))
            .id(egui::Id::NULL.with("activities_window"))
            .collapsible(false)
            .resizable(true)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .default_width(size::DIALOG_WIDTH * 1.6)
            .open(&mut open)
            .show(ctx, |ui| {
                ui.spacing_mut().item_spacing.y = space::S;
                let year = today.year();
                ui.horizontal_wrapped(|ui| {
                    for (label, from, to) in [
                        (
                            trf("activities.year", &[("y", &year.to_string())]),
                            day(year, 1, 1),
                            day(year, 12, 31),
                        ),
                        (
                            trf("activities.year", &[("y", &(year - 1).to_string())]),
                            day(year - 1, 1, 1),
                            day(year - 1, 12, 31),
                        ),
                        (
                            trf("activities.first_half", &[("y", &year.to_string())]),
                            day(year, 1, 1),
                            day(year, 6, 30),
                        ),
                        (
                            trf("activities.second_half", &[("y", &year.to_string())]),
                            day(year, 7, 1),
                            day(year, 12, 31),
                        ),
                    ] {
                        if widgets::button(ui, p, ButtonKind::Secondary, None, &label).clicked() {
                            wanted = Some((from, to));
                        }
                    }
                });
                let (mut a_done, mut b_done) = (false, false);
                ui.columns(2, |cols| {
                    let a = crate::datepicker::labeled_date_field(
                        &mut cols[0],
                        p,
                        tr("activities.from"),
                        &mut self.from_buf,
                        today,
                    );
                    let b = crate::datepicker::labeled_date_field(
                        &mut cols[1],
                        p,
                        tr("activities.to"),
                        &mut self.to_buf,
                        today,
                    );
                    a_done = widgets::committed(&a);
                    b_done = widgets::committed(&b);
                });
                if a_done || b_done {
                    if let (Some(f), Some(t)) = (
                        dates::parse_iso(&self.from_buf.text),
                        dates::parse_iso(&self.to_buf.text),
                    ) {
                        if f <= t && (f, t) != self.period {
                            wanted = Some((f, t));
                        }
                    } else {
                        ui.label(egui::RichText::new(tr("tasks.due_invalid")).color(p.warn_ink));
                    }
                }
                ui.separator();
                if self.list.is_empty() {
                    widgets::caption(ui, p, tr("activities.none"));
                }
                egui::ScrollArea::vertical().max_height(360.0).show(ui, |ui| {
                    for (heading, scientific) in [(tr("activities.scientific"), true), (tr("activities.other"), false)]
                    {
                        let rows: Vec<&Activity> = self
                            .list
                            .iter()
                            .filter(|a| a.category.is_scientific() == scientific)
                            .collect();
                        if rows.is_empty() {
                            continue;
                        }
                        widgets::section_title(ui, p, heading);
                        for a in rows {
                            let kind = match a.kind {
                                ActivityKind::Task => tr("activities.kind_task"),
                                ActivityKind::Note => tr("activities.kind_note"),
                                ActivityKind::Trip => tr("activities.kind_trip"),
                            };
                            let line = format!(
                                "{} · {} · {}: {}",
                                a.date.format("%Y-%m-%d"),
                                category_label(a.category),
                                kind,
                                a.title
                            );
                            ui.label(egui::RichText::new(line).color(p.ink));
                        }
                    }
                });
                ui.separator();
                ui.horizontal(|ui| {
                    if widgets::button(ui, p, ButtonKind::Primary, None, tr("activities.copy")).clicked() {
                        ctx.copy_text(activities_text(&self.list, self.period.0, self.period.1));
                    }
                    if widgets::button(ui, p, ButtonKind::Secondary, None, tr("export.excel")).clicked() {
                        actions.push(Action::ExportXlsx(crate::export::ExportKind::Activities));
                    }
                });
            });
        if let Some((f, t)) = wanted {
            self.set_period(f, t);
            actions.push(Action::LoadActivities { from: f, to: t });
        }
        if !open {
            self.open = false;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn act(kind: ActivityKind, title: &str, category: ReportCategory, d: u32) -> Activity {
        Activity {
            kind,
            id: title.to_string(),
            title: title.to_string(),
            date: NaiveDate::from_ymd_opt(2026, 3, d).unwrap(),
            category,
        }
    }

    #[test]
    fn the_text_groups_scientific_first_and_skips_an_empty_group() {
        let list = vec![
            act(ActivityKind::Note, "Seminar", ReportCategory::Teaching, 2),
            act(ActivityKind::Trip, "Conferință", ReportCategory::Conference, 9),
        ];
        let text = activities_text(&list, list[0].date, list[1].date);
        let sci = text.find(tr("activities.scientific")).unwrap();
        let rest = text.find(tr("activities.other")).unwrap();
        assert!(sci < rest);
        assert!(text.contains("2026-03-09 · conferință: Conferință"));
        let only_other = activities_text(&list[..1], list[0].date, list[0].date);
        assert!(!only_other.contains(tr("activities.scientific")));
    }
}

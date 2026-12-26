//! The "Deplasări" screen: trips on the left; on the right the open trip with its dates, deadline,
//! costs (totals per currency, never converted) and a preparation checklist.

use std::collections::HashMap;

use chrono::NaiveDate;
use egui::{FontId, Ui, Vec2};
use planner_core::{format_amount, parse_amount, CurrencyTotal, Engine, Error, Trip, TripPatch};

use crate::actions::Action;
use crate::buf::Buf;
use crate::dates;
use crate::i18n::{tr, trf};
use crate::icons::Glyph;
use crate::theme::tokens::{radius, space, text};
use crate::theme::{fonts, Palette};
use crate::widgets::{self, ButtonKind, Tone};

pub struct TripsView {
    pub trips: Vec<Trip>,
    /// The search field in the header: keeps trips whose title contains it.
    pub query: String,
    totals: HashMap<String, Vec<CurrencyTotal>>,
    pub selected: Option<String>,
    title_buf: Buf,
    start_buf: Buf,
    end_buf: Buf,
    deadline_buf: Buf,
    label_buf: Buf,
    notes_buf: Buf,
    buffers_for: Option<String>,
    cost_label: String,
    cost_amount: String,
    cost_currency: String,
    prep_label: String,
    /// Edit mode: dates and title become fields, rows can be removed.
    pub editing: bool,
    adding_cost: bool,
    adding_prep: bool,
}

impl Default for TripsView {
    fn default() -> Self {
        Self::new()
    }
}

fn iso(d: Option<NaiveDate>) -> String {
    d.map(|d| d.format("%Y-%m-%d").to_string()).unwrap_or_default()
}

impl TripsView {
    pub fn new() -> Self {
        Self {
            trips: Vec::new(),
            totals: HashMap::new(),
            query: String::new(),
            selected: None,
            title_buf: Buf::default(),
            start_buf: Buf::default(),
            end_buf: Buf::default(),
            deadline_buf: Buf::default(),
            label_buf: Buf::default(),
            notes_buf: Buf::default(),
            buffers_for: None,
            cost_label: String::new(),
            cost_amount: String::new(),
            cost_currency: "EUR".to_string(),
            prep_label: String::new(),
            editing: false,
            adding_cost: false,
            adding_prep: false,
        }
    }

    pub fn reload(&mut self, engine: &Engine) -> Result<(), Error> {
        self.trips = engine.list_trips()?;
        self.totals.clear();
        for t in &self.trips {
            self.totals.insert(t.id.clone(), engine.trip_totals(&t.id)?);
        }
        if self
            .selected
            .as_ref()
            .is_some_and(|id| !self.trips.iter().any(|t| &t.id == id))
        {
            self.selected = None;
        }
        self.sync_buffers();
        Ok(())
    }

    fn selected_trip(&self) -> Option<&Trip> {
        let id = self.selected.as_ref()?;
        self.trips.iter().find(|t| &t.id == id)
    }

    fn sync_buffers(&mut self) {
        let Some(trip) = self.selected_trip().cloned() else {
            self.buffers_for = None;
            return;
        };
        let same = self.buffers_for.as_deref() == Some(trip.id.as_str());
        self.title_buf.sync(&trip.title, !same);
        self.start_buf.sync(&iso(trip.start_date), !same);
        self.end_buf.sync(&iso(trip.end_date), !same);
        self.deadline_buf.sync(&iso(trip.deadline_date), !same);
        self.label_buf.sync(&trip.deadline_label, !same);
        self.notes_buf.sync(&trip.notes, !same);
        self.buffers_for = Some(trip.id);
    }

    /// What was typed into the open item and not saved yet, as the changes that save it. Values that are not
    /// valid (an empty title, half a date) are left out.
    pub fn pending(&self) -> Vec<Action> {
        let Some(trip) = self.selected_trip() else {
            return Vec::new();
        };
        let date = |buf: &Buf, stored: Option<NaiveDate>| {
            let typed = buf.text.trim();
            let parsed = dates::parse_iso(typed);
            (buf.dirty() && (typed.is_empty() || parsed.is_some()) && parsed != stored).then_some(parsed)
        };
        let title = self.title_buf.text.trim();
        let label = self.label_buf.text.trim();
        let notes = self.notes_buf.text.trim_end();
        let patch = TripPatch {
            title: (self.title_buf.dirty() && !title.is_empty() && title != trip.title).then(|| title.to_string()),
            start_date: date(&self.start_buf, trip.start_date),
            end_date: date(&self.end_buf, trip.end_date),
            deadline_date: date(&self.deadline_buf, trip.deadline_date),
            deadline_label: (self.label_buf.dirty() && label != trip.deadline_label).then(|| label.to_string()),
            notes: (self.notes_buf.dirty() && notes != trip.notes.trim_end()).then(|| notes.to_string()),
            ..Default::default()
        };
        let dates = [&patch.start_date, &patch.end_date, &patch.deadline_date];
        let texts = [&patch.title, &patch.deadline_label, &patch.notes];
        if dates.iter().all(|d| d.is_none()) && texts.iter().all(|t| t.is_none()) {
            return Vec::new();
        }
        vec![Action::UpdateTrip {
            id: trip.id.clone(),
            patch,
        }]
    }

    pub fn select(&mut self, id: Option<String>) {
        self.selected = id;
        self.editing = false;
        self.adding_cost = false;
        self.adding_prep = false;
        self.buffers_for = None;
        self.sync_buffers();
    }

    /// Trips with a deadline close by (for nothing but display and tests).
    #[cfg(test)]
    pub fn totals_of(&self, id: &str) -> &[CurrencyTotal] {
        self.totals.get(id).map_or(&[], |v| v.as_slice())
    }

    pub fn ui(&mut self, ui: &mut Ui, p: &Palette, today: NaiveDate, actions: &mut Vec<Action>) {
        let avail = ui.available_size();
        let narrow = widgets::is_narrow(ui);
        let has_trip = self.selected_trip().is_some();
        if narrow {
            if has_trip {
                self.editor_card(ui, p, today, avail, actions);
            } else {
                self.list_card(ui, p, today, avail, actions);
            }
            return;
        }
        let gap = space::L;
        let (list_w, detail_w) = widgets::split_widths(avail.x);
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            ui.allocate_ui_with_layout(
                Vec2::new(list_w, avail.y),
                egui::Layout::top_down(egui::Align::Min),
                |ui| self.list_card(ui, p, today, Vec2::new(list_w, avail.y), actions),
            );
            let editor = Vec2::new(detail_w, avail.y);
            ui.allocate_ui_with_layout(editor, egui::Layout::top_down(egui::Align::Min), |ui| {
                self.editor_card(ui, p, today, editor, actions)
            });
        });
    }

    fn list_card(&mut self, ui: &mut Ui, p: &Palette, today: NaiveDate, outer: Vec2, actions: &mut Vec<Action>) {
        widgets::pane(ui, p, outer, widgets::Pane::List, |ui| {
            if self.trips.is_empty() {
                widgets::caption(ui, p, tr("trips.list_empty"));
                return;
            }
            let needle = self.query.trim().to_lowercase();
            let trips: Vec<Trip> = self
                .trips
                .iter()
                .filter(|t| needle.is_empty() || t.title.to_lowercase().contains(&needle))
                .cloned()
                .collect();
            egui::ScrollArea::vertical()
                .id_salt("trips_list")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    for trip in &trips {
                        let selected = self.selected.as_deref() == Some(trip.id.as_str());
                        if trip_row(ui, p, trip, today, selected) && !selected {
                            actions.extend(self.pending());
                            self.select(Some(trip.id.clone()));
                        }
                    }
                });
        });
    }

    fn editor_card(&mut self, ui: &mut Ui, p: &Palette, today: NaiveDate, outer: Vec2, actions: &mut Vec<Action>) {
        widgets::pane(ui, p, outer, widgets::Pane::Detail, |ui| {
            let Some(trip) = self.selected_trip().cloned() else {
                ui.add_space(space::XL);
                ui.vertical_centered(|ui| widgets::caption(ui, p, tr("trips.pick_hint")));
                return;
            };
            egui::ScrollArea::vertical()
                .id_salt("trip_editor")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = space::S;
                    self.editor_body(ui, p, today, &trip, actions);
                });
        });
    }

    fn date_field(
        ui: &mut Ui,
        p: &Palette,
        label: &str,
        buf: &mut Buf,
        stored: Option<NaiveDate>,
        today: NaiveDate,
    ) -> Option<Option<NaiveDate>> {
        let resp = crate::datepicker::labeled_date_field(ui, p, label, buf, today);
        let typed = buf.text.trim().to_string();
        let parsed = dates::parse_iso(&typed);
        let invalid = !typed.is_empty() && parsed.is_none();
        if invalid {
            ui.label(egui::RichText::new(tr("trips.date_invalid")).color(p.warn_ink));
        }
        (widgets::committed(&resp) && !invalid && parsed != stored).then_some(parsed)
    }

    fn editor_body(&mut self, ui: &mut Ui, p: &Palette, today: NaiveDate, trip: &Trip, actions: &mut Vec<Action>) {
        let patch = |f: &dyn Fn(&mut TripPatch)| {
            let mut patch = TripPatch::default();
            f(&mut patch);
            Action::UpdateTrip {
                id: trip.id.clone(),
                patch,
            }
        };
        // Small date label in capitals, then the edit switch and the close button.
        ui.horizontal(|ui| {
            widgets::caption(ui, p, &date_label(trip, today).to_uppercase());
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if widgets::icon_button(ui, p, Glyph::Close, tr("trips.close")).clicked() {
                    actions.extend(self.pending());
                    self.select(None);
                }
                if self.selected.is_some() {
                    let label = if self.editing {
                        tr("trips.done_editing")
                    } else {
                        tr("trips.edit")
                    };
                    if widgets::button(ui, p, ButtonKind::Secondary, None, label).clicked() {
                        actions.extend(self.pending());
                        self.editing = !self.editing;
                    }
                }
            });
        });
        if self.selected.is_none() {
            return;
        }

        // The title: display font, a field only while editing.
        if self.editing {
            let resp = ui.add(
                egui::TextEdit::singleline(&mut self.title_buf.text)
                    .font(FontId::new(text::TITLE, fonts::display()))
                    .desired_width(f32::INFINITY),
            );
            resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::TextInput, true, tr("trips.field_title")));
            if widgets::committed(&resp) {
                let title = self.title_buf.text.trim().to_string();
                if title.is_empty() {
                    self.title_buf.reset(&trip.title);
                } else if title != trip.title {
                    actions.push(patch(&|x| x.title = Some(title.clone())));
                }
            }
        } else {
            ui.add(
                egui::Label::new(
                    egui::RichText::new(&trip.title)
                        .font(FontId::new(text::TITLE, fonts::display()))
                        .color(p.ink),
                )
                .truncate()
                .selectable(false),
            )
            .on_hover_text(&trip.title);
        }

        if self.editing {
            ui.columns(2, |cols| {
                if let Some(v) = Self::date_field(
                    &mut cols[0],
                    p,
                    tr("trips.field_start"),
                    &mut self.start_buf,
                    trip.start_date,
                    today,
                ) {
                    actions.push(patch(&|x| x.start_date = Some(v)));
                }
                if let Some(v) = Self::date_field(
                    &mut cols[1],
                    p,
                    tr("trips.field_end"),
                    &mut self.end_buf,
                    trip.end_date,
                    today,
                ) {
                    actions.push(patch(&|x| x.end_date = Some(v)));
                }
            });
            ui.columns(2, |cols| {
                if let Some(v) = Self::date_field(
                    &mut cols[0],
                    p,
                    tr("trips.field_deadline"),
                    &mut self.deadline_buf,
                    trip.deadline_date,
                    today,
                ) {
                    actions.push(patch(&|x| x.deadline_date = Some(v)));
                }
                let resp = widgets::labeled_field(
                    &mut cols[1],
                    p,
                    tr("trips.field_deadline_label"),
                    &mut self.label_buf,
                    1,
                );
                if widgets::committed(&resp) {
                    let label = self.label_buf.text.trim().to_string();
                    if label != trip.deadline_label {
                        actions.push(patch(&|x| x.deadline_label = Some(label.clone())));
                    }
                }
            });
            if let Some(d) = trip.deadline_date {
                widgets::caption(ui, p, &dates::due_label(d, today));
            }
            ui.add_space(space::S);
            widgets::caption(ui, p, tr("report.field"));
            if let Some(c) = crate::report_view::category_combo(ui, p, ("trip_report", &trip.id), trip.report_category)
            {
                actions.push(patch(&|x| x.report_category = Some(c)));
            }
            ui.add_space(space::S);
            if widgets::button(ui, p, ButtonKind::Ghost, None, tr("menu.archive")).clicked() {
                actions.push(Action::ArchiveTrip(trip.id.clone()));
            }
        } else if let Some(d) = trip.deadline_date {
            // One clay pill, as wide as its text.
            let what = if trip.deadline_label.trim().is_empty() {
                tr("trips.deadline_plain")
            } else {
                trip.deadline_label.trim()
            };
            let text = trf(
                "trips.deadline_pill",
                &[("what", &capitalise(what)), ("date", &dates::long_day_month(d))],
            );
            let tone = if dates::is_overdue(d, today) {
                Tone::Warn
            } else {
                Tone::Muted
            };
            widgets::pill(ui, p, tone, &text, false);
        }
        if let (false, Some(c)) = (self.editing, trip.report_category) {
            ui.add_space(space::S);
            widgets::pill(
                ui,
                p,
                Tone::Muted,
                &trf("report.pill", &[("c", crate::report_view::category_label(c))]),
                false,
            );
        }

        // Notes: Markdown, edited as text, read as drawn Markdown.
        if self.editing {
            ui.add_space(space::S);
            let r = widgets::labeled_field(ui, p, tr("trips.field_notes"), &mut self.notes_buf, 10);
            if widgets::committed(&r) && self.notes_buf.text != trip.notes {
                let value = self.notes_buf.text.trim_end().to_string();
                actions.push(patch(&|x| x.notes = Some(value.clone())));
            }
        } else if !trip.notes.trim().is_empty() {
            ui.add_space(space::S);
            widgets::caption(ui, p, tr("trips.field_notes"));
            let blocks = crate::markdown::parse(&trip.notes);
            crate::md_render::render(ui, p, &blocks, None, actions);
        }

        ui.add_space(space::S);
        self.prep_section(ui, p, trip, actions);
        ui.add_space(space::S);
        self.costs_section(ui, p, trip, actions);
    }

    /// A rounded card with a title; `add` draws the content.
    fn card(ui: &mut Ui, p: &Palette, title: &str, right: &str, add: impl FnOnce(&mut Ui)) {
        egui::Frame::new()
            .fill(p.sunken)
            .corner_radius(radius::CARD)
            .inner_margin(space::L)
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    widgets::section_title(ui, p, title);
                    if !right.is_empty() {
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            widgets::caption(ui, p, right);
                        });
                    }
                });
                add(ui);
            });
    }

    fn costs_section(&mut self, ui: &mut Ui, p: &Palette, trip: &Trip, actions: &mut Vec<Action>) {
        let totals = self.totals.get(&trip.id).cloned().unwrap_or_default();
        let (editing, mut adding) = (self.editing, self.adding_cost);
        let (label, amount, currency) = (&mut self.cost_label, &mut self.cost_amount, &mut self.cost_currency);
        Self::card(ui, p, tr("trips.costs"), "", |ui| {
            ui.spacing_mut().item_spacing.y = space::XS;
            if trip.costs.is_empty() {
                widgets::caption(ui, p, tr("trips.costs_empty"));
            }
            for cost in &trip.costs {
                ui.horizontal(|ui| {
                    if editing && widgets::icon_button(ui, p, Glyph::Close, tr("trips.cost_remove")).clicked() {
                        actions.push(Action::RemoveTripCost(cost.id.clone()));
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        widgets::static_label(
                            ui,
                            &format!("{} {}", format_amount(cost.amount_minor), cost.currency),
                            FontId::new(text::BODY, fonts::medium()),
                            p.ink,
                        );
                        ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                            widgets::static_label(ui, &cost.label, FontId::proportional(text::BODY), p.ink_2);
                        });
                    });
                });
            }
            // Totals per currency, never converted into each other.
            if !totals.is_empty() {
                ui.add_space(space::XS);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = space::L;
                    for t in &totals {
                        ui.label(
                            egui::RichText::new(format!("{} {}", format_amount(t.amount_minor), t.currency))
                                .font(FontId::new(text::TITLE, fonts::display()))
                                .color(p.ink),
                        );
                    }
                });
            }

            let amount_ok = parse_amount(amount).is_some();
            let cur = currency.trim().to_uppercase();
            let valid = !label.trim().is_empty() && amount_ok && !cur.is_empty();
            let mut enter = false;
            if editing || adding {
                ui.horizontal_wrapped(|ui| {
                    let r = ui.add(
                        egui::TextEdit::singleline(label)
                            .desired_width(150.0)
                            .hint_text(tr("trips.cost_label_hint")),
                    );
                    r.widget_info(|| {
                        egui::WidgetInfo::labeled(egui::Role::TextInput, true, tr("trips.cost_label_hint"))
                    });
                    let r2 = ui.add(
                        egui::TextEdit::singleline(amount)
                            .desired_width(90.0)
                            .hint_text(tr("trips.cost_amount_hint")),
                    );
                    r2.widget_info(|| {
                        egui::WidgetInfo::labeled(egui::Role::TextInput, true, tr("trips.cost_amount_hint"))
                    });
                    let r3 = ui.add(
                        egui::TextEdit::singleline(currency)
                            .desired_width(56.0)
                            .hint_text(tr("trips.cost_currency_hint")),
                    );
                    r3.widget_info(|| {
                        egui::WidgetInfo::labeled(egui::Role::TextInput, true, tr("trips.cost_currency_hint"))
                    });
                    enter = [&r, &r2, &r3]
                        .iter()
                        .any(|r| r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)));
                    ui.add_enabled_ui(valid, |ui| {
                        if widgets::button(ui, p, ButtonKind::Secondary, Some(Glyph::Plus), tr("trips.cost_add"))
                            .clicked()
                        {
                            enter = true;
                        }
                    });
                });
                if !amount.trim().is_empty() && !amount_ok {
                    ui.label(egui::RichText::new(tr("trips.amount_invalid")).color(p.warn_ink));
                }
            } else if widgets::button(ui, p, ButtonKind::Ghost, None, tr("trips.add_link")).clicked() {
                adding = true;
            }
            if enter && valid {
                if let Some(amount_minor) = parse_amount(amount) {
                    actions.push(Action::AddTripCost {
                        trip: trip.id.clone(),
                        label: label.trim().to_string(),
                        amount_minor,
                        currency: cur.clone(),
                    });
                    label.clear();
                    amount.clear();
                    adding = false;
                }
            }
        });
        self.adding_cost = adding;
    }

    fn prep_section(&mut self, ui: &mut Ui, p: &Palette, trip: &Trip, actions: &mut Vec<Action>) {
        let done = trip.preps.iter().filter(|x| x.done).count();
        let progress = if trip.preps.is_empty() {
            String::new()
        } else {
            trf(
                "trips.prep_progress",
                &[("done", &done.to_string()), ("total", &trip.preps.len().to_string())],
            )
        };
        let (editing, mut adding) = (self.editing, self.adding_prep);
        let text_buf = &mut self.prep_label;
        Self::card(ui, p, tr("trips.prep"), &progress, |ui| {
            ui.spacing_mut().item_spacing.y = space::XS;
            if trip.preps.is_empty() {
                widgets::caption(ui, p, tr("trips.prep_empty"));
            }
            for prep in &trip.preps {
                ui.horizontal(|ui| {
                    if widgets::check_box(ui, p, prep.done, &prep.label, prep.done).clicked() {
                        actions.push(Action::ToggleTripPrep(prep.id.clone()));
                    }
                    if editing {
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if widgets::icon_button(ui, p, Glyph::Close, tr("trips.prep_remove")).clicked() {
                                actions.push(Action::RemoveTripPrep(prep.id.clone()));
                            }
                        });
                    }
                });
            }
            if editing || adding {
                ui.horizontal(|ui| {
                    let r = ui.add(
                        egui::TextEdit::singleline(text_buf)
                            .desired_width((ui.available_width() - 190.0).max(100.0))
                            .hint_text(tr("trips.prep_hint")),
                    );
                    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::TextInput, true, tr("trips.prep_hint")));
                    let mut add = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                    if widgets::button(ui, p, ButtonKind::Secondary, Some(Glyph::Plus), tr("trips.prep_add")).clicked()
                    {
                        add = true;
                    }
                    if add && !text_buf.trim().is_empty() {
                        actions.push(Action::AddTripPrep {
                            trip: trip.id.clone(),
                            label: text_buf.trim().to_string(),
                        });
                        text_buf.clear();
                        adding = false;
                    }
                });
            } else if widgets::button(ui, p, ButtonKind::Ghost, None, tr("trips.add_link")).clicked() {
                adding = true;
            }
        });
        self.adding_prep = adding;
    }
}

fn capitalise(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
        None => String::new(),
    }
}

/// "14–16 ian 2027" when both dates share a month, else "14 ian – 2 feb"; "fără date" without any.
fn date_label(trip: &Trip, today: NaiveDate) -> String {
    use chrono::Datelike;
    match (trip.start_date, trip.end_date) {
        (Some(a), Some(b)) if a == b => dates::short_date(a, today),
        (Some(a), Some(b)) if a.year() == b.year() && a.month() == b.month() => {
            format!("{}–{}", a.day(), dates::short_date(b, today))
        }
        (Some(a), Some(b)) => format!("{} – {}", dates::short_date(a, today), dates::short_date(b, today)),
        (Some(a), None) => dates::short_date(a, today),
        _ => tr("trips.no_dates").to_string(),
    }
}

/// One trip in the list: the dates above, the title, and one hint below (the sign-up deadline).
fn trip_row(ui: &mut Ui, p: &Palette, trip: &Trip, today: NaiveDate, selected: bool) -> bool {
    let range = date_label(trip, today);
    let overdue = trip.deadline_date.is_some_and(|d| dates::is_overdue(d, today));
    let hint = match trip.deadline_date {
        Some(d) => trf("trips.deadline_short", &[("date", &dates::short_date(d, today))]),
        None => String::new(),
    };
    let meta = if hint.is_empty() {
        range
    } else {
        format!("{range} · {hint}")
    };
    // One tag at most.
    let tags = if overdue {
        vec![(Tone::Warn, tr("trips.deadline_missed"))]
    } else {
        Vec::new()
    };
    widgets::item_row(
        ui,
        p,
        &widgets::ItemRow {
            title: &trip.title,
            meta: &meta,
            tags,
            selected,
            ..Default::default()
        },
    )
    .resp
    .clicked()
}

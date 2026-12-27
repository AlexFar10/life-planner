//! The "Note" screen: every note in one list, and the open one beside it under the color of its theme. A note is a
//! title, a text and a day, with any labels the user gives it. The text is saved on its own after a pause in typing.

use std::collections::{HashMap, HashSet};

use chrono::NaiveDate;
use egui::{FontId, RichText, Ui, Vec2};
use planner_core::{
    Attachment, AttachmentKind, AttachmentTarget, Engine, Error, IdeaColor, LinkKind, Note, NoteLabel, NoteLink,
    NotePatch, SearchKind, TaskFilter,
};

use crate::actions::{Action, ReportTarget};
use crate::buf::Buf;
use crate::catalog::Catalog;
use crate::dates;
use crate::i18n::{tr, trf};
use crate::icons::Glyph;
use crate::markdown;
use crate::md_render;
use crate::theme::tokens::{size, space, text};
use crate::theme::{fonts, Palette};
use crate::widgets::{self, ButtonKind, Tone};

/// Seconds without typing before the text is saved.
pub const AUTOSAVE_AFTER: f64 = 0.8;

/// The first line that says something, without its Markdown marks. Headings, and lines still waiting to be filled
/// in ("Link:"), are passed over.
pub fn first_words(body: &str) -> String {
    let says = |l: &&str| !l.is_empty() && !l.starts_with(['#', '|', '`']) && !l.ends_with(':');
    let line = body.lines().map(str::trim).find(says).unwrap_or_default();
    line.trim_start_matches(['>', '-', '*', ' '])
        .replace("[[", "")
        .replace("]]", "")
        .replace("**", "")
}

/// The words without a start that only repeats the title (a long text whose first words became its title).
fn beyond_title(title: &str, words: &str) -> String {
    let start = title.trim_end_matches('…');
    match words.find(start).filter(|_| !start.is_empty()) {
        Some(at) => {
            let rest = words[at + start.len()..].trim_start_matches([',', '.', ';', ' ']);
            if rest.is_empty() {
                words[..at].trim_end_matches([':', ' ']).to_string()
            } else {
                format!("…{rest}")
            }
        }
        None => words.to_string(),
    }
}

pub fn ideas_of(note: &Note) -> Vec<String> {
    let ideas = note.links.iter().filter(|l| l.target_kind == LinkKind::Idea);
    ideas.map(|l| l.target_id.clone()).collect()
}

/// Something a note can be linked to by hand, besides ideas.
#[derive(Debug, Clone)]
struct Target {
    kind: LinkKind,
    id: String,
    title: String,
}

pub struct NotesView {
    /// Notes that are not archived, the latest day first.
    pub notes: Vec<Note>,
    /// Only notes with this label.
    pub filter: Option<String>,
    /// The user's labels, the most used first.
    pub labels: Vec<NoteLabel>,
    /// Those at least one note carries: what the list can be narrowed to.
    in_use: Vec<String>,
    /// The label being typed for the open note.
    label_text: String,
    pub query: String,
    applied_query: String,
    hits: Option<HashSet<String>>,
    pub selected: Option<String>,
    pub preview: bool,
    /// Put the cursor in the title, with its text selected (a note just made).
    focus_title: bool,
    title_buf: Buf,
    body_buf: Buf,
    buffers_for: Option<String>,
    /// When the text was last typed into, while it is unsaved.
    edit_at: Option<f64>,
    targets: Vec<Target>,
    link_pick: Option<String>,
    attachments: HashMap<String, Vec<Attachment>>,
    /// Attached files that are no longer on the disk (checked on load, not every frame).
    missing: HashSet<String>,
}

impl NotesView {
    pub fn new() -> Self {
        Self {
            notes: Vec::new(),
            filter: None,
            labels: Vec::new(),
            in_use: Vec::new(),
            label_text: String::new(),
            query: String::new(),
            applied_query: String::new(),
            hits: None,
            selected: None,
            preview: true,
            focus_title: false,
            title_buf: Buf::default(),
            body_buf: Buf::default(),
            buffers_for: None,
            edit_at: None,
            targets: Vec::new(),
            link_pick: None,
            attachments: HashMap::new(),
            missing: HashSet::new(),
        }
    }

    pub fn reload(&mut self, engine: &Engine) -> Result<(), Error> {
        self.notes = engine.list_notes(&Default::default())?;
        self.labels = engine.note_labels()?;
        let used = self.labels.iter().filter(|l| l.notes > 0);
        self.in_use = used.map(|l| l.name.clone()).collect();
        if self.filter.as_ref().is_some_and(|f| !self.in_use.contains(f)) {
            self.filter = None;
        }
        let tasks = engine.list_tasks(&TaskFilter::default())?.into_iter().map(|t| Target {
            kind: LinkKind::Task,
            id: t.id,
            title: t.title,
        });
        let notes = self.notes.iter().map(|n| Target {
            kind: LinkKind::Note,
            id: n.id.clone(),
            title: n.title.clone(),
        });
        self.targets = tasks.chain(notes).collect();
        self.attachments.clear();
        self.missing.clear();
        for n in &self.notes {
            let list = engine.list_attachments(AttachmentTarget::Note, &n.id)?;
            for a in &list {
                if a.kind == AttachmentKind::File
                    && !(planner_core::is_local_absolute_path(&a.location)
                        && std::path::Path::new(&a.location).exists())
                {
                    self.missing.insert(a.id.clone());
                }
            }
            if !list.is_empty() {
                self.attachments.insert(n.id.clone(), list);
            }
        }
        if self
            .selected
            .as_ref()
            .is_some_and(|id| !self.notes.iter().any(|n| &n.id == id))
        {
            self.selected = None;
        }
        self.apply_query(engine)?;
        self.sync_buffers();
        Ok(())
    }

    pub fn attachment_title(&self, id: &str) -> String {
        let found = self.attachments.values().flatten().find(|a| a.id == id);
        found.map(|a| a.title.clone()).unwrap_or_default()
    }

    pub fn query_changed(&self) -> bool {
        self.query.trim() != self.applied_query
    }

    /// Asks the Engine's search which notes match.
    pub fn apply_query(&mut self, engine: &Engine) -> Result<(), Error> {
        let query = self.query.trim().to_string();
        self.applied_query.clone_from(&query);
        self.hits = if query.is_empty() {
            None
        } else {
            let hits = engine.search_only(&query, &[SearchKind::Note])?;
            Some(hits.into_iter().map(|h| h.id).collect())
        };
        Ok(())
    }

    /// Indexes into `notes` of what the filter and the search let through.
    pub fn rows(&self) -> Vec<usize> {
        let shown = |n: &Note| {
            self.filter.as_ref().is_none_or(|l| n.labels.contains(l))
                && self.hits.as_ref().is_none_or(|h| h.contains(&n.id))
        };
        (0..self.notes.len()).filter(|&n| shown(&self.notes[n])).collect()
    }

    fn selected_note(&self) -> Option<&Note> {
        let id = self.selected.as_ref()?;
        self.notes.iter().find(|n| &n.id == id)
    }

    fn sync_buffers(&mut self) {
        let Some(note) = self.selected_note().cloned() else {
            self.buffers_for = None;
            return;
        };
        let same = self.buffers_for.as_deref() == Some(note.id.as_str());
        self.title_buf.sync(&note.title, !same);
        self.body_buf.sync(&note.body, !same);
        if !same {
            self.edit_at = None;
        }
        // A label is typed until it is on the note.
        if !same || with_label(&note, &self.label_text).is_none() {
            self.label_text.clear();
        }
        self.buffers_for = Some(note.id);
    }

    /// Opens a note to read; one with nothing written yet opens for writing.
    pub fn select(&mut self, id: Option<String>) {
        self.selected = id;
        self.buffers_for = None;
        self.preview = self.selected_note().is_none_or(|n| !n.body.trim().is_empty());
        self.sync_buffers();
    }

    /// Opens a note asked for by another screen: nothing hides it in the list.
    pub fn show(&mut self, id: String) {
        self.filter = None;
        self.query.clear();
        self.select(Some(id));
    }

    /// Opens a note just made, ready for its title.
    pub fn show_new(&mut self, id: String) {
        self.select(Some(id));
        self.preview = false;
        self.focus_title = true;
    }

    #[cfg(test)]
    pub fn body_text(&self) -> &str {
        &self.body_buf.text
    }

    /// What was typed into the open note and not saved yet, as the change that saves it. An empty title is left
    /// out.
    pub fn pending(&self) -> Vec<Action> {
        let Some(note) = self.selected_note() else {
            return Vec::new();
        };
        let title = self.title_buf.text.trim();
        let patch = NotePatch {
            title: (self.title_buf.dirty() && !title.is_empty() && title != note.title).then(|| title.to_string()),
            body: self.body_buf.dirty().then(|| self.body_buf.text.clone()),
            labels: with_label(note, &self.label_text),
            ..Default::default()
        };
        if patch.title.is_none() && patch.body.is_none() && patch.labels.is_none() {
            return Vec::new();
        }
        vec![update(note, patch)]
    }

    /// The labels, beside the title of the screen.
    pub fn filter_bar(&mut self, ui: &mut Ui, p: &Palette) {
        widgets::label_filter(ui, p, "notes_filter", &self.in_use, &mut self.filter);
    }

    pub fn ui(&mut self, ui: &mut Ui, p: &Palette, catalog: &Catalog, today: NaiveDate, actions: &mut Vec<Action>) {
        let avail = ui.available_size();
        if widgets::is_narrow(ui) {
            if self.selected_note().is_some() {
                self.editor(ui, p, catalog, avail, today, actions);
            } else {
                self.list(ui, p, catalog, avail, today, actions);
            }
            return;
        }
        let (list_w, detail_w) = widgets::split_widths(avail.x);
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = space::L;
            let column = egui::Layout::top_down(egui::Align::Min);
            ui.allocate_ui_with_layout(Vec2::new(list_w, avail.y), column, |ui| {
                self.list(ui, p, catalog, Vec2::new(list_w, avail.y), today, actions);
            });
            ui.allocate_ui_with_layout(Vec2::new(detail_w, avail.y), column, |ui| {
                self.editor(ui, p, catalog, Vec2::new(detail_w, avail.y), today, actions);
            });
        });
    }

    fn list(
        &mut self,
        ui: &mut Ui,
        p: &Palette,
        catalog: &Catalog,
        outer: Vec2,
        today: NaiveDate,
        actions: &mut Vec<Action>,
    ) {
        widgets::pane(ui, p, outer, widgets::Pane::List, |ui| {
            if widgets::button(ui, p, ButtonKind::Primary, Some(Glyph::Plus), tr("notes.new")).clicked() {
                actions.push(Action::NewNote);
            }
            let rows = self.rows();
            if rows.is_empty() {
                let empty = self.notes.is_empty();
                widgets::empty_detail(
                    ui,
                    p,
                    if empty {
                        tr("notes.empty_all")
                    } else {
                        tr("notes.empty_filtered")
                    },
                );
                return;
            }
            let mut opened = None;
            egui::ScrollArea::vertical()
                .id_salt("notes_list")
                .auto_shrink([false, false])
                .show_rows(ui, size::ITEM_ROW, rows.len(), |ui, range| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    for n in range {
                        let note = &self.notes[rows[n]];
                        let selected = self.selected.as_ref() == Some(&note.id);
                        if list_row(ui, p, catalog, note, today, selected) && !selected {
                            opened = Some(note.id.clone());
                        }
                    }
                });
            if let Some(id) = opened {
                actions.extend(self.pending());
                self.select(Some(id));
            }
        });
    }

    fn editor(
        &mut self,
        ui: &mut Ui,
        p: &Palette,
        catalog: &Catalog,
        outer: Vec2,
        today: NaiveDate,
        actions: &mut Vec<Action>,
    ) {
        let Some(note) = self.selected_note().cloned() else {
            widgets::pane(ui, p, outer, widgets::Pane::Detail, |ui| {
                widgets::empty_detail(ui, p, tr("notes.pick_hint"));
            });
            return;
        };
        let ideas = ideas_of(&note);
        let color = ideas.first().map_or(IdeaColor::Gray, |i| catalog.color(i));
        let soft = p.label(color).soft;
        let actions = std::cell::RefCell::new(actions);
        widgets::labeled_pane(
            ui,
            p,
            outer,
            soft,
            self,
            |ui, view| view.band(ui, p, catalog, &note, &ideas, today, &mut actions.borrow_mut()),
            |ui, view| view.body(ui, p, catalog, &note, today, &mut actions.borrow_mut()),
        );
    }

    /// The head: the ideas it belongs to on the left; kind, day and what can be done on the right.
    #[allow(clippy::too_many_arguments)]
    fn band(
        &mut self,
        ui: &mut Ui,
        p: &Palette,
        catalog: &Catalog,
        note: &Note,
        ideas: &[String],
        today: NaiveDate,
        actions: &mut Vec<Action>,
    ) {
        ui.horizontal(|ui| {
            if widgets::is_narrow(ui) && widgets::icon_button(ui, p, Glyph::Back, tr("common.back")).clicked() {
                actions.extend(self.pending());
                self.select(None);
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                widgets::more_menu(ui, p, "note_more", tr("notes.more"), |ui| {
                    note_menu(ui, p, note, actions)
                });
                let label = if self.preview {
                    tr("notes.edit")
                } else {
                    tr("notes.done_editing")
                };
                if widgets::button(ui, p, ButtonKind::Secondary, None, label).clicked() {
                    actions.extend(self.pending());
                    self.preview = !self.preview;
                }
                // While writing, the day is a choice under the title.
                if self.preview {
                    widgets::caption(ui, p, &dates::past_label(note.date, today));
                }
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    if ideas.is_empty() {
                        widgets::idea_combo(
                            ui,
                            p,
                            "note_idea",
                            tr("notes.link_idea"),
                            catalog,
                            &mut self.link_pick,
                            &[],
                        );
                        if let Some(target) = self.link_pick.take() {
                            actions.push(Action::LinkNote {
                                note: note.id.clone(),
                                kind: LinkKind::Idea,
                                target,
                            });
                        }
                    } else {
                        widgets::idea_pills(ui, p, catalog, ideas, actions);
                    }
                });
            });
        });
    }

    fn body(
        &mut self,
        ui: &mut Ui,
        p: &Palette,
        catalog: &Catalog,
        note: &Note,
        today: NaiveDate,
        actions: &mut Vec<Action>,
    ) {
        if self.preview {
            let title = RichText::new(&note.title).font(FontId::new(text::TITLE, fonts::display()));
            ui.label(title.color(p.ink));
        } else {
            self.title_field(ui, note, actions);
        }
        self.labels_row(ui, p, note, today, actions);
        self.links(ui, p, catalog, note, actions);
        let height = ui.available_height().max(size::ITEM_ROW * 3.0);
        egui::ScrollArea::vertical()
            .id_salt(("note_body", &note.id, self.preview))
            .max_height(height)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                if !self.preview {
                    self.text_field(ui, note, height, actions);
                } else if self.body_buf.text.trim().is_empty() {
                    widgets::caption(ui, p, tr("notes.preview_empty"));
                } else {
                    // What is on screen, including text not yet saved.
                    ui.spacing_mut().item_spacing.y = space::XS;
                    let blocks = markdown::parse(&self.body_buf.text);
                    md_render::render(ui, p, &blocks, Some(&note.links), actions);
                }
            });
    }

    /// The day (while writing), the labels, and the button for one more: reading or writing.
    fn labels_row(&mut self, ui: &mut Ui, p: &Palette, note: &Note, today: NaiveDate, actions: &mut Vec<Action>) {
        let writing = !self.preview;
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = space::S;
            if writing {
                let shown = dates::past_label(note.date, today);
                let field = tr("notes.field_day");
                let day = crate::datepicker::date_choice(ui, p, field, &shown, Some(note.date), today, None);
                if let Some(Some(day)) = day {
                    let patch = NotePatch {
                        date: Some(day),
                        ..Default::default()
                    };
                    actions.push(update(note, patch));
                }
            }
            for label in &note.labels {
                widgets::pill(ui, p, Tone::Link, label, false);
                let drop = trf("note.label_drop", &[("label", label)]);
                if widgets::icon_button(ui, p, Glyph::Close, &drop).clicked() {
                    actions.push(set_labels(note, without_label(note, label)));
                }
            }
            self.add_label(ui, p, note, actions);
        });
    }

    /// The button that adds a label. It opens a field for any word and the whole list under it: those on the
    /// note are ticked, and a click puts one on or takes it off.
    fn add_label(&mut self, ui: &mut Ui, p: &Palette, note: &Note, actions: &mut Vec<Action>) {
        let button = widgets::button(ui, p, ButtonKind::Secondary, Some(Glyph::Plus), tr("note.label_add"));
        let mut focus = button.clicked();
        let escaped = ui.input(|i| i.key_pressed(egui::Key::Escape));
        // Its own id: the button moves with every label added.
        let id = egui::Id::NULL.with("note_label_popup");
        let mut picked = None;
        let shown = egui::Popup::from_toggle_button_response(&button)
            .id(id)
            .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
            .show(|ui| {
                ui.set_width(size::MENU_WIDTH);
                ui.spacing_mut().item_spacing.y = 0.0;
                let field = ui.add(
                    egui::TextEdit::singleline(&mut self.label_text)
                        .id(id.with("field"))
                        .desired_width(f32::INFINITY)
                        .min_size(Vec2::new(0.0, size::CONTROL_HEIGHT))
                        .align(egui::Align2::LEFT_CENTER)
                        .hint_text(tr("note.label_hint")),
                );
                field.widget_info(|| egui::WidgetInfo::labeled(egui::Role::TextInput, true, tr("note.label_new")));
                if std::mem::take(&mut focus) {
                    field.request_focus();
                }
                ui.add_space(space::XS);
                let entered = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                let typed = self.label_text.trim();
                let word = typed.to_lowercase();
                let known = self.labels.iter().any(|l| l.name.to_lowercase() == word);
                let make = trf("note.label_make", &[("label", typed)]);
                let clicked =
                    !typed.is_empty() && !known && widgets::menu_row(ui, p, Some(Glyph::Plus), &make, false).clicked();
                if entered || clicked {
                    picked = with_label(note, typed);
                    self.label_text.clear();
                    ui.close();
                    return;
                }
                egui::ScrollArea::vertical()
                    .max_height(size::LABEL_LIST)
                    .show(ui, |ui| {
                        for label in self.labels.iter().filter(|l| l.name.to_lowercase().contains(&word)) {
                            let on = note.labels.contains(&label.name);
                            if widgets::menu_row(ui, p, None, &label.name, on).clicked() {
                                picked = if on {
                                    Some(without_label(note, &label.name))
                                } else {
                                    with_label(note, &label.name)
                                };
                            }
                        }
                    });
                if !self.labels.is_empty() {
                    ui.separator();
                    if widgets::menu_row(ui, p, None, tr("labels.edit"), false).clicked() {
                        actions.push(Action::EditLabels);
                    }
                }
            });
        if picked.is_some() || escaped {
            self.label_text.clear();
        } else if shown.is_none() {
            // Closed by a click elsewhere: what was typed is kept.
            picked = with_label(note, &self.label_text);
            self.label_text.clear();
        }
        if let Some(labels) = picked {
            actions.push(set_labels(note, labels));
        }
    }

    fn title_field(&mut self, ui: &mut Ui, note: &Note, actions: &mut Vec<Action>) {
        let out = egui::TextEdit::singleline(&mut self.title_buf.text)
            .font(FontId::new(text::TITLE, fonts::display()))
            .desired_width(f32::INFINITY)
            .frame(egui::Frame::NONE)
            .hint_text(tr("notes.field_title"))
            .show(ui);
        let resp = out.response.response;
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::TextInput, true, tr("notes.field_title")));
        if std::mem::take(&mut self.focus_title) {
            resp.request_focus();
            let all = egui::text::CCursorRange::two(
                egui::text::CCursor::new(0),
                egui::text::CCursor::new(self.title_buf.text.chars().count()),
            );
            let mut state = out.state;
            state.cursor.set_char_range(Some(all));
            state.store(ui.ctx(), resp.id);
        }
        if widgets::committed(&resp) {
            let title = self.title_buf.text.trim().to_string();
            if title.is_empty() {
                self.title_buf.reset(&note.title);
            } else if title != note.title {
                let patch = NotePatch {
                    title: Some(title),
                    ..Default::default()
                };
                actions.push(update(note, patch));
            }
        }
    }

    /// What else the note points at, and its files. While editing, links can be added and taken away.
    fn links(&mut self, ui: &mut Ui, p: &Palette, catalog: &Catalog, note: &Note, actions: &mut Vec<Action>) {
        let editing = !self.preview;
        let files = self.attachments.get(&note.id).map(Vec::as_slice).unwrap_or_default();
        let shown = |l: &&NoteLink| editing || l.target_kind != LinkKind::Idea;
        if !editing && files.is_empty() && !note.links.iter().any(|l| shown(&l)) {
            return;
        }
        ui.horizontal_wrapped(|ui| {
            if note.links.iter().any(|l| shown(&l)) {
                widgets::caption(ui, p, tr("notes.linked"));
            }
            for link in note.links.iter().filter(shown) {
                match &link.target_title {
                    Some(title) => {
                        if widgets::text_link(ui, p, title, text::BODY).clicked() {
                            actions.push(Action::OpenLink(link.target_kind, link.target_id.clone()));
                        }
                    }
                    None => {
                        widgets::pill(ui, p, Tone::Warn, tr("notes.link_missing"), false);
                    }
                }
                if editing && !link.auto && widgets::icon_button(ui, p, Glyph::Close, tr("notes.unlink")).clicked() {
                    actions.push(Action::UnlinkNote {
                        note: note.id.clone(),
                        kind: link.target_kind,
                        target: link.target_id.clone(),
                    });
                }
            }
            for a in files {
                crate::ideas_view::attachment_chip(ui, p, a, self.missing.contains(&a.id), actions);
                if editing && widgets::icon_button(ui, p, Glyph::Close, tr("attachments.remove")).clicked() {
                    actions.push(Action::RemoveAttachment(a.id.clone()));
                }
            }
            // Without an idea, the head already asks for one; the rest can be linked after that.
            if editing && !ideas_of(note).is_empty() {
                self.link_picker(ui, p, catalog, note, actions);
            }
        });
    }

    fn link_picker(&self, ui: &mut Ui, p: &Palette, catalog: &Catalog, note: &Note, actions: &mut Vec<Action>) {
        let linked = |kind: LinkKind, id: &str| note.links.iter().any(|l| l.target_kind == kind && l.target_id == id);
        let ideas = catalog.ideas.iter().map(|i| Target {
            kind: LinkKind::Idea,
            id: i.id.clone(),
            title: i.title.clone(),
        });
        egui::ComboBox::from_id_salt("note_link_picker")
            .selected_text(RichText::new(tr("notes.link_add")).color(p.ink))
            .width(widgets::IDEA_COMBO_WIDTH)
            .show_ui(ui, |ui| {
                for t in ideas.chain(self.targets.iter().cloned()) {
                    if linked(t.kind, &t.id) || t.id == note.id {
                        continue;
                    }
                    let kind = match t.kind {
                        LinkKind::Idea => tr("notes.kind_idea"),
                        LinkKind::Task => tr("notes.kind_task"),
                        LinkKind::Trip => tr("notes.kind_trip"),
                        LinkKind::Note => tr("notes.kind_note"),
                    };
                    if ui.selectable_label(false, format!("{kind} · {}", t.title)).clicked() {
                        actions.push(Action::LinkNote {
                            note: note.id.clone(),
                            kind: t.kind,
                            target: t.id,
                        });
                    }
                }
            })
            .response
            .widget_info(|| egui::WidgetInfo::labeled(egui::Role::ComboBox, true, tr("notes.link_add")));
    }

    fn text_field(&mut self, ui: &mut Ui, note: &Note, height: f32, actions: &mut Vec<Action>) {
        let now = ui.input(|i| i.time);
        let resp = ui.add(
            egui::TextEdit::multiline(&mut self.body_buf.text)
                .desired_width(f32::INFINITY)
                .desired_rows((height / 22.0) as usize)
                .frame(egui::Frame::NONE)
                .hint_text(tr("notes.body_hint")),
        );
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::MultilineTextInput, true, tr("notes.field_body")));
        if resp.changed() {
            self.edit_at = Some(now);
        }
        if !self.body_buf.dirty() {
            return;
        }
        let since = *self.edit_at.get_or_insert(now);
        if resp.lost_focus() || now - since >= AUTOSAVE_AFTER {
            let patch = NotePatch {
                body: Some(self.body_buf.text.clone()),
                ..Default::default()
            };
            actions.push(update(note, patch));
            self.edit_at = None;
        } else {
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(250));
        }
    }
}

fn update(note: &Note, patch: NotePatch) -> Action {
    Action::UpdateNote {
        id: note.id.clone(),
        patch,
    }
}

fn set_labels(note: &Note, labels: Vec<String>) -> Action {
    let patch = NotePatch {
        labels: Some(labels),
        ..Default::default()
    };
    update(note, patch)
}

fn without_label(note: &Note, label: &str) -> Vec<String> {
    note.labels.iter().filter(|l| *l != label).cloned().collect()
}

/// The labels of the note with what is typed added (several are parted by commas); `None` when it adds nothing.
fn with_label(note: &Note, typed: &str) -> Option<Vec<String>> {
    let mut labels = note.labels.clone();
    for label in typed.split(',').map(str::trim).filter(|l| !l.is_empty()) {
        if !labels.iter().any(|l| l.to_lowercase() == label.to_lowercase()) {
            labels.push(label.to_string());
        }
    }
    (labels.len() > note.labels.len()).then_some(labels)
}

/// "⋯" of the open note: a file, the report category, the archive.
fn note_menu(ui: &mut Ui, p: &Palette, note: &Note, actions: &mut Vec<Action>) {
    if widgets::menu_row(ui, p, Some(Glyph::Attach), tr("add.file"), false).clicked() {
        actions.push(Action::NewAttachment(AttachmentTarget::Note, note.id.clone()));
    }
    if widgets::menu_row(ui, p, None, tr("report.field"), false).clicked() {
        actions.push(Action::PickCategory(ReportTarget::Note, note.id.clone()));
    }
    if widgets::menu_row(ui, p, Some(Glyph::Archive), tr("menu.archive"), false).clicked() {
        actions.push(Action::ArchiveNote(note.id.clone()));
    }
}

/// A row of the list: the title, then the idea in its color, the labels and the day.
pub fn list_row(ui: &mut Ui, p: &Palette, catalog: &Catalog, note: &Note, today: NaiveDate, selected: bool) -> bool {
    let meta = [note.labels.join(", "), dates::past_label(note.date, today)];
    let meta = meta
        .iter()
        .filter(|m| !m.is_empty())
        .cloned()
        .collect::<Vec<_>>()
        .join(" · ");
    let ideas = ideas_of(note);
    let idea = ideas.iter().find(|i| catalog.get(i).is_some());
    let row = widgets::ItemRow {
        title: &note.title,
        label: idea.map(|i| (catalog.title(i), p.label(catalog.color(i)).ink)),
        meta: &meta,
        selected,
        ..Default::default()
    };
    widgets::item_row(ui, p, &row).resp.clicked()
}

/// A row on the page of an idea: the day on the left, then the title, the labels and the first words.
pub fn day_row(ui: &mut Ui, p: &Palette, note: &Note, today: NaiveDate) -> bool {
    let words = beyond_title(&note.title, &first_words(&note.body));
    let words = if note.body.trim().is_empty() {
        tr("notes.tap_to_write").to_string()
    } else {
        words
    };
    let meta = [note.labels.join(", "), words];
    let meta = meta
        .iter()
        .filter(|m| !m.is_empty())
        .cloned()
        .collect::<Vec<_>>()
        .join(" · ");
    let row = widgets::ItemRow {
        title: &note.title,
        meta: &meta,
        lead: size::DAY_COLUMN,
        ..Default::default()
    };
    let out = widgets::item_row(ui, p, &row);
    let day = egui::Rect::from_min_size(out.resp.rect.min, Vec2::new(size::DAY_COLUMN, size::ITEM_ROW));
    let font = FontId::proportional(text::SECONDARY);
    let day_text = dates::past_label(note.date, today);
    widgets::row_text(ui, day, day.left() + space::S, &day_text, font, p.muted);
    out.resp.clicked()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_words_pass_over_headings_and_empty_labels() {
        assert_eq!(
            first_words("# Titlu\n\nPunct de **plecare**: [[Legume]]\n"),
            "Punct de plecare: Legume"
        );
        assert_eq!(first_words("- primul\n- al doilea"), "primul");
        assert_eq!(first_words("Link:\n\n## Pe scurt\nMerge."), "Merge.");
        assert_eq!(first_words(""), "");
        assert_eq!(
            beyond_title("Test local: set de…", "Test local: set de 120 de pagini"),
            "…120 de pagini"
        );
        assert_eq!(beyond_title("Aleg A", "Decizie: Aleg A"), "Decizie");
        assert_eq!(beyond_title("Altceva", "Zhou et al."), "Zhou et al.");
    }
}

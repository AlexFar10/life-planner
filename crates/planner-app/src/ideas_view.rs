//! The "Idei" screen: the tree of ideas on the left, the selected idea's detail on the right.
//!
//! The view only reads through the Engine (in `reload`) and reports what the user did as [`Action`]s;
//! the app applies them. Nothing here touches the database while drawing a frame.

use std::collections::{HashMap, HashSet};

use chrono::NaiveDate;
use egui::{FontId, Sense, Ui, Vec2};
use planner_core::{
    Attachment, AttachmentKind, AttachmentTarget, Engine, Error, Idea, IdeaColor, IdeaLevel, IdeaState, Note,
    NoteFilter, SearchKind, Task, TaskFilter,
};

use crate::actions::Action;
use crate::buf::Buf;
use crate::i18n::{tr, trf};
use crate::icons::{self, Glyph};
use crate::theme::tokens::{radius, size, space, text, Label};
use crate::theme::{fonts, Palette};
use crate::widgets::{self, ButtonKind, Tone};

/// Everything shown for the selected idea, loaded once per change.
pub struct Detail {
    pub idea: Idea,
    pub tasks: Vec<Task>,
    /// Notes of the idea and of what is below it, the latest day first.
    pub notes: Vec<Note>,
    /// Files and links of the idea itself.
    pub attachments: Vec<Attachment>,
    /// Attached files that are no longer on the disk (checked when the idea is loaded, not every frame).
    pub missing: HashSet<String>,
}

pub struct IdeasView {
    pub tree: Vec<Idea>,
    /// Extra parent links as (idea, parent): the idea also shows under that parent.
    pub links: Vec<(String, String)>,
    parent_catalog: crate::catalog::Catalog,
    pub selected: Option<String>,
    /// Ideas whose subtree is folded away (kept while the app runs).
    pub collapsed: HashSet<String>,
    /// The first load folds every branch; later loads keep what the user opened.
    seeded: bool,
    /// The idea whose ancestors were last opened, so folding its parent by hand sticks.
    revealed: Option<String>,
    pub detail: Option<Detail>,
    /// In a narrow window: show the tree instead of the open idea.
    back_to_tree: bool,
    pub query: String,
    applied_query: String,
    visible: Option<HashSet<String>>,
    buffers_for: Option<String>,
    title_buf: Buf,
    desc_buf: Buf,
    next_buf: Buf,
    /// A new idea is being typed in the tree: under this one, or as a theme.
    adding: Option<Option<String>>,
    new_title: String,
    /// The "+" of the open idea: what is typed, and whether it becomes a note (otherwise a task).
    add_text: String,
    add_note: bool,
    /// The label its notes are narrowed to.
    note_label: Option<String>,
}

impl Default for IdeasView {
    fn default() -> Self {
        Self::new()
    }
}

impl IdeasView {
    /// The name of an attachment of the open idea (for the "remove it?" question).
    pub fn attachment_title(&self, id: &str) -> String {
        self.detail
            .as_ref()
            .and_then(|d| d.attachments.iter().find(|a| a.id == id))
            .map(|a| a.title.clone())
            .unwrap_or_default()
    }

    pub fn new() -> Self {
        Self {
            tree: Vec::new(),
            links: Vec::new(),
            parent_catalog: Default::default(),
            selected: None,
            collapsed: HashSet::new(),
            seeded: false,
            revealed: None,
            detail: None,
            back_to_tree: true,
            query: String::new(),
            applied_query: String::new(),
            visible: None,
            buffers_for: None,
            title_buf: Buf::default(),
            desc_buf: Buf::default(),
            next_buf: Buf::default(),
            adding: None,
            new_title: String::new(),
            add_text: String::new(),
            add_note: false,
            note_label: None,
        }
    }

    /// Reads the tree and the selected idea's detail again. Called on navigation and after every change.
    pub fn reload(&mut self, engine: &Engine) -> Result<(), Error> {
        self.tree = engine.list_ideas(false)?;
        self.links = engine.list_idea_links()?;
        self.parent_catalog = crate::catalog::Catalog::from_ideas(self.tree.clone());
        let still_there = |id: &String| self.tree.iter().any(|i| &i.id == id);
        if !self.selected.as_ref().is_some_and(still_there) {
            self.selected = self.tree.first().map(|i| i.id.clone());
        }
        self.fold_on_first_load();
        self.reveal_selected();
        self.apply_query(engine)?;
        self.detail = match &self.selected {
            Some(id) => Some(load_detail(engine, id)?),
            None => None,
        };
        self.sync_buffers();
        Ok(())
    }

    /// A calm start: only the themes show, every branch is folded until the user opens it.
    fn fold_on_first_load(&mut self) {
        if self.seeded || self.tree.is_empty() {
            return;
        }
        self.seeded = true;
        let parents: HashSet<&str> = self.tree.iter().filter_map(|i| i.parent_id.as_deref()).collect();
        self.collapsed = self
            .tree
            .iter()
            .filter(|i| parents.contains(i.id.as_str()))
            .map(|i| i.id.clone())
            .collect();
    }

    /// A newly selected idea (opened from elsewhere, or just created) is never hidden inside a folded branch.
    fn reveal_selected(&mut self) {
        if self.revealed == self.selected {
            return;
        }
        self.revealed = self.selected.clone();
        let mut at = self.selected.clone();
        while let Some(parent) = at
            .and_then(|id| self.tree.iter().find(|i| i.id == id))
            .and_then(|i| i.parent_id.clone())
        {
            self.collapsed.remove(&parent);
            at = Some(parent);
        }
    }

    /// Loads the fields into the edit buffers. A field the user is in the middle of editing keeps its text
    /// when the data changed underneath (another program wrote); switching ideas always replaces it.
    fn sync_buffers(&mut self) {
        if let Some(d) = &self.detail {
            let same = self.buffers_for.as_deref() == Some(d.idea.id.as_str());
            self.title_buf.sync(&d.idea.title, !same);
            self.desc_buf.sync(&d.idea.description, !same);
            self.next_buf.sync(&d.idea.next_step, !same);
            self.buffers_for = Some(d.idea.id.clone());
        }
    }

    /// What was typed into the open idea and not saved yet, as the changes that save it.
    pub fn pending(&self) -> Vec<Action> {
        let Some(idea) = self.detail.as_ref().map(|d| &d.idea) else {
            return Vec::new();
        };
        if self.buffers_for.as_deref() != Some(idea.id.as_str()) {
            return Vec::new();
        }
        let mut actions = Vec::new();
        let title = self.title_buf.text.trim();
        if self.title_buf.dirty() && !title.is_empty() && title != idea.title {
            actions.push(Action::SaveTitle(idea.id.clone(), title.to_string()));
        }
        if self.desc_buf.dirty() {
            actions.push(Action::SaveDescription(idea.id.clone(), self.desc_buf.text.clone()));
        }
        let step = self.next_buf.text.trim();
        if self.next_buf.dirty() && step != idea.next_step {
            actions.push(Action::SaveNextStep(idea.id.clone(), step.to_string()));
        }
        actions
    }

    /// Recomputes which ideas the search box lets through: matches plus their ancestors, so the tree stays readable.
    pub fn apply_query(&mut self, engine: &Engine) -> Result<(), Error> {
        let query = self.query.trim().to_string();
        self.applied_query.clone_from(&query);
        if query.is_empty() {
            self.visible = None;
            return Ok(());
        }
        let matches: HashSet<String> = engine
            .search_only(&query, &[SearchKind::Idea])?
            .into_iter()
            .map(|h| h.id)
            .collect();
        let parent_of: HashMap<&str, Option<&str>> = self
            .tree
            .iter()
            .map(|i| (i.id.as_str(), i.parent_id.as_deref()))
            .collect();
        let mut visible = HashSet::new();
        for id in &matches {
            let mut cursor = Some(id.as_str());
            while let Some(current) = cursor {
                if !visible.insert(current.to_string()) {
                    break;
                }
                cursor = parent_of.get(current).copied().flatten();
            }
        }
        self.visible = Some(visible);
        Ok(())
    }

    /// True when the search text changed since it was last applied.
    pub fn query_changed(&self) -> bool {
        self.query.trim() != self.applied_query
    }

    /// On a narrow window, shows the detail of the selected idea instead of the tree.
    pub fn show_detail(&mut self) {
        self.back_to_tree = false;
    }

    pub fn ui(&mut self, ui: &mut Ui, p: &Palette, today: NaiveDate, actions: &mut Vec<Action>) {
        let avail = ui.available_size();
        let gap = space::L;
        if widgets::is_narrow(ui) {
            if self.detail.is_some() && !self.back_to_tree {
                self.detail_card(ui, p, avail, today, actions);
            } else {
                self.tree_card(ui, p, avail, actions);
            }
            return;
        }
        let (tree_w, detail_w) = widgets::split_widths(avail.x);
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            ui.allocate_ui_with_layout(
                Vec2::new(tree_w, avail.y),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    self.tree_card(ui, p, Vec2::new(tree_w, avail.y), actions);
                },
            );
            ui.allocate_ui_with_layout(
                Vec2::new(detail_w, avail.y),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    self.detail_card(ui, p, Vec2::new(detail_w, avail.y), today, actions);
                },
            );
        });
    }

    /// The rows the tree shows, in order, each with its depth, whether it has children, and whether a
    /// later sibling follows (for the connector lines). A search shows every match with its ancestors open.
    fn visible_rows(&self) -> Vec<TreeRow> {
        let position: HashMap<&str, usize> = self.tree.iter().enumerate().map(|(i, x)| (x.id.as_str(), i)).collect();
        let mut children: HashMap<Option<&str>, Vec<usize>> = HashMap::new();
        for (index, idea) in self.tree.iter().enumerate() {
            children.entry(idea.parent_id.as_deref()).or_default().push(index);
        }
        // An extra parent shows the same idea (and what hangs below it) again, after the parent's own children.
        for (idea, parent) in &self.links {
            if let (Some(&index), true) = (position.get(idea.as_str()), position.contains_key(parent.as_str())) {
                children.entry(Some(parent.as_str())).or_default().push(index);
            }
        }
        let mut rows: Vec<TreeRow> = Vec::new();
        let mut shown_under: HashSet<(usize, Option<&str>)> = HashSet::new();
        self.walk_rows(&children, None, 0, &mut shown_under, &mut rows);
        // A later sibling: the next row at this depth or shallower is at exactly this depth.
        for i in 0..rows.len() {
            let depth = rows[i].depth;
            rows[i].later_sibling = rows[i + 1..]
                .iter()
                .find(|r| r.depth <= depth)
                .is_some_and(|r| r.depth == depth);
        }
        rows
    }

    /// The ids of the rows the tree shows, in order (a test helper).
    #[cfg(test)]
    pub fn visible_rows_for_test(&self) -> Vec<String> {
        self.visible_rows()
            .iter()
            .map(|r| self.tree[r.index].id.clone())
            .collect()
    }

    fn walk_rows<'a>(
        &'a self,
        children: &HashMap<Option<&'a str>, Vec<usize>>,
        parent: Option<&'a str>,
        depth: usize,
        seen: &mut HashSet<(usize, Option<&'a str>)>,
        rows: &mut Vec<TreeRow>,
    ) {
        let Some(list) = children.get(&parent) else { return };
        for &index in list {
            let idea = &self.tree[index];
            if depth > 2 || !seen.insert((index, parent)) {
                continue;
            }
            if self.visible.as_ref().is_some_and(|v| !v.contains(&idea.id)) {
                continue;
            }
            let expandable = children.get(&Some(idea.id.as_str())).is_some_and(|c| !c.is_empty());
            let folded = expandable && self.visible.is_none() && self.collapsed.contains(&idea.id);
            rows.push(TreeRow {
                index,
                depth,
                expandable,
                folded,
                later_sibling: false,
                linked: idea.parent_id.as_deref() != parent,
            });
            if !folded {
                self.walk_rows(children, Some(idea.id.as_str()), depth + 1, seen, rows);
            }
        }
    }

    fn tree_card(&mut self, ui: &mut Ui, p: &Palette, outer: Vec2, actions: &mut Vec<Action>) {
        widgets::pane(ui, p, outer, widgets::Pane::List, |ui| {
            let rows = self.visible_rows();
            let mut toggle: Option<String> = None;
            let mut start: Option<Option<String>> = None;
            let (mut sent, mut close) = (false, false);
            egui::ScrollArea::vertical()
                .id_salt("ideas_tree")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    // Whether the ancestor at each depth still has later siblings below the current row.
                    let mut continues = [false; 3];
                    for row in &rows {
                        let idea = &self.tree[row.index];
                        continues[row.depth] = row.later_sibling;
                        let selected = self.selected.as_deref() == Some(idea.id.as_str());
                        let label = p.label(self.parent_catalog.color(&idea.id));
                        let out = tree_row(ui, p, idea, row, &continues, selected, label);
                        if out.row.clicked() {
                            self.back_to_tree = false;
                            actions.push(Action::Select(idea.id.clone()));
                        }
                        if out.toggled {
                            toggle = Some(idea.id.clone());
                        }
                        if out.add {
                            start = Some(Some(idea.id.clone()));
                        }
                        // Left folds and Right unfolds the focused row.
                        if out.row.has_focus() && row.expandable && self.visible.is_none() {
                            let (left, right) = ui.input(|i| {
                                (
                                    i.key_pressed(egui::Key::ArrowLeft),
                                    i.key_pressed(egui::Key::ArrowRight),
                                )
                            });
                            if (left && !row.folded) || (right && row.folded) {
                                toggle = Some(idea.id.clone());
                            }
                        }
                        out.row
                            .context_menu(|ui| idea_menu(ui, p, idea, &self.parent_catalog, &self.links, actions));
                        if self.adding.as_ref() == Some(&Some(idea.id.clone())) {
                            let hint = below_label(idea.level).unwrap_or_default();
                            let title = &mut self.new_title;
                            sent |= new_idea_field(ui, p, row.depth + 1, label.ink, hint, title, &mut close);
                        }
                    }
                    if rows.is_empty() {
                        widgets::caption(ui, p, tr("ideas.nothing_found"));
                    }
                    if self.adding == Some(None) {
                        sent |= new_idea_field(
                            ui,
                            p,
                            0,
                            p.ink,
                            tr("ideas.new_theme_hint"),
                            &mut self.new_title,
                            &mut close,
                        );
                    }
                    ui.add_space(space::XS);
                    let add_theme = tr("ideas.new_theme");
                    if widgets::button(ui, p, ButtonKind::Ghost, Some(Glyph::Plus), add_theme).clicked() {
                        start = Some(None);
                    }
                });
            if sent {
                if let Some(parent) = self.adding.take() {
                    let title = std::mem::take(&mut self.new_title).trim().to_string();
                    actions.push(Action::AddIdea { parent, title });
                }
            } else if close {
                self.adding = None;
            }
            if let Some(place) = start {
                // A second click on the same "+" puts the field away.
                self.adding = (self.adding.as_ref() != Some(&place)).then_some(place);
                self.new_title.clear();
            }
            if let Some(id) = toggle {
                if !self.collapsed.remove(&id) {
                    self.collapsed.insert(id);
                }
            }
        });
    }

    fn detail_card(&mut self, ui: &mut Ui, p: &Palette, outer: Vec2, today: NaiveDate, actions: &mut Vec<Action>) {
        let Some(idea) = self.detail.as_ref().map(|d| d.idea.clone()) else {
            widgets::pane(ui, p, outer, widgets::Pane::Detail, |ui| {
                widgets::empty_detail(ui, p, tr("ideas.select_one"));
            });
            return;
        };
        let label = p.label(self.parent_catalog.color(&idea.id));
        let actions = std::cell::RefCell::new(actions);
        widgets::labeled_pane(
            ui,
            p,
            outer,
            label.soft,
            self,
            |ui, view| view.band(ui, p, &idea, label, &mut actions.borrow_mut()),
            |ui, view| {
                view.composer(ui, p, &idea, label, &mut actions.borrow_mut());
                egui::ScrollArea::vertical()
                    .id_salt("ideas_detail")
                    .auto_shrink([false, false])
                    .show(ui, |ui| view.contents(ui, p, today, &mut actions.borrow_mut()));
            },
        );
    }

    /// The head of the idea, in the color of its theme: where it sits, title, description, next step.
    fn band(&mut self, ui: &mut Ui, p: &Palette, idea: &Idea, label: Label, actions: &mut Vec<Action>) {
        ui.horizontal(|ui| {
            if widgets::is_narrow(ui) && widgets::icon_button(ui, p, Glyph::Back, tr("common.back")).clicked() {
                self.back_to_tree = true;
            }
            let parents: Vec<String> = parents_of(idea, &self.links)
                .iter()
                .map(|id| self.parent_catalog.breadcrumb(id))
                .filter(|t| !t.is_empty())
                .collect();
            let mut place = if parents.is_empty() {
                tr("level.theme").to_string()
            } else {
                parents.join(", ")
            };
            if idea.state != IdeaState::Active {
                place = format!("{place} · {}", state_label(idea.state).to_lowercase());
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                widgets::more_menu(ui, p, "idea_more", tr("ideas.more"), |ui| {
                    idea_menu(ui, p, idea, &self.parent_catalog, &self.links, actions);
                });
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    widgets::static_label(ui, &place, FontId::proportional(text::SECONDARY), label.ink);
                });
            });
        });
        let title = ui.add(
            egui::TextEdit::singleline(&mut self.title_buf.text)
                .font(FontId::new(text::TITLE, fonts::display()))
                .desired_width(f32::INFINITY)
                .frame(egui::Frame::NONE)
                .hint_text(tr("ideas.title_hint")),
        );
        title.widget_info(|| egui::WidgetInfo::labeled(egui::Role::TextInput, true, tr("ideas.detail_title")));
        if title.lost_focus() {
            let typed = self.title_buf.text.trim().to_string();
            if typed.is_empty() {
                self.title_buf.reset(&idea.title);
            } else if typed != idea.title {
                actions.push(Action::SaveTitle(idea.id.clone(), typed));
            }
        }
        let about = band_field(
            ui,
            &mut self.desc_buf.text,
            tr("ideas.description_hint"),
            tr("ideas.description_hint"),
        );
        if about.lost_focus() && self.desc_buf.text != idea.description {
            actions.push(Action::SaveDescription(idea.id.clone(), self.desc_buf.text.clone()));
        }
        ui.add_space(space::S);
        ui.horizontal_top(|ui| {
            let font = FontId::new(text::BODY, fonts::semibold());
            widgets::static_label(ui, &format!("{}:", tr("ideas.next_step")), font, label.ink);
            let step = band_field(
                ui,
                &mut self.next_buf.text,
                tr("ideas.next_step"),
                tr("ideas.next_step_hint"),
            );
            let typed = self.next_buf.text.trim();
            if step.lost_focus() && typed != idea.next_step {
                actions.push(Action::SaveNextStep(idea.id.clone(), typed.to_string()));
            }
        });
    }

    /// The "+" of the idea: type, pick what it is, press Enter. The cursor stays, for the next one.
    fn composer(&mut self, ui: &mut Ui, p: &Palette, idea: &Idea, label: Label, actions: &mut Vec<Action>) {
        let hint = if self.add_note {
            tr("add.hint_note")
        } else {
            tr("add.hint_task")
        };
        egui::Frame::new()
            .fill(p.canvas)
            .corner_radius(egui::CornerRadius::same(radius::PILL))
            .inner_margin(egui::Margin::same(space::XS as i8))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    let clicked = widgets::plus_button(ui, p, label.ink, tr("add.to_idea")).clicked();
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.add_space(space::XS);
                        let kinds = [tr("add.task"), tr("add.note")];
                        if let Some(n) = widgets::segmented(ui, p, &kinds, usize::from(self.add_note)) {
                            self.add_note = n == 1;
                            ui.memory_mut(|m| m.request_focus(add_field_id()));
                        }
                        let resp = ui.add(
                            egui::TextEdit::singleline(&mut self.add_text)
                                .id(add_field_id())
                                .desired_width(f32::INFINITY)
                                .min_size(Vec2::new(0.0, size::CONTROL_HEIGHT))
                                .align(egui::Align2::LEFT_CENTER)
                                .frame(egui::Frame::NONE)
                                .hint_text(hint),
                        );
                        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::TextInput, true, tr("add.what")));
                        let entered = resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                        if clicked || entered {
                            resp.request_focus();
                            let title = std::mem::take(&mut self.add_text).trim().to_string();
                            if !title.is_empty() {
                                actions.push(Action::AddToIdea {
                                    idea: idea.id.clone(),
                                    note: self.add_note,
                                    title,
                                });
                            }
                        }
                    });
                });
            });
    }

    /// What hangs on the idea; a group with nothing in it is not drawn.
    fn contents(&mut self, ui: &mut Ui, p: &Palette, today: NaiveDate, actions: &mut Vec<Action>) {
        let Some(d) = &self.detail else { return };
        if d.tasks.is_empty() && d.notes.is_empty() && d.attachments.is_empty() {
            ui.add_space(space::L);
            widgets::caption(ui, p, tr("ideas.nothing_yet"));
        }
        if !d.tasks.is_empty() {
            widgets::group(ui, tr("ideas.group_tasks"), p, |ui| {
                let (open, done): (Vec<&Task>, Vec<&Task>) = d.tasks.iter().partition(|t| t.done_at.is_none());
                for task in open.into_iter().chain(done) {
                    let under = Some(d.idea.id.as_str());
                    if crate::tasks_view::task_row(ui, p, &self.parent_catalog, task, today, under, actions) {
                        actions.push(Action::GoToTask(task.id.clone()));
                    }
                }
            });
        }
        if !d.notes.is_empty() {
            let mut labels: Vec<String> = Vec::new();
            for label in d.notes.iter().flat_map(|n| &n.labels) {
                if !labels.contains(label) {
                    labels.push(label.clone());
                }
            }
            let filter = &mut self.note_label;
            if filter.as_ref().is_some_and(|l| !labels.contains(l)) {
                *filter = None;
            }
            widgets::group(ui, tr("ideas.group_notes"), p, |ui| {
                widgets::label_filter(ui, p, "idea_labels", &labels, filter);
                let shown = |n: &&Note| filter.as_ref().is_none_or(|l| n.labels.contains(l));
                for note in d.notes.iter().filter(shown) {
                    if crate::notes_view::day_row(ui, p, note, today) {
                        actions.push(Action::GoToNote(note.id.clone()));
                    }
                }
            });
        }
        if !d.attachments.is_empty() {
            widgets::group(ui, tr("attachments.title"), p, |ui| {
                for a in &d.attachments {
                    attachment_row(ui, p, a, d.missing.contains(&a.id), actions);
                }
            });
        }
    }

    /// Puts the cursor in the "+" of the open idea (Cmd+N).
    pub fn focus_add(&mut self, ctx: &egui::Context) {
        self.back_to_tree = false;
        ctx.memory_mut(|m| m.request_focus(add_field_id()));
    }
}

fn add_field_id() -> egui::Id {
    egui::Id::NULL.with("idea_add_field")
}

/// A frameless field of the head, as tall as its text.
fn band_field(ui: &mut Ui, value: &mut String, name: &str, hint: &str) -> egui::Response {
    let resp = ui.add(
        egui::TextEdit::multiline(value)
            .desired_rows(1)
            .desired_width(f32::INFINITY)
            .margin(egui::Margin::ZERO)
            .frame(egui::Frame::NONE)
            .hint_text(hint),
    );
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::TextInput, true, name));
    resp
}

fn parents_of(idea: &Idea, links: &[(String, String)]) -> Vec<String> {
    let extra = links.iter().filter(|(i, _)| *i == idea.id).map(|(_, p)| p.clone());
    idea.parent_id.iter().cloned().chain(extra).collect()
}

fn state_label(state: IdeaState) -> &'static str {
    match state {
        IdeaState::Active => tr("state.active"),
        IdeaState::Paused => tr("state.paused"),
        IdeaState::Done => tr("state.done"),
        IdeaState::Rejected => tr("state.rejected"),
    }
}

/// What can be done with an idea besides writing in it: behind "⋯" on its page and on a right click in the tree.
fn idea_menu(
    ui: &mut Ui,
    p: &Palette,
    idea: &Idea,
    catalog: &crate::catalog::Catalog,
    links: &[(String, String)],
    actions: &mut Vec<Action>,
) {
    if let Some(current) = idea.color {
        if let Some(color) = color_row(ui, p, current) {
            actions.push(Action::SetColor(idea.id.clone(), color));
        }
        ui.separator();
    }
    let id = || idea.id.clone();
    let mut row = |ui: &mut Ui, label: &str, current: bool, action: Action| {
        if widgets::menu_row(ui, p, None, label, current).clicked() {
            actions.push(action);
        }
    };
    for state in [
        IdeaState::Active,
        IdeaState::Paused,
        IdeaState::Done,
        IdeaState::Rejected,
    ] {
        row(
            ui,
            state_label(state),
            idea.state == state,
            Action::SetState(id(), state),
        );
    }
    ui.separator();
    row(ui, tr("menu.rename"), false, Action::Rename(id()));
    row(ui, tr("ideas.link_note"), false, Action::PickNote(id()));
    row(
        ui,
        tr("add.file"),
        false,
        Action::NewAttachment(AttachmentTarget::Idea, id()),
    );
    match idea.level {
        IdeaLevel::Theme => row(ui, tr("ideas.split_theme"), false, Action::Split(id())),
        IdeaLevel::Subtheme => row(ui, tr("ideas.split_subtheme"), false, Action::Split(id())),
        IdeaLevel::Topic => {}
    }
    row(ui, tr("ideas.parent_add"), false, Action::PickParent(id()));
    for (_, parent) in links.iter().filter(|(i, _)| *i == idea.id) {
        let label = trf("ideas.parent_remove", &[("title", catalog.title(parent))]);
        let action = Action::UnlinkParent {
            idea: id(),
            parent: parent.clone(),
        };
        row(ui, &label, false, action);
    }
    ui.separator();
    row(ui, tr("menu.archive"), false, Action::Archive(id()));
}

/// The colors a theme can have, the current one ringed. Returns the one picked.
fn color_row(ui: &mut Ui, p: &Palette, current: IdeaColor) -> Option<IdeaColor> {
    let mut picked = None;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = space::XS;
        for color in IdeaColor::ALL {
            let (rect, resp) = ui.allocate_exact_size(Vec2::splat(size::SWATCH), Sense::click());
            let ink = p.label(color).ink;
            ui.painter().circle_filled(rect.center(), size::ICON / 2.0, ink);
            if color == current {
                let ring = egui::Stroke::new(size::FOCUS_RING, p.ink);
                ui.painter()
                    .circle_stroke(rect.center(), size::SWATCH / 2.0 - 1.0, ring);
            }
            let name = color_name(color);
            widgets::focus_ring(ui, p, &resp, radius::CONTROL);
            resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, color == current, name));
            if resp.clicked() {
                picked = Some(color);
                ui.close();
            }
            resp.on_hover_text(name).on_hover_cursor(egui::CursorIcon::PointingHand);
        }
    });
    picked
}

fn color_name(color: IdeaColor) -> &'static str {
    match color {
        IdeaColor::Yellow => tr("color.yellow"),
        IdeaColor::Coral => tr("color.coral"),
        IdeaColor::Blue => tr("color.blue"),
        IdeaColor::Violet => tr("color.violet"),
        IdeaColor::Teal => tr("color.teal"),
        IdeaColor::Pink => tr("color.pink"),
        IdeaColor::Green => tr("color.green"),
        IdeaColor::Gray => tr("color.gray"),
    }
}

fn load_detail(engine: &Engine, id: &str) -> Result<Detail, Error> {
    let tasks = engine.list_tasks(&TaskFilter {
        idea_id: Some(id.to_string()),
        ..Default::default()
    })?;
    let notes = engine.list_notes(&NoteFilter {
        idea_id: Some(id.to_string()),
        ..Default::default()
    })?;
    let attachments = engine.list_attachments(AttachmentTarget::Idea, id)?;
    let gone = |a: &&Attachment| {
        a.kind == AttachmentKind::File
            && !(planner_core::is_local_absolute_path(&a.location) && std::path::Path::new(&a.location).exists())
    };
    Ok(Detail {
        idea: engine.get_idea(id)?,
        tasks,
        notes,
        missing: attachments.iter().filter(gone).map(|a| a.id.clone()).collect(),
        attachments,
    })
}

/// A link or a file as a small clickable pill; a file that is gone is clay and says so.
pub(crate) fn attachment_chip(ui: &mut Ui, p: &Palette, a: &Attachment, missing: bool, actions: &mut Vec<Action>) {
    let (tone, label) = if missing {
        (Tone::Warn, format!("{} · {}", a.title, tr("attachments.missing")))
    } else {
        (Tone::Link, a.title.clone())
    };
    let hint = if missing {
        tr("attachments.missing_hint")
    } else {
        &a.location
    };
    if widgets::pill(ui, p, tone, &label, true).on_hover_text(hint).clicked() {
        match a.kind {
            AttachmentKind::Link => actions.push(Action::OpenUrl(a.location.clone())),
            AttachmentKind::File if !missing => actions.push(Action::OpenFile(a.location.clone())),
            AttachmentKind::File => {}
        }
    }
}

/// One attachment of the idea: the chip, its kind and place, and "Scoate" (removes only the reference).
fn attachment_row(ui: &mut Ui, p: &Palette, a: &Attachment, missing: bool, actions: &mut Vec<Action>) {
    ui.horizontal(|ui| {
        attachment_chip(ui, p, a, missing, actions);
        let kind = match a.kind {
            AttachmentKind::File => tr("attachments.kind_file"),
            AttachmentKind::Link => tr("attachments.kind_link"),
        };
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if widgets::button(ui, p, ButtonKind::Ghost, None, tr("attachments.remove")).clicked() {
                actions.push(Action::RemoveAttachment(a.id.clone()));
            }
            widgets::caption(ui, p, kind);
        });
    });
}

/// One row of the visible tree.
struct TreeRow {
    /// Index into `IdeasView::tree`.
    index: usize,
    depth: usize,
    expandable: bool,
    folded: bool,
    later_sibling: bool,
    /// Shown here through an extra parent (the idea's first parent is elsewhere).
    linked: bool,
}

struct TreeRowOut {
    row: egui::Response,
    toggled: bool,
    /// "+" was clicked.
    add: bool,
}

/// One tree row in the color of its theme: connector lines, a chevron or a dot, the title, a quiet word when it is
/// not active, and "+" for an idea below it.
fn tree_row(
    ui: &mut Ui,
    p: &Palette,
    idea: &Idea,
    row: &TreeRow,
    continues: &[bool; 3],
    selected: bool,
    label: Label,
) -> TreeRowOut {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), size::TREE_ROW), Sense::click());
    let corner = egui::CornerRadius::same(radius::ROW);
    if selected {
        ui.painter().rect_filled(rect, corner, label.soft);
    } else if resp.hovered() {
        ui.painter().rect_filled(rect, corner, p.selected.gamma_multiply(0.5));
    }
    let painter = ui.painter().with_clip_rect(rect);
    let cy = rect.center().y;
    let x_of = |depth: usize| rect.left() + space::S + size::TREE_BUTTON / 2.0 + depth as f32 * size::TREE_STEP;
    let line = egui::Stroke::new(1.0, p.hairline_strong);
    // Vertical lines of the ancestors that have later children, then this row's elbow.
    for level in 0..row.depth.saturating_sub(1) {
        if continues[level + 1] {
            painter.vline(x_of(level), rect.y_range(), line);
        }
    }
    let node_x = x_of(row.depth);
    let node_r = if row.expandable {
        size::TREE_BUTTON / 2.0
    } else {
        size::DOT
    };
    if row.depth > 0 {
        let parent_x = x_of(row.depth - 1);
        let bottom = if row.later_sibling { rect.bottom() } else { cy };
        painter.vline(parent_x, rect.top()..=bottom, line);
        painter.hline(parent_x..=node_x - node_r - 2.0, cy, line);
    }
    // A line from an expanded node down to its first child.
    if row.expandable && !row.folded {
        painter.vline(node_x, (cy + node_r)..=rect.bottom(), line);
    }

    let mut toggled = false;
    if row.expandable {
        let button = egui::Rect::from_center_size(egui::pos2(node_x, cy), Vec2::splat(size::TREE_BUTTON));
        let hit = ui.interact(button.expand(space::XS), resp.id.with("fold"), Sense::click());
        let glyph = if row.folded {
            Glyph::ChevronRight
        } else {
            Glyph::ChevronDown
        };
        icons::paint(&painter, button.center(), size::ICON, glyph, label.ink);
        let title = [("title", idea.title.as_str())];
        let name = if row.folded {
            trf("ideas.expand", &title)
        } else {
            trf("ideas.collapse", &title)
        };
        hit.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &name));
        widgets::focus_ring(ui, p, &hit, size::TREE_BUTTON as u8 / 2);
        toggled = hit.on_hover_cursor(egui::CursorIcon::PointingHand).clicked();
    } else {
        painter.circle_filled(egui::pos2(node_x, cy), node_r, label.ink);
    }

    // "+" at the right end, the same place on every row that can hold one more level.
    let mut right = rect.right() - space::XS;
    let mut add = false;
    if let Some(what) = below_label(idea.level).filter(|_| row.depth < 2) {
        let at = egui::Rect::from_min_size(
            egui::pos2(rect.right() - size::CONTROL_HEIGHT, rect.top()),
            Vec2::new(size::CONTROL_HEIGHT, rect.height()),
        );
        let hit = ui.interact(at, resp.id.with("add"), Sense::click());
        if hit.hovered() {
            painter.circle_filled(at.center(), size::TREE_BUTTON / 2.0 + 2.0, label.soft);
        }
        icons::paint(&painter, at.center(), size::ICON, Glyph::Plus, label.ink);
        let name = trf("ideas.add_in", &[("what", what), ("title", &idea.title)]);
        hit.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &name));
        widgets::focus_ring(ui, p, &hit, radius::CONTROL);
        add = hit
            .on_hover_text(&name)
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .clicked();
    }
    right -= size::CONTROL_HEIGHT;
    if row.linked {
        let at = egui::pos2(right - 7.0, cy);
        icons::paint(&painter, at, 14.0, Glyph::Link, p.muted);
        let spot = egui::Rect::from_center_size(at, Vec2::splat(16.0));
        ui.interact(spot, resp.id.with("linked"), Sense::hover())
            .on_hover_text(tr("ideas.linked_here"));
        right -= 22.0;
    }
    let tag = match idea.state {
        IdeaState::Active => "",
        IdeaState::Paused => tr("ideas.tag_paused"),
        IdeaState::Done => tr("ideas.tag_done"),
        IdeaState::Rejected => tr("ideas.tag_rejected"),
    };
    if !tag.is_empty() {
        let w = widgets::pill_width(&painter, tag).min(rect.width() * 0.45);
        widgets::paint_pill_fit(&painter, p, Tone::Muted, tag, right - w, cy, w);
        right -= w;
    }

    let title_font = if idea.level == IdeaLevel::Theme {
        FontId::new(text::BODY, fonts::semibold())
    } else {
        FontId::proportional(text::BODY)
    };
    let text_left = node_x + size::TREE_BUTTON / 2.0 + space::XS;
    let title_rect = egui::Rect::from_min_max(
        egui::pos2(text_left, rect.top()),
        egui::pos2(right.max(text_left), rect.bottom()),
    );
    let color = if idea.state == IdeaState::Rejected {
        p.muted
    } else {
        p.ink
    };
    widgets::cell_text(ui, resp.id.with("title"), title_rect, &idea.title, title_font, color);

    widgets::focus_ring(ui, p, &resp, radius::ROW);
    resp.widget_info(|| {
        let mut info = egui::WidgetInfo::selected(egui::Role::Button, true, selected, &idea.title);
        info.current_text_value = Some(tag.to_string());
        info
    });
    TreeRowOut {
        row: resp.on_hover_cursor(egui::CursorIcon::PointingHand),
        toggled,
        add,
    }
}

/// What one level below an idea is called; nothing goes below a topic.
fn below_label(level: IdeaLevel) -> Option<&'static str> {
    match level {
        IdeaLevel::Theme => Some(tr("ideas.add_subtheme")),
        IdeaLevel::Subtheme => Some(tr("ideas.add_topic")),
        IdeaLevel::Topic => None,
    }
}

/// The field a new idea is typed in, right where it will sit. Returns true when it was sent (Enter or "Adaugă").
fn new_idea_field(
    ui: &mut Ui,
    p: &Palette,
    depth: usize,
    color: egui::Color32,
    hint: &str,
    title: &mut String,
    close: &mut bool,
) -> bool {
    ui.add_space(space::XS);
    let mut sent = false;
    ui.horizontal(|ui| {
        ui.add_space(depth as f32 * size::TREE_STEP);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            sent = widgets::plus_button(ui, p, color, tr("common.add")).clicked();
            let resp = ui.add(
                egui::TextEdit::singleline(title)
                    .desired_width(f32::INFINITY)
                    .hint_text(hint),
            );
            resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::TextInput, true, tr("ideas.title_hint")));
            if resp.lost_focus() {
                sent |= ui.input(|i| i.key_pressed(egui::Key::Enter));
                *close |= ui.input(|i| i.key_pressed(egui::Key::Escape));
            } else if !resp.has_focus() && title.is_empty() {
                resp.request_focus();
            }
        });
    });
    ui.add_space(space::XS);
    sent && !title.trim().is_empty()
}

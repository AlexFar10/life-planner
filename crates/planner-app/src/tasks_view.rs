//! The "Task-uri" screen, seen two ways: by day, like a diary, or by theme, one colored block each. A task opens in
//! place and is changed on the spot. Like the other views it reads only in `reload` and reports [`Action`]s.

use chrono::NaiveDate;
use egui::{FontId, RichText, Ui};
use planner_core::{Engine, Error, Idea, Task, TaskFilter, TaskPatch, TaskPriority};

use crate::actions::{Action, ReportTarget};
use crate::buf::Buf;
use crate::catalog::Catalog;
use crate::dates;
use crate::i18n::{tr, trf};
use crate::icons::Glyph;
use crate::theme::tokens::{radius, size, space, text};
use crate::theme::{fonts, Palette};
use crate::widgets::{self, ButtonKind, Tone};

/// How much of the name of the idea fits beside a new task.
const MAX_IDEA_CHARS: usize = 28;

/// Tasks under one heading of the diary (indexes).
struct Day {
    title: String,
    /// The date under the name of the day.
    sub: String,
    late: bool,
    /// The rows say their own date: they are not all of one day.
    dated: bool,
    list: Vec<usize>,
}

pub struct TasksView {
    /// Every task, open and done; grouped when drawn (no database access while drawing).
    pub tasks: Vec<Task>,
    /// The search field in the header: keeps tasks whose title contains it.
    pub query: String,
    pub selected: Option<String>,
    pub done_open: bool,
    /// One block for each theme instead of the diary.
    pub by_theme: bool,
    /// The task being typed: at the top of the diary, or at the end of the block of a theme.
    add_text: String,
    add_idea: Option<String>,
    adding_to: Option<String>,
    /// Put the cursor in the field that adds.
    focus_add: bool,
    /// Bring the open row into view on the next frame (it was opened from another screen).
    reveal: bool,
    title_buf: Buf,
    description_buf: Buf,
    buffers_for: Option<String>,
}

impl Default for TasksView {
    fn default() -> Self {
        Self::new()
    }
}

impl TasksView {
    pub fn new() -> Self {
        Self {
            tasks: Vec::new(),
            query: String::new(),
            selected: None,
            done_open: false,
            by_theme: false,
            add_text: String::new(),
            add_idea: None,
            adding_to: None,
            focus_add: false,
            reveal: false,
            title_buf: Buf::default(),
            description_buf: Buf::default(),
            buffers_for: None,
        }
    }

    pub fn reload(&mut self, engine: &Engine) -> Result<(), Error> {
        self.tasks = engine.list_tasks(&TaskFilter::default())?;
        if self
            .selected
            .as_ref()
            .is_some_and(|id| !self.tasks.iter().any(|t| &t.id == id))
        {
            self.selected = None;
        }
        self.sync_buffers();
        Ok(())
    }

    fn selected_task(&self) -> Option<&Task> {
        let id = self.selected.as_ref()?;
        self.tasks.iter().find(|t| &t.id == id)
    }

    fn sync_buffers(&mut self) {
        let Some(task) = self.selected_task().cloned() else {
            self.buffers_for = None;
            return;
        };
        let same = self.buffers_for.as_deref() == Some(task.id.as_str());
        self.title_buf.sync(&task.title, !same);
        self.description_buf.sync(&task.description, !same);
        self.buffers_for = Some(task.id);
    }

    #[cfg(test)]
    pub fn title_text(&self) -> &str {
        &self.title_buf.text
    }

    /// What was typed into the open item and not saved yet, as the changes that save it. Values that are not
    /// valid (an empty title, half a date) are left out.
    pub fn pending(&self) -> Vec<Action> {
        let Some(task) = self.selected_task() else {
            return Vec::new();
        };
        let mut patch = TaskPatch::default();
        let title = self.title_buf.text.trim();
        if self.title_buf.dirty() && !title.is_empty() && title != task.title {
            patch.title = Some(title.to_string());
        }
        let description = self.description_buf.text.trim();
        if self.description_buf.dirty() && description != task.description {
            patch.description = Some(description.to_string());
        }
        if patch.title.is_none() && patch.description.is_none() {
            return Vec::new();
        }
        vec![Action::UpdateTask {
            id: task.id.clone(),
            patch,
        }]
    }

    pub fn select(&mut self, id: Option<String>) {
        self.selected = id;
        self.buffers_for = None;
        self.sync_buffers();
    }

    /// Opens a task asked for by another screen: nothing hides it, and the list scrolls to it.
    pub fn show(&mut self, id: String) {
        self.query.clear();
        self.done_open |= self.tasks.iter().any(|t| t.id == id && t.done_at.is_some());
        self.reveal = true;
        self.select(Some(id));
    }

    /// How many open tasks are late (for the badge in the sidebar).
    pub fn overdue_count(&self, today: NaiveDate) -> usize {
        self.tasks
            .iter()
            .filter(|t| t.done_at.is_none() && t.due_date.is_some_and(|d| dates::is_overdue(d, today)))
            .count()
    }

    /// By day or by theme, and beside it how much there is.
    pub fn view_choice(&mut self, ui: &mut Ui, p: &Palette, compact: bool, today: NaiveDate) {
        let labels = [tr("tasks.by_day"), tr("tasks.by_theme")];
        if let Some(n) = widgets::segmented(ui, p, &labels, usize::from(self.by_theme)) {
            self.by_theme = n == 1;
        }
        let open = self.tasks.iter().filter(|t| t.done_at.is_none()).count().to_string();
        if !compact {
            let count = match self.overdue_count(today) {
                0 => trf("tasks.count", &[("n", &open)]),
                1 => trf("tasks.count_late_one", &[("n", &open)]),
                late => trf("tasks.count_late", &[("n", &open), ("late", &late.to_string())]),
            };
            widgets::caption(ui, p, &count);
        }
    }

    /// Cmd+N: the cursor goes in the field at the top of the diary.
    pub fn start_adding(&mut self) {
        self.by_theme = false;
        self.focus_add = true;
    }

    /// What the search lets through: the open tasks by day (undated last) and priority, and the finished ones.
    fn found(&self) -> (Vec<usize>, Vec<usize>) {
        let needle = self.query.trim().to_lowercase();
        let hit = |t: &Task| {
            [&t.title, &t.description]
                .iter()
                .any(|x| x.to_lowercase().contains(&needle))
        };
        let shown = (0..self.tasks.len()).filter(|&n| hit(&self.tasks[n]));
        let (mut open, mut done): (Vec<usize>, Vec<usize>) = shown.partition(|&n| self.tasks[n].done_at.is_none());
        open.sort_by_key(|&n| {
            let t = &self.tasks[n];
            (
                t.due_date.is_none(),
                t.due_date,
                priority_rank(t.priority),
                t.created_at.clone(),
            )
        });
        done.sort_by_key(|&n| std::cmp::Reverse(self.tasks[n].done_at.clone()));
        (open, done)
    }

    /// Late, then each day of the week ahead that has something, then what is further and what has no day.
    fn days(&self, open: &[usize], today: NaiveDate) -> Vec<Day> {
        let ahead = |n: &usize| self.tasks[*n].due_date.map(|d| (d - today).num_days());
        let pick = |keep: &dyn Fn(Option<i64>) -> bool| open.iter().copied().filter(|n| keep(ahead(n))).collect();
        let week = planner_core::DUE_SOON_DAYS;
        let mut days = vec![Day {
            title: tr("tasks.group_overdue").to_string(),
            sub: String::new(),
            late: true,
            dated: true,
            list: pick(&|d| d.is_some_and(|d| d < 0)),
        }];
        for n in 0..week {
            let day = today + chrono::Duration::days(n);
            days.push(Day {
                title: dates::day_heading(day, today),
                sub: dates::long_day_month(day),
                late: false,
                dated: false,
                list: pick(&|d| d == Some(n)),
            });
        }
        days.push(Day {
            title: tr("tasks.group_later").to_string(),
            sub: String::new(),
            late: false,
            dated: true,
            list: pick(&|d| d.is_some_and(|d| d >= week)),
        });
        days.push(Day {
            title: tr("tasks.group_someday").to_string(),
            sub: tr("tasks.no_due").to_string(),
            late: false,
            dated: false,
            list: pick(&|d| d.is_none()),
        });
        days.retain(|d| !d.list.is_empty());
        days
    }

    pub fn ui(&mut self, ui: &mut Ui, p: &Palette, catalog: &Catalog, today: NaiveDate, actions: &mut Vec<Action>) {
        let (open, done) = self.found();
        egui::ScrollArea::vertical()
            .id_salt("tasks_list")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                if self.by_theme {
                    self.themes(ui, p, catalog, today, &open, actions);
                } else {
                    ui.set_max_width(size::LIST_WIDTH.min(ui.available_width()));
                    self.add_field(ui, p, catalog, actions);
                    for day in self.days(&open, today) {
                        self.day(ui, p, catalog, today, &day, actions);
                    }
                }
                if open.is_empty() {
                    widgets::empty_detail(ui, p, tr("tasks.none"));
                }
                if done.is_empty() {
                    return;
                }
                ui.set_max_width(size::LIST_WIDTH.min(ui.available_width()));
                ui.add_space(space::S);
                let toggle = if self.done_open {
                    trf("tasks.done_hide", &[("n", &done.len().to_string())])
                } else {
                    trf("tasks.done_show", &[("n", &done.len().to_string())])
                };
                if widgets::button(ui, p, ButtonKind::Ghost, None, &toggle).clicked() {
                    self.done_open = !self.done_open;
                }
                if self.done_open {
                    self.rows(ui, p, catalog, today, &done, &Side::Card, actions);
                }
            });
    }

    /// The field at the top: what there is to do, and the idea it goes under.
    fn add_field(&mut self, ui: &mut Ui, p: &Palette, catalog: &Catalog, actions: &mut Vec<Action>) {
        if self.add_idea.as_ref().is_none_or(|i| catalog.get(i).is_none()) {
            let general = catalog.get(planner_core::DEFAULT_IDEA_ID);
            self.add_idea = general.or(catalog.ideas.first()).map(|i| i.id.clone());
        }
        let focus = std::mem::take(&mut self.focus_add);
        egui::Frame::new()
            .fill(p.surface)
            .corner_radius(egui::CornerRadius::same(radius::PILL))
            .inner_margin(egui::Margin::same(space::XS as i8))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    let clicked = widgets::plus_button(ui, p, p.accent, tr("tasks.add")).clicked();
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.add_space(space::S);
                        self.idea_choice(ui, p, catalog);
                        let resp = self.typing(ui, focus);
                        let entered = resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                        if clicked || entered {
                            resp.request_focus();
                            if let Some(idea) = self.add_idea.clone() {
                                self.add(idea, actions);
                            }
                        }
                    });
                });
            });
    }

    /// The idea of the new task, in its color; the menu has them all, as the tree does.
    fn idea_choice(&mut self, ui: &mut Ui, p: &Palette, catalog: &Catalog) {
        let Some(id) = self.add_idea.clone() else { return };
        ui.scope(|ui| {
            let mut shown: String = catalog.title(&id).chars().take(MAX_IDEA_CHARS).collect();
            if shown.len() < catalog.title(&id).len() {
                shown.push('…');
            }
            let button = widgets::value_button(ui, p, tr("tasks.add_under"), &shown);
            widgets::menu(&button, egui::Id::NULL.with("task_add_idea"), |ui| {
                egui::ScrollArea::vertical()
                    .max_height(size::LABEL_LIST)
                    .show(ui, |ui| {
                        for idea in &catalog.ideas {
                            let name = catalog.breadcrumb(&idea.id);
                            if widgets::menu_row(ui, p, None, &name, idea.id == id).clicked() {
                                self.add_idea = Some(idea.id.clone());
                                self.focus_add = true;
                            }
                        }
                    });
            });
        });
    }

    fn typing(&mut self, ui: &mut Ui, focus: bool) -> egui::Response {
        let resp = ui.add(
            egui::TextEdit::singleline(&mut self.add_text)
                .id(egui::Id::NULL.with("task_add_field"))
                .desired_width(f32::INFINITY)
                .min_size(egui::Vec2::new(0.0, size::CONTROL_HEIGHT))
                .align(egui::Align2::LEFT_CENTER)
                .frame(egui::Frame::NONE)
                .hint_text(tr("add.hint_task")),
        );
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::TextInput, true, tr("add.hint_task")));
        if focus {
            resp.request_focus();
        }
        resp
    }

    fn add(&mut self, idea: String, actions: &mut Vec<Action>) {
        let title = std::mem::take(&mut self.add_text).trim().to_string();
        if !title.is_empty() {
            actions.push(Action::AddToIdea {
                idea,
                note: false,
                title,
            });
        }
    }

    fn day(
        &mut self,
        ui: &mut Ui,
        p: &Palette,
        catalog: &Catalog,
        today: NaiveDate,
        day: &Day,
        actions: &mut Vec<Action>,
    ) {
        ui.spacing_mut().item_spacing.y = space::XS;
        ui.add_space(space::S);
        let head = |ui: &mut Ui| {
            let ink = if day.late { p.warn_ink } else { p.ink };
            let title = RichText::new(&day.title).font(FontId::new(text::TITLE, fonts::display()));
            ui.add(egui::Label::new(title.color(ink)).selectable(false));
            if !day.sub.is_empty() {
                widgets::caption(ui, p, &day.sub);
            }
        };
        let side = if day.dated { Side::IdeaAndDay } else { Side::Idea };
        if ui.available_width() >= size::DAY_BESIDE_FROM {
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                let column = egui::Layout::top_down(egui::Align::Min);
                ui.allocate_ui_with_layout(egui::Vec2::new(size::DAY_HEAD, 0.0), column, |ui| {
                    ui.set_width(size::DAY_HEAD);
                    ui.spacing_mut().item_spacing.y = 0.0;
                    ui.add_space(space::XS);
                    head(ui);
                });
                let rest = egui::Vec2::new(ui.available_width(), 0.0);
                ui.allocate_ui_with_layout(rest, column, |ui| {
                    self.rows(ui, p, catalog, today, &day.list, &side, actions);
                });
            });
        } else {
            head(ui);
            self.rows(ui, p, catalog, today, &day.list, &side, actions);
        }
        ui.add_space(space::S);
        let line = ui.available_rect_before_wrap();
        let stroke = egui::Stroke::new(1.0, p.hairline);
        ui.painter().hline(line.x_range(), line.top(), stroke);
        ui.add_space(space::XS);
    }

    /// One block for each theme that has something to do, in two columns where they fit; the theme with the
    /// nearest day comes first.
    fn themes(
        &mut self,
        ui: &mut Ui,
        p: &Palette,
        catalog: &Catalog,
        today: NaiveDate,
        open: &[usize],
        actions: &mut Vec<Action>,
    ) {
        let mut blocks: Vec<(Option<&Idea>, Vec<usize>)> = Vec::new();
        for &n in open {
            let theme = self.tasks[n].idea_ids.iter().find_map(|i| catalog.theme(i));
            let id = theme.map(|t| &t.id);
            match blocks.iter_mut().find(|(t, _)| t.map(|t| &t.id) == id) {
                Some((_, list)) => list.push(n),
                None => blocks.push((theme, vec![n])),
            }
        }
        ui.spacing_mut().item_spacing = egui::Vec2::splat(space::L);
        if widgets::is_narrow(ui) {
            for (theme, list) in &blocks {
                self.theme(ui, p, catalog, today, *theme, list, actions);
            }
            return;
        }
        ui.columns(2, |cols| {
            // Each block goes where there is less so far (a heading and "+" count as two rows).
            let mut rows = [0, 0];
            for (theme, list) in &blocks {
                let n = usize::from(rows[1] < rows[0]);
                rows[n] += list.len() + 2;
                self.theme(&mut cols[n], p, catalog, today, *theme, list, actions);
            }
        });
    }

    #[allow(clippy::too_many_arguments)]
    fn theme(
        &mut self,
        ui: &mut Ui,
        p: &Palette,
        catalog: &Catalog,
        today: NaiveDate,
        theme: Option<&Idea>,
        list: &[usize],
        actions: &mut Vec<Action>,
    ) {
        let label = p.label(theme.and_then(|t| t.color).unwrap_or(planner_core::IdeaColor::Gray));
        egui::Frame::new()
            .fill(label.soft)
            .corner_radius(egui::CornerRadius::same(radius::CARD))
            .inner_margin(egui::Margin::same(space::S as i8))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.spacing_mut().item_spacing.y = space::XS;
                ui.horizontal(|ui| {
                    ui.add_space(space::S);
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.add_space(space::S);
                        widgets::static_label(ui, &list.len().to_string(), FontId::proportional(text::BODY), p.ink_2);
                        ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                            let name = theme.map_or(tr("tasks.no_theme"), |t| t.title.as_str());
                            let title = RichText::new(name).font(FontId::new(text::TITLE, fonts::display()));
                            ui.add(egui::Label::new(title.color(label.ink)).truncate().selectable(false));
                        });
                    });
                });
                self.rows(ui, p, catalog, today, list, &Side::Day, actions);
                let Some(theme) = theme else { return };
                ui.horizontal(|ui| {
                    ui.add_space(space::S);
                    if self.adding_to.as_ref() != Some(&theme.id) {
                        let add = trf("tasks.add_to", &[("title", &theme.title)]);
                        let clicked = widgets::plus_line(ui, p, label.ink, tr("add.task"), &add).clicked();
                        if clicked {
                            self.adding_to = Some(theme.id.clone());
                            self.focus_add = true;
                        }
                        return;
                    }
                    ui.add_space(size::ICON + space::S);
                    let focus = std::mem::take(&mut self.focus_add);
                    let resp = self.typing(ui, focus);
                    if resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                        // The field stays for the next one; Enter with nothing typed closes it.
                        if self.add_text.trim().is_empty() {
                            self.adding_to = None;
                        } else {
                            resp.request_focus();
                            self.add(theme.id.clone(), actions);
                        }
                    } else if resp.lost_focus() && self.add_text.trim().is_empty() {
                        self.adding_to = None;
                    }
                });
            });
    }

    #[allow(clippy::too_many_arguments)]
    fn rows(
        &mut self,
        ui: &mut Ui,
        p: &Palette,
        catalog: &Catalog,
        today: NaiveDate,
        list: &[usize],
        side: &Side,
        actions: &mut Vec<Action>,
    ) {
        for &n in list {
            let Some(task) = self.tasks.get(n) else { continue };
            let open = self.selected.as_deref() == Some(task.id.as_str());
            if open && std::mem::take(&mut self.reveal) {
                ui.scroll_to_cursor(Some(egui::Align::Center));
            }
            let task = task.clone();
            // Opening a task gives it a ground of its own, and everything in it is changed on the spot.
            let clicked = if open {
                let fill = if *side == Side::Day { p.surface } else { p.selected };
                widgets::ground(ui, fill, |ui| self.open_card(ui, p, catalog, today, &task, actions))
            } else if *side == Side::Card {
                widgets::card_row(ui, p, false, |ui| task_row(ui, p, catalog, &task, today, None, actions))
            } else {
                task_line(ui, p, catalog, &task, today, side, actions)
            };
            if clicked {
                actions.extend(self.pending());
                self.select((!open).then(|| task.id.clone()));
            }
        }
    }

    /// The open card: the title and a few words to type in, one line of choices, where it belongs. What is needed
    /// less often is behind "⋯". Returns true when it was closed.
    fn open_card(
        &mut self,
        ui: &mut Ui,
        p: &Palette,
        catalog: &Catalog,
        today: NaiveDate,
        task: &Task,
        actions: &mut Vec<Action>,
    ) -> bool {
        let patch = |patch: TaskPatch| Action::UpdateTask {
            id: task.id.clone(),
            patch,
        };
        let mut close = false;
        ui.horizontal(|ui| {
            ui.set_height(size::ITEM_ROW);
            ui.spacing_mut().item_spacing.x = 0.0;
            ui.add_space(space::S);
            let (lead, resp) = ui.allocate_exact_size(egui::Vec2::splat(size::ICON), egui::Sense::hover());
            tick(
                ui,
                p,
                lead.expand(space::XS),
                resp.id.with("check"),
                task,
                ink_of(p, catalog, task),
                actions,
            );
            ui.add_space(space::S);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.add_space(space::S);
                close = widgets::icon_button(ui, p, Glyph::Close, tr("tasks.close")).clicked();
                widgets::more_menu(ui, p, "task_more", tr("tasks.more"), |ui| {
                    task_menu(ui, p, catalog, task, actions);
                });
                let title = ui.add(
                    egui::TextEdit::singleline(&mut self.title_buf.text)
                        .font(FontId::new(text::BODY, fonts::medium()))
                        .desired_width(f32::INFINITY)
                        .min_size(egui::Vec2::new(0.0, size::CONTROL_HEIGHT))
                        .align(egui::Align2::LEFT_CENTER)
                        .margin(egui::Margin::ZERO)
                        .frame(egui::Frame::NONE)
                        .hint_text(tr("tasks.field_title")),
                );
                title.widget_info(|| egui::WidgetInfo::labeled(egui::Role::TextInput, true, tr("tasks.field_title")));
                if widgets::committed(&title) {
                    let typed = self.title_buf.text.trim().to_string();
                    if typed.is_empty() {
                        self.title_buf.reset(&task.title);
                    } else if typed != task.title {
                        actions.push(patch(TaskPatch {
                            title: Some(typed),
                            ..Default::default()
                        }));
                    }
                }
            });
        });
        widgets::under_row(ui, |ui| {
            let about = ui.add(
                egui::TextEdit::multiline(&mut self.description_buf.text)
                    .desired_rows(1)
                    .desired_width(f32::INFINITY)
                    .margin(egui::Margin::ZERO)
                    .frame(egui::Frame::NONE)
                    .hint_text(tr("tasks.description_hint")),
            );
            let name = tr("tasks.field_description");
            about.widget_info(|| egui::WidgetInfo::labeled(egui::Role::TextInput, true, name));
            let typed = self.description_buf.text.trim();
            if widgets::committed(&about) && typed != task.description {
                actions.push(patch(TaskPatch {
                    description: Some(typed.to_string()),
                    ..Default::default()
                }));
            }
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = space::L;
                let none = tr("tasks.no_due");
                let shown = task.due_date.map_or(none.to_string(), |d| dates::due_label(d, today));
                let field = tr("tasks.field_due");
                if let Some(due) =
                    crate::datepicker::date_choice(ui, p, field, &shown, task.due_date, today, Some(none))
                {
                    actions.push(patch(TaskPatch {
                        due_date: Some(due),
                        ..Default::default()
                    }));
                }
                let labels: Vec<&str> = PRIORITIES.iter().map(|x| priority_label(*x)).collect();
                let current = PRIORITIES.iter().position(|x| *x == task.priority).unwrap_or(1);
                let field = tr("tasks.priority_label");
                if let Some(n) = widgets::choice(ui, p, "task_priority", field, &labels, current) {
                    actions.push(patch(TaskPatch {
                        priority: Some(PRIORITIES[n]),
                        ..Default::default()
                    }));
                }
            });
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = space::L;
                widgets::idea_pills(ui, p, catalog, &task.idea_ids, actions);
                for note in catalog.notes_for(planner_core::LinkKind::Task, &task.id) {
                    if widgets::pill(ui, p, Tone::Link, &note.title, true).clicked() {
                        actions.push(Action::GoToNote(note.id.clone()));
                    }
                }
                if let Some(link) = task.code_link.as_deref() {
                    if !is_web_link(link) {
                        widgets::caption(ui, p, link);
                    } else if widgets::pill(ui, p, Tone::Link, tr("tasks.open_link"), true).clicked() {
                        actions.push(Action::OpenUrl(link.to_string()));
                    }
                }
            });
        });
        close
    }
}

/// What a task says at its right edge: what the heading above it does not.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Side {
    Idea,
    IdeaAndDay,
    Day,
    /// The row used on the other screens, on a card.
    Card,
}

/// An open task as one line. Returns true when it was clicked.
fn task_line(
    ui: &mut Ui,
    p: &Palette,
    catalog: &Catalog,
    task: &Task,
    today: NaiveDate,
    side: &Side,
    actions: &mut Vec<Action>,
) -> bool {
    let ink = ink_of(p, catalog, task);
    let due = task.due_date.map(|d| {
        let late = dates::is_overdue(d, today);
        // Under "Întârziate" only by how much.
        let short = late && *side == Side::IdeaAndDay;
        let shown = if short {
            dates::days_phrase((today - d).num_days())
        } else {
            dates::due_label(d, today)
        };
        (shown, late)
    });
    let idea = task.idea_ids.iter().find(|i| catalog.get(i).is_some());
    let mut texts = Vec::new();
    if task.priority == TaskPriority::High {
        texts.push((tr("tasks.meta_priority_high"), p.muted));
    }
    if let (Some((due, late)), true) = (&due, *side != Side::Idea) {
        texts.push((due.as_str(), if *late { p.warn_ink } else { p.muted }));
    }
    if let (Some(idea), true) = (idea, *side != Side::Day) {
        texts.push((catalog.title(idea), ink));
    }
    let row = widgets::line_row(ui, p, &task.title, &texts);
    let ticked = tick(ui, p, row.lead, row.resp.id.with("check"), task, ink, actions);
    row.resp.clicked() && !ticked
}

/// "⋯" of an open task.
fn task_menu(ui: &mut Ui, p: &Palette, catalog: &Catalog, task: &Task, actions: &mut Vec<Action>) {
    let mut row = |ui: &mut Ui, label: &str, action: Action| {
        if widgets::menu_row(ui, p, None, label, false).clicked() {
            actions.push(action);
        }
    };
    let id = || task.id.clone();
    row(ui, tr("tasks.add_idea"), Action::PickTaskIdea(id()));
    if task.idea_ids.len() > 1 {
        for idea in &task.idea_ids {
            let label = trf("tasks.leave_idea", &[("title", catalog.title(idea))]);
            let action = Action::UnlinkTask {
                task: id(),
                idea: idea.clone(),
            };
            row(ui, &label, action);
        }
    }
    row(ui, tr("tasks.code_link"), Action::EditCodeLink(id()));
    row(ui, tr("report.field"), Action::PickCategory(ReportTarget::Task, id()));
    ui.separator();
    row(ui, tr("menu.archive"), Action::ArchiveTask(id()));
}

/// The color of the theme a task belongs to.
fn ink_of(p: &Palette, catalog: &Catalog, task: &Task) -> egui::Color32 {
    let idea = task.idea_ids.iter().find(|i| catalog.get(i).is_some());
    p.label(idea.map_or(planner_core::IdeaColor::Gray, |i| catalog.color(i)))
        .ink
}

/// The circle that ticks a task. Returns true when it was clicked.
fn tick(
    ui: &mut Ui,
    p: &Palette,
    rect: egui::Rect,
    id: egui::Id,
    task: &Task,
    ink: egui::Color32,
    actions: &mut Vec<Action>,
) -> bool {
    let done = task.done_at.is_some();
    let title = [("title", task.title.as_str())];
    let label = if done {
        trf("tasks.check_reopen", &title)
    } else {
        trf("tasks.check_done", &title)
    };
    let clicked = widgets::check_at(ui, p, rect, id, done, &label, ink).clicked();
    if clicked {
        actions.push(if done {
            Action::ReopenTask(task.id.clone())
        } else {
            Action::CompleteTask(task.id.clone())
        });
    }
    clicked
}

pub fn is_web_link(link: &str) -> bool {
    link.starts_with("https://") || link.starts_with("http://")
}

/// One task row, the same wherever tasks are listed: the circle ticks it, the title opens it. Returns true when
/// the row itself was clicked.
pub(crate) fn task_row(
    ui: &mut Ui,
    p: &Palette,
    catalog: &Catalog,
    task: &Task,
    today: NaiveDate,
    // The idea whose page the row stands on: its name is not said again.
    under: Option<&str>,
    actions: &mut Vec<Action>,
) -> bool {
    let done = task.done_at.is_some();
    let idea = task.idea_ids.iter().find(|i| catalog.get(i).is_some());
    let ink = ink_of(p, catalog, task);
    let mut meta = Vec::new();
    if task.idea_ids.len() > 1 {
        meta.push(format!("+{}", task.idea_ids.len() - 1));
    }
    if task.priority == TaskPriority::High && !done {
        meta.push(tr("tasks.meta_priority_high").to_string());
    }
    // On the right only the date; clay when it has passed.
    let due = task.due_date.filter(|_| !done);
    let due_label = due.map(|d| dates::due_label(d, today)).unwrap_or_default();
    // In a narrow card (columns) the day goes under the title, which keeps the room for its words.
    let narrow = ui.available_width() < size::TASK_NARROW;
    if narrow && !due_label.is_empty() {
        meta.push(due_label.clone());
    }
    let tags = match due.filter(|_| !narrow) {
        Some(d) if dates::is_overdue(d, today) => vec![(Tone::Warn, due_label.as_str())],
        Some(_) => vec![(Tone::Muted, due_label.as_str())],
        None => Vec::new(),
    };
    let meta = meta.join(" · ");
    let row = widgets::item_row(
        ui,
        p,
        &widgets::ItemRow {
            title: &task.title,
            label: idea
                .filter(|_| under.is_none_or(|u| !task.idea_ids.iter().any(|t| t == u)))
                .map(|i| (catalog.title(i), ink)),
            meta: &meta,
            tags,
            selected: false,
            lead: size::ICON + space::S,
            done,
        },
    );
    // The check circle, registered after the row so it wins the click.
    let ticked = tick(ui, p, row.lead, row.resp.id.with("check"), task, ink, actions);
    row.resp.clicked() && !ticked
}

pub const PRIORITIES: [TaskPriority; 3] = [TaskPriority::High, TaskPriority::Medium, TaskPriority::Low];

pub fn priority_label(priority: TaskPriority) -> &'static str {
    match priority {
        TaskPriority::High => tr("tasks.priority_high"),
        TaskPriority::Medium => tr("tasks.priority_medium"),
        TaskPriority::Low => tr("tasks.priority_low"),
    }
}

/// Smaller sorts first: high, medium, low.
fn priority_rank(priority: TaskPriority) -> u8 {
    match priority {
        TaskPriority::High => 0,
        TaskPriority::Medium => 1,
        TaskPriority::Low => 2,
    }
}

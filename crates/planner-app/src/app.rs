//! The app shell: sidebar, top bar, the selected screen, dialogs and toasts.

use chrono::NaiveDate;
use egui::{Align, FontId, Layout, Margin, RichText, Sense, Stroke, Ui, Vec2};
use planner_core::{Engine, Error, IdeaLevel, IdeaPatch, LabelChange, LinkKind, NewNote, NotePatch, TaskPatch};

use crate::actions::{Action, ArchiveKind, ReportTarget};
use crate::archive_view::ArchiveView;
use crate::catalog::Catalog;
use crate::dates;
use crate::i18n::{tr, trf};
use crate::icons::{self, Glyph};
use crate::ideas_view::IdeasView;
use crate::notes_view::NotesView;
use crate::settings;
use crate::tasks_view::TasksView;
use crate::theme::tokens::{radius, size, space, text, POLL_SECONDS, SCRIM, TOAST_SECONDS};
use crate::theme::{self, fonts, Palette, ThemeMode};
use crate::today_view::TodayView;
use crate::trips_view::TripsView;
use crate::update::{State, Updater};
use crate::widgets::{self, ButtonKind};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    Today,
    Ideas,
    Notes,
    Tasks,
    Trips,
    Archive,
    /// Apart from the others, at the bottom of the sidebar.
    Settings,
}

impl Tab {
    pub const ALL: [Tab; 6] = [Tab::Today, Tab::Ideas, Tab::Notes, Tab::Tasks, Tab::Trips, Tab::Archive];

    fn label(self) -> &'static str {
        match self {
            Tab::Today => tr("tab.today"),
            Tab::Ideas => tr("tab.ideas"),
            Tab::Notes => tr("tab.notes"),
            Tab::Tasks => tr("tab.tasks"),
            Tab::Trips => tr("tab.trips"),
            Tab::Archive => tr("tab.archive"),
            Tab::Settings => tr("settings.title"),
        }
    }

    fn glyph(self) -> Glyph {
        match self {
            Tab::Today => Glyph::Today,
            Tab::Ideas => Glyph::Ideas,
            Tab::Notes => Glyph::Notes,
            Tab::Tasks => Glyph::Tasks,
            Tab::Trips => Glyph::Trips,
            Tab::Archive => Glyph::Archive,
            Tab::Settings => Glyph::Settings,
        }
    }
}

/// How many rows the "link a note" dialog shows; typing narrows them.
const MAX_TO_LINK: usize = 6;

#[derive(Clone)]
enum Dialog {
    Rename {
        id: String,
        title: String,
        fresh: bool,
    },
    Split {
        id: String,
        level: IdeaLevel,
        titles: Vec<String>,
        fresh: bool,
    },
    ConfirmArchive {
        id: String,
        title: String,
    },
    NewTask {
        title: String,
        description: String,
        idea: Option<String>,
        due_text: String,
        fresh: bool,
    },
    TaskIdea {
        id: String,
        idea: Option<String>,
    },
    CodeLink {
        id: String,
        link: String,
        fresh: bool,
    },
    Category {
        target: ReportTarget,
        id: String,
        category: Option<planner_core::ReportCategory>,
    },
    /// Search among the notes that exist and link one to an idea.
    LinkNote {
        idea: String,
        query: String,
        picked: Option<String>,
        fresh: bool,
    },
    AddParent {
        idea: String,
        parent: Option<String>,
    },
    NewAttachment {
        target: planner_core::AttachmentTarget,
        target_id: String,
        link: bool,
        title: String,
        location: String,
        fresh: bool,
    },
    ConfirmRemoveAttachment {
        id: String,
        title: String,
    },
    /// Archive (tasks, trips) or remove for good (anything in the archive): always asked first.
    ConfirmItem {
        delete: bool,
        kind: ArchiveKind,
        id: String,
        title: String,
    },
    ConfirmArchiveNote {
        id: String,
        title: String,
    },
    NewTrip {
        title: String,
        fresh: bool,
    },
    /// The list of labels. Nothing changes before "Salvează".
    Labels {
        rows: Vec<LabelRow>,
        new: String,
    },
}

#[derive(Clone)]
struct LabelRow {
    /// Empty for one just added.
    name: String,
    text: String,
    notes: usize,
    delete: bool,
}

impl LabelRow {
    fn change(&self) -> Option<LabelChange> {
        let to = self.text.trim().to_string();
        match (self.name.is_empty(), self.delete) {
            (true, true) => None,
            (true, false) => Some(LabelChange::Add(to)),
            (false, true) => Some(LabelChange::Delete(self.name.clone())),
            (false, false) => (to != self.name).then(|| LabelChange::Rename {
                from: self.name.clone(),
                to,
            }),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
enum Undo {
    Unarchive(String),
    Reopen(String),
    /// Gives an idea its next step back.
    NextStep(String, String),
}

pub(crate) struct Toast {
    text: String,
    undo: Option<Undo>,
    until: f64,
}

pub struct PlannerApp {
    pub engine: Engine,
    pub today: NaiveDate,
    fixed_today: bool,
    pub tab: Tab,
    pub catalog: Catalog,
    pub ideas: IdeasView,
    pub tasks: TasksView,
    pub activities: crate::report_view::ActivitiesWindow,
    /// Tests set this: exports go straight into this folder instead of asking where to save.
    pub export_dir: Option<std::path::PathBuf>,
    pub notes: NotesView,
    pub trips: TripsView,
    pub archive: ArchiveView,
    pub today_view: TodayView,
    /// Web addresses handed to the system browser (recorded so tests can check them).
    pub opened_urls: Vec<String>,
    data_version: i64,
    last_poll: f64,
    pub(crate) toasts: Vec<Toast>,
    dialog: Option<Dialog>,
    /// The last Engine call was refused; a dialog then stays open with what was typed.
    refused: bool,
    now: f64,
    pub(crate) theme_mode: ThemeMode,
    pub(crate) lang: crate::i18n::Lang,
    /// Where the choices are kept, and the database itself (neither in the tests).
    settings_path: Option<std::path::PathBuf>,
    pub(crate) db_path: Option<std::path::PathBuf>,
    pub(crate) check_updates: bool,
    pub(crate) checked_on: Option<NaiveDate>,
    pub(crate) updater: Updater,
    /// The search on Azi looks through everything; its hits are shown in a dropdown.
    pub global_query: String,
    global_hits: Vec<planner_core::SearchHit>,
    global_searched: String,
    /// Cmd+F was pressed: the search field of the screen takes the keyboard.
    focus_search: bool,
}

impl PlannerApp {
    /// `today = Some(..)` pins the date (tests); otherwise the system date is read once per frame.
    pub fn build(ctx: &egui::Context, engine: Engine, today: Option<NaiveDate>, mode: ThemeMode) -> Self {
        theme::install(ctx);
        theme::apply_mode(ctx, mode);
        let mut app = Self {
            engine,
            today: today.unwrap_or_else(|| chrono::Local::now().date_naive()),
            fixed_today: today.is_some(),
            tab: Tab::Ideas,
            catalog: Catalog::default(),
            ideas: IdeasView::new(),
            tasks: TasksView::new(),
            notes: NotesView::new(),
            trips: TripsView::new(),
            archive: ArchiveView::new(),
            activities: crate::report_view::ActivitiesWindow::default(),
            export_dir: None,
            today_view: TodayView::new(),
            opened_urls: Vec::new(),
            data_version: 0,
            last_poll: 0.0,
            toasts: Vec::new(),
            dialog: None,
            refused: false,
            now: 0.0,
            theme_mode: mode,
            lang: crate::i18n::lang(),
            settings_path: None,
            db_path: None,
            check_updates: false,
            checked_on: None,
            updater: Updater::default(),
            global_query: String::new(),
            global_hits: Vec::new(),
            global_searched: String::new(),
            focus_search: false,
        };
        app.data_version = app.engine.data_version().unwrap_or(0);
        app.reload_all();
        app
    }

    /// The files of a real run: without them, in the tests, nothing is kept and nothing goes online.
    pub fn with_files(
        mut self,
        db: std::path::PathBuf,
        settings: Option<std::path::PathBuf>,
        saved: Option<settings::Saved>,
    ) -> Self {
        (self.db_path, self.settings_path) = (Some(db), settings);
        if let Some(saved) = saved {
            (self.check_updates, self.checked_on) = (saved.check_updates, saved.checked_on);
            self.updater = Updater::here();
        }
        self
    }

    pub(crate) fn set_theme_mode(&mut self, ctx: &egui::Context, mode: ThemeMode) {
        self.theme_mode = mode;
        theme::apply_mode(ctx, mode);
        self.save_settings();
    }

    pub(crate) fn set_check_updates(&mut self, on: bool) {
        self.check_updates = on;
        self.save_settings();
    }

    /// Asked for by the user, or once a day.
    pub(crate) fn look_for_update(&mut self, ctx: &egui::Context) {
        self.checked_on = Some(self.today);
        self.save_settings();
        self.updater.check(ctx);
    }

    pub(crate) fn set_language(&mut self, lang: crate::i18n::Lang) {
        self.lang = lang;
        crate::i18n::set_lang(lang);
        // Rows keep words ("Articol", "ieri") in the language they were built in.
        self.reload_all();
        self.save_settings();
    }

    fn save_settings(&self) {
        let saved = settings::Saved {
            theme: Some(self.theme_mode),
            lang: Some(self.lang),
            check_updates: self.check_updates,
            checked_on: self.checked_on,
        };
        if let Some(path) = &self.settings_path {
            if let Err(e) = settings::save(path, &saved) {
                eprintln!("{}: {e}", path.display());
            }
        }
    }

    #[cfg(test)]
    pub fn global_hits_for_tests(&self) -> &[planner_core::SearchHit] {
        &self.global_hits
    }

    fn toast(&mut self, text: String, undo: Option<Undo>) {
        self.toasts.push(Toast {
            text,
            undo,
            until: self.now + TOAST_SECONDS,
        });
    }

    /// Reads everything the screens show, once. Called after each change, on navigation and when another
    /// program changed the database; never while drawing.
    pub fn reload_all(&mut self) {
        if let Err(e) = self.try_reload_all() {
            self.toast(error_text(&e), None);
        }
    }

    fn try_reload_all(&mut self) -> Result<(), Error> {
        self.catalog = Catalog::load(&self.engine)?;
        self.ideas.reload(&self.engine)?;
        self.tasks.reload(&self.engine)?;
        self.notes.reload(&self.engine)?;
        self.trips.reload(&self.engine)?;
        self.archive.reload(&self.engine)?;
        self.today_view.reload(&self.engine, self.today)?;
        if self.activities.open {
            let (from, to) = self.activities.period;
            self.activities.list = self.engine.list_activities(from, to)?;
        }
        Ok(())
    }

    /// Re-reads everything when another program wrote to the database since the last look.
    /// Text the user is typing is kept (see `Buf`). Returns true when a reload happened.
    pub fn refresh_if_changed(&mut self) -> bool {
        match self.engine.data_version() {
            Ok(v) if v != self.data_version => {
                self.data_version = v;
                self.reload_all();
                true
            }
            _ => false,
        }
    }

    fn overdue_badge(&self) -> usize {
        self.tasks.overdue_count(self.today)
    }

    /// Runs one Engine call; on success the screen is read again, on failure a toast says why.
    fn run<T>(&mut self, f: impl FnOnce(&mut Engine) -> Result<T, Error>) -> Option<T> {
        let result = f(&mut self.engine);
        self.refused = result.is_err();
        match result {
            Ok(v) => {
                self.reload_all();
                Some(v)
            }
            Err(e) => {
                self.toast(error_text(&e), None);
                None
            }
        }
    }

    /// Builds the sheet of a screen and writes it where the user chooses (or into `export_dir`).
    fn export_xlsx(&mut self, kind: crate::export::ExportKind) {
        use crate::export::{self, ExportKind};
        let sheet = match kind {
            ExportKind::Notes => export::notes_sheet(&self.notes.notes, &self.catalog),
            ExportKind::Tasks => export::tasks_sheet(&self.tasks.tasks, &self.catalog),
            ExportKind::Trips => export::trips_sheet(&self.trips.trips),
            ExportKind::Activities => export::activities_sheet(&self.activities.list),
        };
        let path = match &self.export_dir {
            Some(dir) => Some(dir.join(kind.file_name())),
            None => rfd::FileDialog::new()
                .set_file_name(kind.file_name())
                .add_filter("Excel", &["xlsx"])
                .save_file(),
        };
        let Some(path) = path else { return };
        match export::write_xlsx(&path, &sheet) {
            Ok(()) => {
                let name = path
                    .file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_default();
                self.toast(trf("export.saved", &[("path", &name)]), None);
            }
            Err(why) => self.toast(trf("export.failed", &[("why", &why)]), None),
        }
    }

    /// Saves what is typed in any open item but not saved yet. A field saves itself when it loses the focus;
    /// this covers the moments when the field disappears instead (another screen, another item, quitting).
    pub fn save_typing(&mut self) {
        let mut pending = self.ideas.pending();
        pending.extend(self.today_view.pending());
        pending.extend(self.tasks.pending());
        pending.extend(self.notes.pending());
        pending.extend(self.trips.pending());
        for action in pending {
            self.apply(action);
        }
    }

    pub fn apply(&mut self, action: Action) {
        if matches!(
            action,
            Action::Select(_)
                | Action::GoToIdea(_)
                | Action::GoToNote(_)
                | Action::GoToTab(_)
                | Action::GoToTask(_)
                | Action::NewNote
                | Action::AddIdea { .. }
                | Action::OpenLink(..)
                | Action::ExportXlsx(_)
        ) {
            self.save_typing();
        }
        match action {
            Action::Select(id) => {
                self.ideas.selected = Some(id);
                self.ideas.show_detail();
                self.reload_all();
            }
            Action::AddIdea { parent, title } => {
                if let Some(idea) = self.run(|e| e.add_idea(parent.as_deref(), &title, "")) {
                    self.apply(Action::GoToIdea(idea.id));
                }
            }
            Action::SetColor(id, color) => {
                let patch = IdeaPatch {
                    color: Some(color),
                    ..Default::default()
                };
                self.run(|e| e.update_idea(&id, patch));
            }
            Action::AddToIdea {
                idea,
                note: true,
                title,
            } => {
                let new = NewNote {
                    title,
                    date: Some(self.today),
                    idea_ids: vec![idea],
                    ..Default::default()
                };
                self.run(|e| e.create_note(new));
            }
            Action::AddToIdea { idea, title, .. } => {
                self.run(|e| e.add_task(&title, &[&idea], None, None));
            }
            Action::Rename(id) => {
                let title = self
                    .ideas
                    .tree
                    .iter()
                    .find(|i| i.id == id)
                    .map(|i| i.title.clone())
                    .unwrap_or_default();
                self.dialog = Some(Dialog::Rename { id, title, fresh: true });
            }
            Action::Split(id) => {
                if let Some(idea) = self.ideas.tree.iter().find(|i| i.id == id) {
                    let level = idea.level;
                    self.dialog = Some(Dialog::Split {
                        id,
                        level,
                        titles: vec![String::new(); 3],
                        fresh: true,
                    });
                }
            }
            Action::Archive(id) => {
                let title = self
                    .ideas
                    .tree
                    .iter()
                    .find(|i| i.id == id)
                    .map(|i| i.title.clone())
                    .unwrap_or_default();
                self.dialog = Some(Dialog::ConfirmArchive { id, title });
            }
            Action::PickNote(idea) => {
                self.dialog = Some(Dialog::LinkNote {
                    idea,
                    query: String::new(),
                    picked: None,
                    fresh: true,
                });
            }
            Action::PickParent(idea) => {
                self.dialog = Some(Dialog::AddParent { idea, parent: None });
            }
            Action::SetState(id, state) => {
                self.run(|e| e.set_state(&id, state));
            }
            Action::SaveTitle(id, title) => {
                self.run(|e| {
                    e.update_idea(
                        &id,
                        IdeaPatch {
                            title: Some(title),
                            ..Default::default()
                        },
                    )
                });
            }
            Action::SaveDescription(id, description) => {
                self.run(|e| {
                    e.update_idea(
                        &id,
                        IdeaPatch {
                            description: Some(description),
                            ..Default::default()
                        },
                    )
                });
            }
            Action::SaveNextStep(id, step) => {
                if self.run(|e| e.set_next_step(&id, &step)).is_some() {
                    self.today_view.step_saved(&id);
                }
            }
            Action::FinishStep(id) => {
                let step = self.catalog.get(&id).map(|i| i.next_step.clone()).unwrap_or_default();
                if self.run(|e| e.finish_next_step(&id)).is_some() {
                    let text = trf("toast.step_done", &[("step", &step)]);
                    self.toast(text, Some(Undo::NextStep(id, step)));
                }
            }
            Action::ShowDone => {
                self.apply(Action::GoToTab(Tab::Tasks));
                self.tasks.done_open = true;
            }
            Action::CompleteTask(id) => {
                if let Some(task) = self.run(|e| e.complete_task(&id)) {
                    let text = trf("toast.task_done", &[("title", &task.title)]);
                    self.toast(text, Some(Undo::Reopen(id)));
                }
            }
            Action::ReopenTask(id) => {
                self.run(|e| e.reopen_task(&id));
            }
            Action::GoToIdea(id) => {
                self.tab = Tab::Ideas;
                self.ideas.selected = Some(id);
                self.ideas.show_detail();
                self.reload_all();
            }
            Action::LinkParent { idea, parent } => {
                self.run(|e| e.link_idea_parent(&idea, &parent));
            }
            Action::UnlinkParent { idea, parent } => {
                self.run(|e| e.unlink_idea_parent(&idea, &parent));
            }
            Action::ExportXlsx(kind) => self.export_xlsx(kind),
            Action::ShowActivities => {
                self.activities.show(self.today);
                self.reload_all();
            }
            Action::LoadActivities { from, to } => {
                self.activities.period = (from, to);
                self.reload_all();
            }
            Action::NewAttachment(target, target_id) => {
                self.dialog = Some(Dialog::NewAttachment {
                    target,
                    target_id,
                    link: true,
                    title: String::new(),
                    location: String::new(),
                    fresh: true,
                });
            }
            Action::RemoveAttachment(id) => {
                let mut title = self.ideas.attachment_title(&id);
                if title.is_empty() {
                    title = self.notes.attachment_title(&id);
                }
                self.dialog = Some(Dialog::ConfirmRemoveAttachment { id, title });
            }
            Action::OpenFile(path) => {
                if let Some(real) = openable_file(&path) {
                    open_with_system(&real);
                } else {
                    self.toast(tr("attachments.missing_toast").to_string(), None);
                }
            }
            Action::EditLabels => {
                let rows = self.notes.labels.iter().map(|l| LabelRow {
                    name: l.name.clone(),
                    text: l.name.clone(),
                    notes: l.notes,
                    delete: false,
                });
                self.dialog = Some(Dialog::Labels {
                    rows: rows.collect(),
                    new: String::new(),
                });
            }
            Action::NewTask => {
                self.dialog = Some(Dialog::NewTask {
                    title: String::new(),
                    description: String::new(),
                    idea: self.ideas.selected.clone(),
                    due_text: String::new(),
                    fresh: true,
                });
            }
            Action::PickTaskIdea(id) => self.dialog = Some(Dialog::TaskIdea { id, idea: None }),
            Action::EditCodeLink(id) => {
                let task = self.tasks.tasks.iter().find(|t| t.id == id);
                let link = task.and_then(|t| t.code_link.clone()).unwrap_or_default();
                self.dialog = Some(Dialog::CodeLink { id, link, fresh: true });
            }
            Action::PickCategory(target, id) => {
                let category = match target {
                    ReportTarget::Task => {
                        let task = self.tasks.tasks.iter().find(|t| t.id == id);
                        task.and_then(|t| t.report_category)
                    }
                    ReportTarget::Note => {
                        let note = self.notes.notes.iter().find(|n| n.id == id);
                        note.and_then(|n| n.report_category)
                    }
                };
                self.dialog = Some(Dialog::Category { target, id, category });
            }
            Action::UpdateTask { id, patch } => {
                self.run(|e| e.update_task(&id, patch));
            }
            Action::LinkTask { task, idea } => {
                self.run(|e| e.link_task(&task, &idea));
            }
            Action::UnlinkTask { task, idea } => {
                self.run(|e| e.unlink_task(&task, &idea));
            }
            Action::ArchiveTask(id) => {
                let title = self
                    .tasks
                    .tasks
                    .iter()
                    .find(|t| t.id == id)
                    .map(|t| t.title.clone())
                    .unwrap_or_default();
                self.dialog = Some(Dialog::ConfirmItem {
                    delete: false,
                    kind: ArchiveKind::Task,
                    id,
                    title,
                });
            }
            Action::ArchiveTrip(id) => {
                let title = self
                    .trips
                    .trips
                    .iter()
                    .find(|t| t.id == id)
                    .map(|t| t.title.clone())
                    .unwrap_or_default();
                self.dialog = Some(Dialog::ConfirmItem {
                    delete: false,
                    kind: ArchiveKind::Trip,
                    id,
                    title,
                });
            }
            Action::DeleteForever(kind, id) => {
                let title = self.archive.title_of(kind, &id);
                self.dialog = Some(Dialog::ConfirmItem {
                    delete: true,
                    kind,
                    id,
                    title,
                });
            }
            Action::Restore(kind, id) => {
                let title = self.archive.title_of(kind, &id);
                let done = match kind {
                    ArchiveKind::Idea => self.run(|e| e.unarchive_idea(&id)).is_some(),
                    ArchiveKind::Task => self.run(|e| e.unarchive_task(&id)).is_some(),
                    ArchiveKind::Note => self.run(|e| e.unarchive_note(&id)).is_some(),
                    ArchiveKind::Trip => self.run(|e| e.unarchive_trip(&id)).is_some(),
                };
                if done {
                    self.toast(trf("toast.restored", &[("title", &title)]), None);
                }
            }
            Action::NewNote => {
                // Under a label that is being looked at, a new note carries it.
                let new = NewNote {
                    title: tr("notes.untitled").to_string(),
                    date: Some(self.today),
                    labels: self.notes.filter.iter().cloned().collect(),
                    ..Default::default()
                };
                if let Some(note) = self.run(|e| e.create_note(new)) {
                    self.tab = Tab::Notes;
                    self.notes.show_new(note.id);
                }
            }
            Action::UpdateNote { id, patch } => {
                self.run(|e| e.update_note(&id, patch));
            }
            Action::LinkNote { note, kind, target } => {
                self.run(|e| e.link_note(&note, kind, &target));
            }
            Action::UnlinkNote { note, kind, target } => {
                self.run(|e| e.unlink_note(&note, kind, &target));
            }
            Action::ArchiveNote(id) => {
                let title = self
                    .notes
                    .notes
                    .iter()
                    .find(|n| n.id == id)
                    .map(|n| n.title.clone())
                    .unwrap_or_default();
                self.dialog = Some(Dialog::ConfirmArchiveNote { id, title });
            }
            Action::NewTrip => {
                self.dialog = Some(Dialog::NewTrip {
                    title: String::new(),
                    fresh: true,
                });
            }
            Action::UpdateTrip { id, patch } => {
                self.run(|e| e.update_trip(&id, patch));
            }
            Action::AddTripCost {
                trip,
                label,
                amount_minor,
                currency,
            } => {
                self.run(|e| e.add_trip_cost(&trip, &label, amount_minor, &currency));
            }
            Action::RemoveTripCost(id) => {
                self.run(|e| e.remove_trip_cost(&id));
            }
            Action::AddTripPrep { trip, label } => {
                self.run(|e| e.add_trip_prep(&trip, &label));
            }
            Action::ToggleTripPrep(id) => {
                self.run(|e| e.toggle_trip_prep(&id));
            }
            Action::RemoveTripPrep(id) => {
                self.run(|e| e.remove_trip_prep(&id));
            }
            Action::GoToNote(id) => {
                self.tab = Tab::Notes;
                self.reload_all();
                self.notes.show(id);
            }
            Action::OpenLink(kind, id) => match kind {
                LinkKind::Idea => self.apply(Action::GoToIdea(id)),
                LinkKind::Task => self.apply(Action::GoToTask(id)),
                LinkKind::Note => self.apply(Action::GoToNote(id)),
                LinkKind::Trip => {
                    self.tab = Tab::Trips;
                    self.reload_all();
                    self.trips.select(Some(id));
                }
            },
            // Only web addresses go to the system opener, whatever asked.
            Action::OpenUrl(url) => {
                if crate::markdown::is_web_url(&url) {
                    self.opened_urls.push(url);
                }
            }
            Action::GoToTab(tab) => {
                self.tab = tab;
                self.reload_all();
            }
            Action::GoToTask(id) => {
                self.tab = Tab::Tasks;
                self.reload_all();
                self.tasks.show(id);
            }
        }
    }

    fn submit_dialog(&mut self, dialog: Dialog) {
        match dialog {
            Dialog::Rename { id, title, .. } => {
                self.run(|e| {
                    e.update_idea(
                        &id,
                        IdeaPatch {
                            title: Some(title),
                            ..Default::default()
                        },
                    )
                });
            }
            Dialog::Split { id, titles, .. } => {
                // Empty fields are left out; at least two titles are needed.
                let titles: Vec<String> = titles.into_iter().filter(|t| !t.trim().is_empty()).collect();
                let kids = self.run(|e| e.split_idea(&id, &titles));
                if let Some(kids) = kids {
                    self.toast(trf("toast.split_done", &[("n", &kids.len().to_string())]), None);
                }
            }
            Dialog::ConfirmArchive { id, title } => {
                if self.run(|e| e.archive_idea(&id)).is_some() {
                    let text = trf("toast.archived", &[("title", &title)]);
                    self.toast(text, Some(Undo::Unarchive(id)));
                }
            }
            Dialog::LinkNote { idea, picked, .. } => {
                if let Some(note) = picked {
                    self.run(|e| e.link_note(&note, LinkKind::Idea, &idea));
                }
            }
            Dialog::AddParent { idea, parent } => {
                if let Some(parent) = parent {
                    self.apply(Action::LinkParent { idea, parent });
                }
            }
            Dialog::NewTask {
                title,
                description,
                idea,
                due_text,
                ..
            } => {
                if let Some(idea) = idea {
                    let due = dates::parse_iso(&due_text);
                    self.run(|e| {
                        let task = e.add_task(&title, &[&idea], due, None)?;
                        if description.trim().is_empty() {
                            return Ok(task);
                        }
                        let patch = TaskPatch {
                            description: Some(description),
                            ..Default::default()
                        };
                        e.update_task(&task.id, patch)
                    });
                }
            }
            Dialog::TaskIdea { id, idea } => {
                if let Some(idea) = idea {
                    self.apply(Action::LinkTask { task: id, idea });
                }
            }
            Dialog::CodeLink { id, link, .. } => {
                let patch = TaskPatch {
                    code_link: Some(Some(link)),
                    ..Default::default()
                };
                self.run(|e| e.update_task(&id, patch));
            }
            Dialog::Category { target, id, category } => match target {
                ReportTarget::Task => {
                    let patch = TaskPatch {
                        report_category: Some(category),
                        ..Default::default()
                    };
                    self.run(|e| e.update_task(&id, patch));
                }
                ReportTarget::Note => {
                    let patch = NotePatch {
                        report_category: Some(category),
                        ..Default::default()
                    };
                    self.run(|e| e.update_note(&id, patch));
                }
            },
            Dialog::NewAttachment {
                target,
                target_id,
                link,
                title,
                location,
                ..
            } => {
                let kind = if link {
                    planner_core::AttachmentKind::Link
                } else {
                    planner_core::AttachmentKind::File
                };
                self.run(|e| e.add_attachment(target, &target_id, kind, &title, &location));
            }
            Dialog::Labels { rows, new } => {
                let mut changes: Vec<LabelChange> = rows.iter().filter_map(LabelRow::change).collect();
                // Deletions first: a name they free can be taken by another label.
                changes.sort_by_key(|c| !matches!(c, LabelChange::Delete(_)));
                if !new.trim().is_empty() {
                    changes.push(LabelChange::Add(new));
                }
                // A label that is being looked at under its old name keeps the list narrowed.
                let filter = self.notes.filter.clone();
                let renamed = rows.iter().find(|r| Some(&r.name) == filter.as_ref() && !r.delete);
                let renamed = renamed.map(|r| r.text.split_whitespace().collect::<Vec<_>>().join(" "));
                if self.run(|e| e.change_labels(&changes)).is_some() {
                    self.notes.filter = renamed;
                }
            }
            Dialog::ConfirmRemoveAttachment { id, title } => {
                if self.run(|e| e.delete_attachment(&id)).is_some() {
                    self.toast(trf("attachments.removed_toast", &[("title", &title)]), None);
                }
            }
            Dialog::ConfirmItem {
                delete,
                kind,
                id,
                title,
            } => {
                let done = if delete {
                    match kind {
                        ArchiveKind::Idea => self.run(|e| e.delete_idea(&id)).is_some(),
                        ArchiveKind::Task => self.run(|e| e.delete_task(&id)).is_some(),
                        ArchiveKind::Note => self.run(|e| e.delete_note(&id)).is_some(),
                        ArchiveKind::Trip => self.run(|e| e.delete_trip(&id)).is_some(),
                    }
                } else {
                    match kind {
                        ArchiveKind::Task => self.run(|e| e.archive_task(&id)).is_some(),
                        ArchiveKind::Trip => self.run(|e| e.archive_trip(&id)).is_some(),
                        _ => false,
                    }
                };
                if done {
                    let args = [("title", title.as_str())];
                    let text = if delete {
                        trf("toast.deleted", &args)
                    } else {
                        trf("toast.archived_item", &args)
                    };
                    self.toast(text, None);
                }
            }
            Dialog::ConfirmArchiveNote { id, title } => {
                if self.run(|e| e.archive_note(&id)).is_some() {
                    self.toast(trf("toast.note_archived", &[("title", &title)]), None);
                }
            }
            Dialog::NewTrip { title, .. } => {
                if let Some(trip) = self.run(|e| e.add_trip(&title, None, None, None, "")) {
                    self.tab = Tab::Trips;
                    self.trips.select(Some(trip.id));
                    self.reload_all();
                }
            }
        }
    }

    fn undo(&mut self, undo: Undo) {
        match undo {
            Undo::Unarchive(id) => {
                self.run(|e| e.unarchive_idea(&id));
            }
            Undo::NextStep(id, step) => self.apply(Action::SaveNextStep(id, step)),
            Undo::Reopen(id) => {
                self.run(|e| e.reopen_task(&id));
            }
        }
    }

    // ---------------------------------------------------------------------------------------- layout

    fn compact(ctx: &egui::Context) -> bool {
        ctx.content_rect().width() < size::COMPACT_BELOW
    }

    fn sidebar(&mut self, ui: &mut Ui, p: &Palette) {
        let compact = Self::compact(ui.ctx());
        let frame = egui::Frame::new()
            .fill(p.sidebar)
            .inner_margin(Margin::symmetric(space::S as i8, space::XL as i8));
        let width = if compact { size::SIDEBAR_COMPACT } else { size::SIDEBAR };
        let resp = egui::Panel::left("sidebar")
            .exact_size(width)
            .resizable(false)
            .frame(frame)
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = space::XS;
                let brand_size = Vec2::new(ui.available_width(), 36.0);
                let (rect, brand) = ui.allocate_exact_size(brand_size, Sense::hover());
                let mark = if compact {
                    rect.center()
                } else {
                    egui::pos2(rect.left() + space::S + 13.0, rect.center().y)
                };
                icons::paint(ui.painter(), mark, 26.0, Glyph::Mark, p.accent);
                if !compact {
                    widgets::row_text(
                        ui,
                        rect,
                        mark.x + 13.0 + space::S,
                        tr("app.name"),
                        FontId::new(text::TITLE, fonts::display()),
                        p.ink,
                    );
                }
                brand.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, tr("app.name")));
                ui.add_space(space::XL);
                for tab in Tab::ALL {
                    let badge = match tab {
                        Tab::Today => self.overdue_badge(),
                        _ => 0,
                    };
                    if nav_item(ui, p, tab, self.tab == tab, compact, badge).clicked() {
                        self.save_typing();
                        self.tab = tab;
                        self.reload_all();
                    }
                }
                ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
                    let selected = self.tab == Tab::Settings;
                    if nav_item(ui, p, Tab::Settings, selected, compact, 0).clicked() {
                        self.save_typing();
                        self.tab = Tab::Settings;
                    }
                    self.update_notice(ui, p, compact);
                });
            });
        let r = resp.response.rect;
        ui.painter().vline(r.right(), r.y_range(), Stroke::new(1.0, p.hairline));
    }

    /// Above "Setări", only when there is a new version: one click installs it.
    fn update_notice(&mut self, ui: &mut Ui, p: &Palette, compact: bool) {
        let label = match self.updater.state() {
            State::Available(release) if !self.updater.can_install() => {
                trf("update.available", &[("version", &release.version.to_string())])
            }
            State::Available(_) => tr("update.install").to_string(),
            State::Downloading(percent) => trf("update.downloading", &[("n", &percent.to_string())]),
            State::Installing | State::Installed => tr("update.installing").to_string(),
            _ => return,
        };
        ui.add_space(space::S);
        let clicked = if compact {
            widgets::icon_button(ui, p, Glyph::Settings, &label).clicked()
        } else {
            ui.add_enabled_ui(!self.updater.busy(), |ui| {
                widgets::button(ui, p, ButtonKind::Primary, None, &label).clicked()
            })
            .inner
        };
        if clicked {
            self.tab = Tab::Settings;
            let ctx = ui.ctx().clone();
            self.updater.install(&ctx);
        }
        if let (State::Available(release), false, true) = (self.updater.state(), compact, self.updater.can_install()) {
            let what = trf("update.available", &[("version", &release.version.to_string())]);
            widgets::caption(ui, p, &what);
        }
    }

    fn global_applied(&self) -> &str {
        &self.global_searched
    }

    /// Cmd+1 to Cmd+6 open the screens of the sidebar, Cmd+, the settings, Cmd+F goes to the search.
    fn move_shortcuts(&mut self, ui: &Ui, actions: &mut Vec<Action>) {
        if self.dialog.is_some() {
            return;
        }
        const NUMBERS: [egui::Key; 6] = [
            egui::Key::Num1,
            egui::Key::Num2,
            egui::Key::Num3,
            egui::Key::Num4,
            egui::Key::Num5,
            egui::Key::Num6,
        ];
        let pressed = |key| ui.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, key));
        for (key, tab) in NUMBERS.into_iter().zip(Tab::ALL) {
            if pressed(key) {
                actions.push(Action::GoToTab(tab));
            }
        }
        if pressed(egui::Key::Comma) {
            actions.push(Action::GoToTab(Tab::Settings));
        }
        self.focus_search |= pressed(egui::Key::F);
    }

    /// Cmd+N adds what the screen is about.
    fn add_shortcut(&mut self, ui: &Ui, actions: &mut Vec<Action>) {
        if self.dialog.is_some() || !ui.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::N)) {
            return;
        }
        match self.tab {
            Tab::Ideas => self.ideas.focus_add(ui.ctx()),
            Tab::Notes => actions.push(Action::NewNote),
            Tab::Trips => actions.push(Action::NewTrip),
            Tab::Tasks => self.tasks.start_adding(),
            Tab::Today | Tab::Archive | Tab::Settings => actions.push(Action::NewTask),
        }
    }

    /// "⋯" of the header: order, grouping and exports of the screen, when it has any.
    fn screen_menu(&mut self, ui: &mut Ui, p: &Palette, actions: &mut Vec<Action>) {
        use crate::export::ExportKind;
        if matches!(self.tab, Tab::Ideas | Tab::Archive | Tab::Settings) {
            return;
        }
        widgets::more_menu(ui, p, "screen_more", tr("common.more"), |ui| {
            let exports: &[(&str, ExportKind)] = match self.tab {
                Tab::Notes => &[(tr("export.excel"), ExportKind::Notes)],
                Tab::Tasks => &[(tr("export.excel"), ExportKind::Tasks)],
                Tab::Trips => &[(tr("export.excel"), ExportKind::Trips)],
                _ => &[],
            };
            if self.tab == Tab::Notes && widgets::menu_row(ui, p, None, tr("labels.edit"), false).clicked() {
                actions.push(Action::EditLabels);
            }
            for (label, kind) in exports {
                if widgets::menu_row(ui, p, None, label, false).clicked() {
                    actions.push(Action::ExportXlsx(*kind));
                }
            }
            if self.tab == Tab::Today && widgets::menu_row(ui, p, None, tr("activities.open"), false).clicked() {
                actions.push(Action::ShowActivities);
            }
        });
    }

    /// The same header on every screen: the title and what is shown on the left; on the right the search, "⋯" and,
    /// where the screen has nothing of its own for it, the button that adds.
    fn header(&mut self, ui: &mut Ui, p: &Palette) -> Vec<Action> {
        let compact = Self::compact(ui.ctx());
        let mut actions = Vec::new();
        let frame = egui::Frame::new().fill(p.canvas).inner_margin(Margin {
            left: space::XL as i8,
            right: space::XL as i8,
            top: space::XL as i8,
            bottom: space::S as i8,
        });
        let search_w = if compact {
            size::SEARCH_WIDTH_COMPACT
        } else {
            size::SEARCH_WIDTH
        };
        let mut search_rect = None;
        self.add_shortcut(ui, &mut actions);
        self.move_shortcuts(ui, &mut actions);
        egui::Panel::top("header")
            .exact_size(size::HEADER_HEIGHT)
            .resizable(false)
            .show_separator_line(false)
            .frame(frame)
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    let title = if self.tab == Tab::Today {
                        // The name of the day: "Luni".
                        let date = dates::long_date(self.today);
                        let day = date.split(',').next().unwrap_or_default();
                        let more = self.today_view.due_line().is_some();
                        format!("{day}{}", if more { "," } else { "" })
                    } else {
                        self.tab.label().to_string()
                    };
                    let font = || FontId::new(text::SCREEN_TITLE, fonts::display());
                    let shown = egui::Label::new(RichText::new(title).font(font()).color(p.ink));
                    let shown = ui.add(shown.truncate().selectable(false));
                    if self.tab == Tab::Today {
                        shown.on_hover_text(dates::long_date(self.today));
                        if let Some((line, late)) = self.today_view.due_line() {
                            let ink = if late { p.warn_ink } else { p.muted };
                            // The search and the button on the right keep their place.
                            let kept = search_w + if compact { size::NAV_ROW * 2.0 } else { size::MENU_WIDTH };
                            let room = ui.available_width() - kept;
                            if widgets::title_link(ui, p, &line, font(), ink, room).clicked() {
                                actions.push(Action::GoToTab(Tab::Tasks));
                            }
                        }
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = space::S;
                        let new = match self.tab {
                            Tab::Today => Some((tr("dialog.new_task"), Action::NewTask)),
                            Tab::Trips => Some((tr("dialog.new_trip"), Action::NewTrip)),
                            Tab::Ideas | Tab::Notes | Tab::Tasks | Tab::Archive | Tab::Settings => None,
                        };
                        if let Some((label, action)) = new {
                            let clicked = if compact {
                                widgets::plus_button(ui, p, p.accent, label).clicked()
                            } else {
                                widgets::button(ui, p, ButtonKind::Primary, Some(Glyph::Plus), label).clicked()
                            };
                            if clicked {
                                actions.push(action);
                            }
                        }
                        self.screen_menu(ui, p, &mut actions);
                        // Taken on every screen: one without a search must not keep it for later.
                        let focus = std::mem::take(&mut self.focus_search);
                        let (query, hint) = match self.tab {
                            Tab::Today => (&mut self.global_query, tr("today.search_hint")),
                            Tab::Ideas => (&mut self.ideas.query, tr("ideas.search_hint")),
                            Tab::Notes => (&mut self.notes.query, tr("notes.search_hint")),
                            Tab::Tasks => (&mut self.tasks.query, tr("tasks.search_hint")),
                            Tab::Trips => (&mut self.trips.query, tr("trips.search_hint")),
                            Tab::Archive | Tab::Settings => return,
                        };
                        search_rect = Some(widgets::search_field(ui, p, search_w, query, hint, focus));
                        // Filters sit beside the title.
                        ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                            ui.add_space(space::S);
                            match self.tab {
                                Tab::Notes => self.notes.filter_bar(ui, p),
                                Tab::Tasks => self.tasks.view_choice(ui, p, compact, self.today),
                                _ => {}
                            }
                        });
                    });
                });
            });
        if let (Tab::Today, Some(rect)) = (self.tab, search_rect) {
            self.global_dropdown(ui.ctx(), p, rect, &mut actions);
        }
        actions
    }

    /// The hits of the search on Azi, under the search field.
    fn global_dropdown(&mut self, ctx: &egui::Context, p: &Palette, field: egui::Rect, actions: &mut Vec<Action>) {
        if self.global_query.trim().is_empty() {
            return;
        }
        let mut picked = None;
        egui::Area::new(egui::Id::NULL.with("global_search"))
            .order(egui::Order::Foreground)
            .fixed_pos(field.left_bottom() + Vec2::new(0.0, space::XS))
            .show(ctx, |ui| {
                egui::Frame::popup(ui.style())
                    .fill(p.surface)
                    .corner_radius(egui::CornerRadius::same(radius::ROW))
                    .show(ui, |ui| {
                        ui.set_width(field.width().max(320.0));
                        if self.global_hits.is_empty() {
                            widgets::caption(ui, p, tr("today.search_none"));
                        }
                        for hit in &self.global_hits {
                            let kind = match hit.kind {
                                planner_core::SearchKind::Idea => tr("today.kind_idea"),
                                planner_core::SearchKind::Note => tr("today.kind_note"),
                                planner_core::SearchKind::Task => tr("today.kind_task"),
                            };
                            let line = format!("{kind} · {}", hit.title);
                            if ui
                                .add(egui::Button::new(RichText::new(&line).color(p.ink)).frame(false))
                                .on_hover_text(&hit.snippet)
                                .clicked()
                            {
                                picked = Some(hit.clone());
                            }
                        }
                    });
            });
        if let Some(hit) = picked {
            self.global_query.clear();
            actions.push(match hit.kind {
                planner_core::SearchKind::Idea => Action::GoToIdea(hit.id),
                planner_core::SearchKind::Note => Action::GoToNote(hit.id),
                planner_core::SearchKind::Task => Action::GoToTask(hit.id),
            });
        }
    }

    fn content(&mut self, ui: &mut Ui, p: &Palette, actions: &mut Vec<Action>) {
        let frame = egui::Frame::new().fill(p.canvas).inner_margin(Margin {
            left: space::XL as i8,
            right: space::XL as i8,
            top: space::S as i8,
            bottom: space::XL as i8,
        });
        egui::CentralPanel::default()
            .frame(frame)
            .show(ui, |ui| match self.tab {
                Tab::Ideas => self.ideas.ui(ui, p, self.today, actions),
                Tab::Tasks => self.tasks.ui(ui, p, &self.catalog, self.today, actions),
                Tab::Notes => self.notes.ui(ui, p, &self.catalog, self.today, actions),
                Tab::Today => self.today_view.ui(ui, p, actions),
                Tab::Trips => self.trips.ui(ui, p, self.today, actions),
                Tab::Archive => self.archive.ui(ui, p, actions),
                Tab::Settings => self.settings_page(ui, p),
            });
    }

    // ------------------------------------------------------------------------------------- overlays

    fn dialog_ui(&mut self, ctx: &egui::Context, p: &Palette) {
        let Some(mut dialog) = self.dialog.take() else { return };
        let mut submit = false;
        // Escape closes an open list or calendar first, the dialog only after that.
        let mut close = ctx.input(|i| i.key_pressed(egui::Key::Escape)) && !egui::Popup::is_any_open(ctx);
        // The shade takes every click beside the dialog, so what was typed cannot be replaced by accident.
        let screen = ctx.content_rect();
        egui::Area::new(egui::Id::NULL.with("dialog_shade"))
            .order(egui::Order::Middle)
            .fixed_pos(screen.min)
            .show(ctx, |ui| {
                ui.allocate_rect(screen, Sense::click_and_drag());
                ui.painter().rect_filled(screen, 0.0, SCRIM);
            });
        let title = match &dialog {
            Dialog::Rename { .. } => tr("dialog.rename"),
            Dialog::Split {
                level: IdeaLevel::Theme,
                ..
            } => tr("dialog.split_theme"),
            Dialog::Split { .. } => tr("dialog.split_subtheme"),
            Dialog::ConfirmArchive { .. } => tr("dialog.archive"),
            Dialog::NewTask { .. } => tr("dialog.new_task"),
            Dialog::TaskIdea { .. } => tr("tasks.add_idea"),
            Dialog::CodeLink { .. } => tr("tasks.code_link"),
            Dialog::Category { .. } => tr("report.field"),
            Dialog::AddParent { .. } => tr("ideas.parent_add"),
            Dialog::LinkNote { .. } => tr("ideas.link_note"),
            Dialog::NewAttachment { .. } => tr("dialog.new_attachment"),
            Dialog::Labels { .. } => tr("labels.edit"),
            Dialog::ConfirmRemoveAttachment { .. } => tr("dialog.remove_attachment"),
            Dialog::ConfirmItem { delete: true, .. } => tr("dialog.delete_forever"),
            Dialog::ConfirmItem {
                kind: ArchiveKind::Trip,
                ..
            } => tr("dialog.archive_trip"),
            Dialog::ConfirmItem { .. } => tr("dialog.archive_task"),
            Dialog::ConfirmArchiveNote { .. } => tr("dialog.archive_note"),
            Dialog::NewTrip { .. } => tr("dialog.new_trip"),
        };
        let catalog = &self.catalog;
        let notes = &self.notes.notes;
        let tasks = &self.tasks.tasks;
        let today = self.today;
        let window = egui::Window::new(title)
            .id(egui::Id::NULL.with("dialog"))
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                ui.set_width(size::DIALOG_WIDTH);
                ui.spacing_mut().item_spacing.y = space::S;
                let mut valid = true;
                match &mut dialog {
                    Dialog::Rename { title, fresh, .. } | Dialog::NewTrip { title, fresh } => {
                        let resp = ui.add(
                            egui::TextEdit::singleline(title)
                                .desired_width(f32::INFINITY)
                                .hint_text(tr("ideas.title_hint")),
                        );
                        resp.widget_info(|| {
                            egui::WidgetInfo::labeled(egui::Role::TextInput, true, tr("ideas.title_hint"))
                        });
                        if std::mem::take(fresh) {
                            resp.request_focus();
                        }
                        valid = !title.trim().is_empty();
                        if resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) && valid {
                            submit = true;
                        }
                    }
                    Dialog::AddParent { idea, parent } => {
                        let mut taken: Vec<String> = catalog
                            .get(idea)
                            .and_then(|i| i.parent_id.clone())
                            .into_iter()
                            .collect();
                        taken.push(idea.clone());
                        widgets::idea_combo(ui, p, "dialog_parent", tr("ideas.parent_add"), catalog, parent, &taken);
                        valid = parent.is_some();
                    }
                    Dialog::LinkNote {
                        idea,
                        query,
                        picked,
                        fresh,
                    } => {
                        let resp = dialog_field(ui, query, tr("notes.search_hint"));
                        if std::mem::take(fresh) {
                            resp.request_focus();
                        }
                        let needle = query.trim().to_lowercase();
                        let found: Vec<_> = notes
                            .iter()
                            .filter(|n| !crate::notes_view::ideas_of(n).contains(idea))
                            .filter(|n| n.title.to_lowercase().contains(&needle))
                            .take(MAX_TO_LINK)
                            .collect();
                        if found.is_empty() {
                            widgets::caption(ui, p, tr("notes.none_to_link"));
                        }
                        ui.spacing_mut().item_spacing.y = 0.0;
                        for n in found {
                            if crate::notes_view::list_row(ui, p, catalog, n, today, false) {
                                *picked = Some(n.id.clone());
                                submit = true;
                            }
                        }
                    }
                    Dialog::Split { titles, fresh, .. } => {
                        for (n, title) in titles.iter_mut().enumerate() {
                            let hint = trf("dialog.split_hint", &[("n", &(n + 1).to_string())]);
                            let resp = ui.add(
                                egui::TextEdit::singleline(title)
                                    .desired_width(f32::INFINITY)
                                    .hint_text(&hint),
                            );
                            resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::TextInput, true, &hint));
                            if n == 0 && std::mem::take(fresh) {
                                resp.request_focus();
                            }
                        }
                        if widgets::button(ui, p, ButtonKind::Ghost, Some(Glyph::Plus), tr("dialog.split_more"))
                            .clicked()
                            && titles.len() < 30
                        {
                            titles.push(String::new());
                        }
                        valid = titles.iter().filter(|t| !t.trim().is_empty()).count() >= 2;
                    }
                    Dialog::ConfirmArchive { title, .. } => {
                        ui.label(RichText::new(trf("dialog.archive_body", &[("title", title)])).color(p.ink));
                    }
                    Dialog::ConfirmItem {
                        delete, kind, title, ..
                    } => {
                        let args = [("title", title.as_str())];
                        let body = match (*delete, *kind) {
                            (true, ArchiveKind::Idea) => trf("dialog.delete_idea_body", &args),
                            (true, _) => trf("dialog.delete_body", &args),
                            (false, ArchiveKind::Trip) => trf("dialog.archive_trip_body", &args),
                            (false, _) => trf("dialog.archive_task_body", &args),
                        };
                        ui.label(RichText::new(body).color(p.ink));
                    }
                    Dialog::ConfirmArchiveNote { title, .. } => {
                        ui.label(RichText::new(trf("dialog.archive_note_body", &[("title", title)])).color(p.ink));
                    }
                    Dialog::TaskIdea { id, idea } => {
                        let task = tasks.iter().find(|t| t.id == *id);
                        let taken = task.map(|t| t.idea_ids.clone()).unwrap_or_default();
                        widgets::idea_combo(ui, p, "dialog_task_more", tr("tasks.idea_label"), catalog, idea, &taken);
                        valid = idea.is_some();
                    }
                    Dialog::CodeLink { link, fresh, .. } => {
                        let resp = dialog_field(ui, link, tr("attachments.link_hint"));
                        if std::mem::take(fresh) {
                            resp.request_focus();
                        }
                        submit = resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                    }
                    Dialog::Category { category, .. } => {
                        if let Some(c) = crate::report_view::category_combo(ui, p, "dialog_category", *category) {
                            *category = c;
                        }
                    }
                    Dialog::NewTask {
                        title,
                        description,
                        idea,
                        due_text,
                        fresh,
                    } => {
                        let resp = dialog_field(ui, title, tr("tasks.quick_hint"));
                        if std::mem::take(fresh) {
                            resp.request_focus();
                        }
                        dialog_field(ui, description, tr("tasks.field_description"));
                        widgets::idea_combo(ui, p, "dialog_task_idea", tr("tasks.idea_label"), catalog, idea, &[]);
                        crate::datepicker::dialog_date_field(ui, p, due_text, tr("tasks.field_due"), today);
                        let due_ok = due_text.trim().is_empty() || dates::parse_iso(due_text).is_some();
                        if !due_ok {
                            ui.label(RichText::new(tr("tasks.due_invalid")).color(p.warn_ink));
                        }
                        valid = !title.trim().is_empty() && idea.is_some() && due_ok;
                        if resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) && valid {
                            submit = true;
                        }
                    }
                    Dialog::Labels { rows, new } => {
                        egui::ScrollArea::vertical()
                            .max_height(size::LABEL_LIST)
                            .show(ui, |ui| {
                                for row in rows.iter_mut() {
                                    label_row(ui, p, row);
                                }
                            });
                        rows.retain(|r| !(r.name.is_empty() && r.delete));
                        let field = dialog_field(ui, new, tr("labels.new"));
                        let entered = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                        if entered && !new.trim().is_empty() {
                            rows.push(LabelRow {
                                name: String::new(),
                                text: std::mem::take(new),
                                notes: 0,
                                delete: false,
                            });
                            field.request_focus();
                        }
                        valid = rows.iter().all(|r| r.delete || !r.text.trim().is_empty());
                    }
                    Dialog::ConfirmRemoveAttachment { title, .. } => {
                        ui.label(RichText::new(trf("dialog.remove_attachment_body", &[("title", title)])).color(p.ink));
                    }
                    Dialog::NewAttachment {
                        target,
                        target_id,
                        link,
                        title,
                        location,
                        fresh,
                        ..
                    } => {
                        ui.horizontal(|ui| {
                            for (is_link, label) in [
                                (true, tr("attachments.kind_link")),
                                (false, tr("attachments.kind_file")),
                            ] {
                                let tone = if *link == is_link {
                                    widgets::Tone::Accent
                                } else {
                                    widgets::Tone::Neutral
                                };
                                if widgets::pill(ui, p, tone, label, true).clicked() {
                                    *link = is_link;
                                }
                            }
                        });
                        if *target == planner_core::AttachmentTarget::Idea {
                            let mut idea = Some(target_id.clone());
                            let label = tr("tasks.idea_label");
                            widgets::idea_combo(ui, p, "dialog_attachment_idea", label, catalog, &mut idea, &[]);
                            *target_id = idea.unwrap_or_default();
                        }
                        // A file dropped on the window fills in its path.
                        if let Some(path) =
                            ctx.input(|i| i.raw.dropped_files.iter().map(|f| f.path().to_path_buf()).next())
                        {
                            *location = path.to_string_lossy().to_string();
                            *link = false;
                        }
                        let hint = if *link {
                            tr("attachments.link_hint")
                        } else {
                            tr("attachments.file_hint")
                        };
                        let resp = dialog_field(ui, location, hint);
                        if std::mem::take(fresh) {
                            resp.request_focus();
                        }
                        dialog_field(ui, title, tr("attachments.title_hint"));
                        let ok = if *link {
                            planner_core::is_web_address(location)
                        } else {
                            !location.trim().is_empty()
                        };
                        if *link && !location.trim().is_empty() && !ok {
                            ui.label(RichText::new(tr("attachments.link_invalid")).color(p.warn_ink));
                        }
                        valid = ok;
                    }
                }
                ui.horizontal(|ui| {
                    let confirm_label = match &dialog {
                        Dialog::ConfirmArchive { .. } | Dialog::ConfirmArchiveNote { .. } => tr("menu.archive"),
                        Dialog::ConfirmRemoveAttachment { .. } => tr("attachments.remove"),
                        Dialog::ConfirmItem { delete: true, .. } => tr("tasks.delete"),
                        Dialog::ConfirmItem { .. } => tr("menu.archive"),
                        Dialog::Split { .. } => tr("dialog.split_go"),
                        _ => tr("common.save"),
                    };
                    // Picking a row is the answer there; every other dialog has a button for it.
                    if matches!(dialog, Dialog::LinkNote { .. }) {
                        close |= widgets::button(ui, p, ButtonKind::Secondary, None, tr("common.cancel")).clicked();
                        return;
                    }
                    ui.add_enabled_ui(valid, |ui| {
                        if widgets::button(ui, p, ButtonKind::Primary, None, confirm_label).clicked() {
                            submit = true;
                        }
                    });
                    if widgets::button(ui, p, ButtonKind::Secondary, None, tr("common.cancel")).clicked() {
                        close = true;
                    }
                });
            });
        // A click on the shade must not lift it over the dialog, and Tab stays inside the dialog.
        if let Some(window) = window {
            ctx.move_to_top(window.response.layer_id);
            ctx.memory_mut(|m| m.set_modal_layer(window.response.layer_id));
        }
        if submit {
            self.refused = false;
            self.submit_dialog(dialog.clone());
            if self.refused {
                self.dialog = Some(dialog);
            }
        } else if !close {
            self.dialog = Some(dialog);
        }
    }

    fn toasts_ui(&mut self, ctx: &egui::Context, p: &Palette) {
        let now = self.now;
        self.toasts.retain(|t| t.until > now);
        if self.toasts.is_empty() {
            return;
        }
        ctx.request_repaint_after(std::time::Duration::from_millis(250));
        let mut undo: Option<Undo> = None;
        egui::Area::new(egui::Id::NULL.with("toasts"))
            .anchor(egui::Align2::RIGHT_BOTTOM, egui::vec2(-space::L, -space::L))
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                for toast in &self.toasts {
                    egui::Frame::popup(ui.style())
                        .fill(p.surface)
                        .stroke(Stroke::new(1.0, p.hairline_strong))
                        .corner_radius(egui::CornerRadius::same(radius::CARD))
                        .inner_margin(Margin::symmetric(space::L as i8, space::S as i8))
                        .show(ui, |ui| {
                            ui.set_max_width(size::TOAST_WIDTH);
                            ui.horizontal_wrapped(|ui| {
                                ui.label(RichText::new(&toast.text).color(p.ink));
                                if let Some(u) = &toast.undo {
                                    if widgets::button(ui, p, ButtonKind::Secondary, None, tr("toast.undo")).clicked() {
                                        undo = Some(u.clone());
                                    }
                                }
                            });
                        });
                }
            });
        if let Some(u) = undo {
            self.toasts.retain(|t| t.undo.as_ref() != Some(&u));
            self.undo(u);
        }
    }
}

impl eframe::App for PlannerApp {
    /// Quitting saves what is still being typed.
    fn on_exit(&mut self) {
        self.save_typing();
    }

    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.now = ctx.input(|i| i.time);
        if !self.fixed_today {
            let today = chrono::Local::now().date_naive();
            if today != self.today {
                self.today = today;
                self.reload_all();
            }
        }
        if self.now - self.last_poll >= POLL_SECONDS {
            self.last_poll = self.now;
            self.refresh_if_changed();
        }
        ctx.request_repaint_after(std::time::Duration::from_secs_f64(POLL_SECONDS));
        if self.check_updates && self.checked_on != Some(self.today) {
            self.look_for_update(&ctx);
        }
        if self.updater.poll() {
            // Closing saves what is being typed; the new version opens after that.
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
        let p = theme::resolve(&ctx);
        self.sidebar(ui, p);
        let mut actions = self.header(ui, p);
        self.content(ui, p, &mut actions);
        if self.global_query.trim() != self.global_applied() {
            self.global_hits = match self.engine.search(self.global_query.trim()) {
                Ok(hits) => hits,
                Err(e) => {
                    self.toast(error_text(&e), None);
                    Vec::new()
                }
            };
            self.global_searched = self.global_query.trim().to_string();
        }
        if self.ideas.query_changed() {
            if let Err(e) = self.ideas.apply_query(&self.engine) {
                self.toast(error_text(&e), None);
            }
        }
        if self.notes.query_changed() {
            if let Err(e) = self.notes.apply_query(&self.engine) {
                self.toast(error_text(&e), None);
            }
        }
        let opened_before = self.opened_urls.len();
        for action in actions {
            self.apply(action);
        }
        for url in &self.opened_urls[opened_before..] {
            ctx.open_url(egui::OpenUrl::new_tab(url));
        }
        let mut report_actions = Vec::new();
        self.activities.ui(&ctx, p, self.today, &mut report_actions);
        for action in report_actions {
            self.apply(action);
        }
        self.dialog_ui(&ctx, p);
        self.toasts_ui(&ctx, p);
    }
}

/// A sidebar entry: icon and label (icon only when the window is narrow, with the label as tooltip).
fn nav_item(ui: &mut Ui, p: &Palette, tab: Tab, selected: bool, compact: bool, badge: usize) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), size::NAV_ROW), Sense::click());
    let corner = egui::CornerRadius::same(radius::ROW);
    if selected {
        ui.painter().rect_filled(rect, corner, p.selected);
    } else if resp.hovered() {
        ui.painter().rect_filled(rect, corner, p.selected.gamma_multiply(0.5));
    }
    let color = if selected { p.ink } else { p.ink_2 };
    let icon_x = if compact {
        rect.center().x
    } else {
        rect.left() + space::S + size::ICON / 2.0
    };
    icons::paint(
        ui.painter(),
        egui::pos2(icon_x, rect.center().y),
        size::ICON,
        tab.glyph(),
        color,
    );
    if !compact {
        let font = if selected {
            FontId::new(text::BODY, fonts::medium())
        } else {
            FontId::proportional(text::BODY)
        };
        widgets::row_text(
            ui,
            rect,
            rect.left() + space::S + size::ICON + space::S,
            tab.label(),
            font,
            color,
        );
    }
    if badge > 0 {
        let label = badge.to_string();
        let painter = ui.painter();
        let w = widgets::pill_width(painter, &label);
        let (left, y) = if compact {
            (rect.right() - w - 2.0, rect.top() + 9.0)
        } else {
            (rect.right() - w - space::S, rect.center().y)
        };
        widgets::paint_pill(painter, p, widgets::Tone::Warn, &label, left, y, rect.right() + w);
    }
    widgets::focus_ring(ui, p, &resp, radius::ROW);
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, selected, tab.label()));
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    if compact {
        resp.on_hover_text(tab.label())
    } else if badge > 0 {
        resp.on_hover_text(trf("nav.badge", &[("n", &badge.to_string()), ("tab", tab.label())]))
    } else {
        resp
    }
}

/// A Romanian message for an Engine error.
pub fn error_text(error: &Error) -> String {
    match error {
        Error::EmptyTitle => tr("error.empty_title").to_string(),
        Error::LabelExists => tr("error.label_exists").to_string(),
        Error::MaxDepth => tr("error.max_depth").to_string(),
        Error::LastIdeaLink => tr("error.last_idea_link").to_string(),
        Error::IdeaHasTasks => tr("error.idea_has_tasks").to_string(),
        Error::ParentArchived => tr("error.parent_archived").to_string(),
        Error::AlreadyUnderParent => tr("error.already_under_parent").to_string(),
        Error::IdeaLoop => tr("error.idea_loop").to_string(),
        Error::TripEndsBeforeStart => tr("error.trip_dates").to_string(),
        Error::NotALocalPath => tr("error.local_path").to_string(),
        Error::NotFound { .. } => tr("error.not_found").to_string(),
        other => trf("error.generic", &[("detail", &other.to_string())]),
    }
}

/// A single-line dialog field whose hint is also its accessible name.
/// One label in the list: its name to type over, how many notes carry it, and the button that deletes it. One
/// marked for deletion says what that does and can be kept after all.
fn label_row(ui: &mut Ui, p: &Palette, row: &mut LabelRow) {
    ui.horizontal(|ui| {
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if row.delete {
                if widgets::button(ui, p, ButtonKind::Ghost, None, tr("labels.keep")).clicked() {
                    row.delete = false;
                }
            } else {
                let delete = trf("labels.delete", &[("label", &row.text)]);
                row.delete = widgets::icon_button(ui, p, Glyph::Close, &delete).clicked();
            }
            let notes = match (row.notes, row.delete) {
                (0, false) => String::new(),
                (0, true) => tr("labels.will_go").to_string(),
                (n, false) => n.to_string(),
                (1, true) => tr("labels.off_one").to_string(),
                (n, true) => trf("labels.off_many", &[("n", &n.to_string())]),
            };
            if !notes.is_empty() {
                widgets::caption(ui, p, &notes).on_hover_text(tr("labels.count"));
            }
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                if row.delete {
                    ui.add(egui::Label::new(RichText::new(&row.text).color(p.muted).strikethrough()).truncate());
                } else {
                    let resp = ui.add(egui::TextEdit::singleline(&mut row.text).desired_width(f32::INFINITY));
                    let name = trf("labels.rename", &[("label", &row.name)]);
                    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::TextInput, true, &name));
                }
            });
        });
    });
}

fn dialog_field(ui: &mut Ui, value: &mut String, hint: &str) -> egui::Response {
    let resp = ui.add(
        egui::TextEdit::singleline(value)
            .desired_width(f32::INFINITY)
            .hint_text(hint),
    );
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::TextInput, true, hint));
    resp
}

/// Hands a file to the system's own program for it. Nothing is read, copied or changed.
pub(crate) fn open_with_system(path: &str) {
    #[cfg(target_os = "macos")]
    let _ = std::process::Command::new("open").arg(path).spawn();
    #[cfg(target_os = "windows")]
    let _ = std::process::Command::new("explorer").arg(path).spawn();
    #[cfg(all(unix, not(target_os = "macos")))]
    let _ = std::process::Command::new("xdg-open").arg(path).spawn();
}

/// The real path of a plain document on a local disk, or `None`. A program, script, installer or shortcut must
/// never start because of a path someone else (the assistant) wrote: the list of types is closed, files with
/// the executable bit are refused, and only the resolved path is ever handed on.
fn openable_file(path: &str) -> Option<String> {
    const DOCUMENTS: [&str; 23] = [
        "pdf", "txt", "md", "csv", "tsv", "json", "xml", "log", "tex", "bib", "doc", "docx", "xls", "xlsx", "ppt",
        "pptx", "odt", "ods", "png", "jpg", "jpeg", "gif", "mp4",
    ];
    if !planner_core::is_local_absolute_path(path) {
        return None;
    }
    let real = std::fs::canonicalize(path).ok()?;
    let meta = real.metadata().ok()?;
    if !meta.is_file() {
        return None;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if meta.permissions().mode() & 0o111 != 0 {
            return None;
        }
    }
    let ext = real
        .extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    DOCUMENTS
        .contains(&ext.as_str())
        .then(|| real.to_string_lossy().to_string())
}

//! What the user asked for, reported by the views. The app turns each into one Engine call (or opens a dialog),
//! then reads the data again. Views never write to the database themselves.

use chrono::NaiveDate;
use planner_core::{AttachmentTarget, IdeaColor, IdeaState, LinkKind, NotePatch, TaskPatch, TripPatch};

/// What the archive can hold (everything that can be archived).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArchiveKind {
    Idea,
    Task,
    Note,
    Trip,
}

/// What can carry a category of the yearly report, besides a trip.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReportTarget {
    Task,
    Note,
}

#[derive(Debug, Clone)]
pub enum Action {
    // Ideas.
    Select(String),
    /// A new theme, or an idea under `parent`; it is opened.
    AddIdea {
        parent: Option<String>,
        title: String,
    },
    /// The label color of a theme.
    SetColor(String, IdeaColor),
    /// The "+" inside an idea: a task when `kind` is `None`, else a note of that kind.
    AddToIdea {
        idea: String,
        /// A note; otherwise a task.
        note: bool,
        title: String,
    },
    Rename(String),
    SetState(String, IdeaState),
    SaveTitle(String, String),
    SaveDescription(String, String),
    SaveNextStep(String, String),
    /// The next step of this idea was taken.
    FinishStep(String),
    /// Jump to the tasks with the finished ones open.
    ShowDone,
    Split(String),
    Archive(String),
    /// Opens the list of notes that can be linked to this idea.
    PickNote(String),
    /// Opens the dialog that puts the idea under one more parent.
    PickParent(String),
    /// Jump to the Idei screen with this idea selected.
    GoToIdea(String),
    // The activity report.
    /// Writes a screen's list as an Excel file the user names.
    ExportXlsx(crate::export::ExportKind),
    ShowActivities,
    LoadActivities {
        from: NaiveDate,
        to: NaiveDate,
    },
    // Ideas under more than one parent.
    LinkParent {
        idea: String,
        parent: String,
    },
    UnlinkParent {
        idea: String,
        parent: String,
    },
    // Attachments (files by path, links).
    /// Opens the dialog that attaches a file or a link to an idea or a note.
    NewAttachment(AttachmentTarget, String),
    /// Asks first, then removes only the reference.
    RemoveAttachment(String),
    /// Opens a file with the system's own program for it (nothing is read or changed).
    OpenFile(String),
    // Tasks.
    CompleteTask(String),
    ReopenTask(String),
    /// Opens the quick-add task dialog.
    NewTask,
    UpdateTask {
        id: String,
        patch: TaskPatch,
    },
    /// Opens the dialogs of what is changed seldom: one more idea, the code link, the report category.
    PickTaskIdea(String),
    EditCodeLink(String),
    PickCategory(ReportTarget, String),
    LinkTask {
        task: String,
        idea: String,
    },
    UnlinkTask {
        task: String,
        idea: String,
    },
    /// Asks once, then deletes (the Engine has no undo for this).
    ArchiveTask(String),
    // Notes.
    /// Opens the list of labels, to add, rename and delete.
    EditLabels,
    /// Makes a note and opens it for writing.
    NewNote,
    UpdateNote {
        id: String,
        patch: NotePatch,
    },
    LinkNote {
        note: String,
        kind: LinkKind,
        target: String,
    },
    UnlinkNote {
        note: String,
        kind: LinkKind,
        target: String,
    },
    ArchiveNote(String),
    // Trips.
    NewTrip,
    ArchiveTrip(String),
    // The archive: bring an item back, or remove it for good (always after a confirmation).
    Restore(ArchiveKind, String),
    DeleteForever(ArchiveKind, String),
    UpdateTrip {
        id: String,
        patch: TripPatch,
    },
    AddTripCost {
        trip: String,
        label: String,
        amount_minor: i64,
        currency: String,
    },
    RemoveTripCost(String),
    AddTripPrep {
        trip: String,
        label: String,
    },
    ToggleTripPrep(String),
    RemoveTripPrep(String),
    // Navigation.
    GoToNote(String),
    /// Opens whatever a note link points at.
    OpenLink(LinkKind, String),
    GoToTab(crate::app::Tab),
    GoToTask(String),
    // Shared.
    /// Hands a web address to the system browser (only on a click; the app itself never goes online).
    OpenUrl(String),
}

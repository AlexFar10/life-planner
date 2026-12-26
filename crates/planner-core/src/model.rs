use chrono::NaiveDate;
use rusqlite::types::{FromSql, FromSqlError, FromSqlResult, ToSql, ToSqlOutput, ValueRef};
use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};

/// A closed set of values stored as lowercase text.
macro_rules! text_enum {
    ($(#[$meta:meta])* $name:ident { $($variant:ident => $text:literal),+ $(,)? }) => {
        $(#[$meta])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
        pub enum $name {
            $(#[serde(rename = $text)] $variant),+
        }

        impl $name {
            pub fn as_str(self) -> &'static str {
                match self {
                    $(Self::$variant => $text),+
                }
            }

            pub fn parse(text: &str) -> Result<Self> {
                match text {
                    $($text => Ok(Self::$variant),)+
                    other => Err(Error::InvalidData(format!(concat!("unknown ", stringify!($name), ": {}"), other))),
                }
            }
        }

        impl ToSql for $name {
            fn to_sql(&self) -> rusqlite::Result<ToSqlOutput<'_>> {
                Ok(ToSqlOutput::from(self.as_str()))
            }
        }

        impl FromSql for $name {
            fn column_result(value: ValueRef<'_>) -> FromSqlResult<Self> {
                Self::parse(value.as_str()?).map_err(|e| FromSqlError::Other(Box::new(e)))
            }
        }
    };
}

text_enum! {
    /// Who created a row.
    Source { User => "user", Assistant => "assistant" }
}

text_enum! {
    AttachmentTarget { Idea => "idea", Note => "note" }
}

text_enum! {
    AttachmentKind { File => "file", Link => "link" }
}

text_enum! {
    /// The label color of a theme; everything below the theme carries it too.
    IdeaColor {
        Yellow => "yellow",
        Coral => "coral",
        Blue => "blue",
        Violet => "violet",
        Teal => "teal",
        Pink => "pink",
        Green => "green",
        Gray => "gray",
    }
}

impl IdeaColor {
    pub const ALL: [IdeaColor; 8] = [
        Self::Yellow,
        Self::Coral,
        Self::Blue,
        Self::Violet,
        Self::Teal,
        Self::Pink,
        Self::Green,
        Self::Gray,
    ];
}

text_enum! {
    IdeaState { Active => "active", Paused => "paused", Done => "done", Rejected => "rejected" }
}

text_enum! {
    /// How much a task matters. New tasks are medium.
    TaskPriority { High => "high", Medium => "medium", Low => "low" }
}

text_enum! {
    /// What an activity counts as in the yearly report; the first four are scientific.
    ReportCategory {
        Publication => "publication",
        Conference => "conference",
        SummerSchool => "summer_school",
        Research => "research",
        Teaching => "teaching",
        Supervision => "supervision",
        Committees => "committees",
        Organizing => "organizing",
        Outreach => "outreach",
        Mobility => "mobility",
    }
}

impl ReportCategory {
    pub const ALL: [ReportCategory; 10] = [
        Self::Publication,
        Self::Conference,
        Self::SummerSchool,
        Self::Research,
        Self::Teaching,
        Self::Supervision,
        Self::Committees,
        Self::Organizing,
        Self::Outreach,
        Self::Mobility,
    ];

    pub fn is_scientific(self) -> bool {
        matches!(
            self,
            Self::Publication | Self::Conference | Self::SummerSchool | Self::Research
        )
    }
}

/// One thing done in a period that carries a report category.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Activity {
    pub kind: ActivityKind,
    pub id: String,
    pub title: String,
    pub date: NaiveDate,
    pub category: ReportCategory,
}

text_enum! {
    ActivityKind { Task => "task", Note => "note", Trip => "trip" }
}

/// Derived from how deep an idea sits; never stored.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum IdeaLevel {
    Theme,
    Subtheme,
    Topic,
}

impl IdeaLevel {
    /// Depth 0 is a theme; the deepest allowed depth is 2 (topic).
    pub(crate) fn from_depth(depth: usize) -> Option<Self> {
        match depth {
            0 => Some(Self::Theme),
            1 => Some(Self::Subtheme),
            2 => Some(Self::Topic),
            _ => None,
        }
    }

    pub fn depth(self) -> usize {
        match self {
            Self::Theme => 0,
            Self::Subtheme => 1,
            Self::Topic => 2,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Idea {
    pub id: String,
    pub parent_id: Option<String>,
    pub title: String,
    pub description: String,
    pub state: IdeaState,
    pub next_step: String,
    pub last_move_at: String,
    pub archived_at: Option<String>,
    pub level: IdeaLevel,
    /// The label color of a theme (given when it is added, changed by the user); `None` below a theme.
    pub color: Option<IdeaColor>,
    pub source: Source,
    pub created_at: String,
    pub updated_at: String,
}

/// Fields to change on an idea; `None` leaves a field as it is.
#[derive(Debug, Clone, Default)]
pub struct IdeaPatch {
    pub title: Option<String>,
    pub description: Option<String>,
    pub color: Option<IdeaColor>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Task {
    pub id: String,
    pub title: String,
    /// A few words on what it is about; may be empty.
    pub description: String,
    pub priority: TaskPriority,
    pub due_date: Option<NaiveDate>,
    pub done_at: Option<String>,
    pub code_link: Option<String>,
    pub report_category: Option<ReportCategory>,
    /// Set when archived: hidden from lists and search until restored.
    pub archived_at: Option<String>,
    /// The ideas this task belongs to; never empty.
    pub idea_ids: Vec<String>,
    pub source: Source,
    pub created_at: String,
    pub updated_at: String,
}

/// Fields to change on a task. For the nested `Option`s, `Some(None)` clears the field.
#[derive(Debug, Clone, Default)]
pub struct TaskPatch {
    pub title: Option<String>,
    pub description: Option<String>,
    pub priority: Option<TaskPriority>,
    pub due_date: Option<Option<NaiveDate>>,
    pub code_link: Option<Option<String>>,
    pub report_category: Option<Option<ReportCategory>>,
}

/// All set conditions must hold. Dates are passed in, so results never depend on a clock.
#[derive(Debug, Clone, Default)]
pub struct TaskFilter {
    /// Tasks linked to this idea or to any of its descendants.
    pub idea_id: Option<String>,
    /// Open tasks whose due date is before this day ("today").
    pub overdue_on: Option<NaiveDate>,
    /// `Some(true)` only done tasks, `Some(false)` only open ones, `None` both.
    pub done: Option<bool>,
    /// Archived tasks are left out unless this is set.
    pub include_archived: bool,
}

text_enum! {
    /// What a note link points at (the `target_kind` column).
    LinkKind {
        Idea => "idea",
        Task => "task",
        Trip => "trip",
        Note => "note",
    }
}

text_enum! {
    SearchKind {
        Idea => "idea",
        Note => "note",
        Task => "task",
    }
}

text_enum! {
    DeadlineKind { Task => "task", Trip => "trip" }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NoteLink {
    pub target_kind: LinkKind,
    pub target_id: String,
    /// Title of the target now; `None` when it no longer exists.
    pub target_title: Option<String>,
    /// True when the link came from `[[title]]` in the body, false when made by hand.
    pub auto: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Note {
    pub id: String,
    pub title: String,
    pub body: String,
    /// The day it is about; the day it was written unless changed.
    pub date: NaiveDate,
    pub report_category: Option<ReportCategory>,
    /// What the user calls it ("articol", "rețetă"), in the order added; may be empty.
    pub labels: Vec<String>,
    pub links: Vec<NoteLink>,
    pub archived_at: Option<String>,
    pub source: Source,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Default)]
pub struct NewNote {
    pub title: String,
    pub body: String,
    /// `None` is today.
    pub date: Option<NaiveDate>,
    pub idea_ids: Vec<String>,
    pub labels: Vec<String>,
}

/// A label of the user's list and how many notes (not archived) carry it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NoteLabel {
    pub name: String,
    pub notes: usize,
}

/// One change to the list of labels.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LabelChange {
    Add(String),
    /// On every note that carries it.
    Rename {
        from: String,
        to: String,
    },
    /// Taken off every note; the notes stay.
    Delete(String),
}

#[derive(Debug, Clone, Default)]
pub struct NotePatch {
    /// The whole new list.
    pub labels: Option<Vec<String>>,
    pub title: Option<String>,
    pub body: Option<String>,
    pub date: Option<NaiveDate>,
    pub report_category: Option<Option<ReportCategory>>,
}

#[derive(Debug, Clone, Default)]
pub struct NoteFilter {
    /// Only notes linked to exactly this target.
    pub linked_to: Option<(LinkKind, String)>,
    /// Notes linked to this idea or to any of its descendants.
    pub idea_id: Option<String>,
    /// Only notes with this label (upper and lower case are the same).
    pub label: Option<String>,
    pub include_archived: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Trip {
    pub id: String,
    pub title: String,
    pub start_date: Option<NaiveDate>,
    pub end_date: Option<NaiveDate>,
    pub deadline_date: Option<NaiveDate>,
    pub deadline_label: String,
    pub costs: Vec<TripCost>,
    pub preps: Vec<TripPrep>,
    /// Markdown: documents and entry, transport, lodging, money, emergencies.
    pub notes: String,
    pub report_category: Option<ReportCategory>,
    /// Set when archived: hidden from lists until restored.
    pub archived_at: Option<String>,
    pub source: Source,
    pub created_at: String,
    pub updated_at: String,
}

/// For the nested `Option`s, `Some(None)` clears the field.
#[derive(Debug, Clone, Default)]
pub struct TripPatch {
    pub title: Option<String>,
    pub start_date: Option<Option<NaiveDate>>,
    pub end_date: Option<Option<NaiveDate>>,
    pub deadline_date: Option<Option<NaiveDate>>,
    pub deadline_label: Option<String>,
    pub notes: Option<String>,
    pub report_category: Option<Option<ReportCategory>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TripCost {
    pub id: String,
    pub trip_id: String,
    pub label: String,
    /// Smallest currency unit (cents, bani); never a float.
    pub amount_minor: i64,
    pub currency: String,
    pub source: Source,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TripPrep {
    pub id: String,
    pub trip_id: String,
    pub label: String,
    pub done: bool,
    pub source: Source,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CurrencyTotal {
    pub currency: String,
    pub amount_minor: i64,
}

/// A dated thing to keep an eye on: an open task's due date or a trip's deadline.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Deadline {
    pub kind: DeadlineKind,
    pub id: String,
    pub title: String,
    /// For trips, the deadline label; empty for tasks.
    pub detail: String,
    pub date: NaiveDate,
    pub overdue: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SearchHit {
    pub kind: SearchKind,
    pub id: String,
    pub title: String,
    /// A short excerpt with the matches wrapped in « ».
    pub snippet: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IdeaActivity {
    pub idea: Idea,
    pub days_since_move: i64,
    /// No movement for [`crate::STALE_AFTER_DAYS`] days or more.
    pub stale: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TodayOverview {
    pub due_soon: Vec<Deadline>,
    /// Active ideas, the longest-quiet first.
    pub ideas: Vec<IdeaActivity>,
}

/// A file (by path) or a link attached to an idea or a note.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Attachment {
    pub id: String,
    pub target_kind: AttachmentTarget,
    pub target_id: String,
    pub kind: AttachmentKind,
    pub title: String,
    /// A path on the user's disk, or a web address.
    pub location: String,
    pub source: Source,
    pub created_at: String,
    pub updated_at: String,
}

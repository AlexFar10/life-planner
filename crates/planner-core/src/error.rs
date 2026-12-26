/// Everything the Engine can fail with.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("database error: {0}")]
    Sqlite(#[from] rusqlite::Error),
    #[error("{kind} not found: {id}")]
    NotFound { kind: &'static str, id: String },
    #[error("title must not be empty")]
    EmptyTitle,
    #[error("ideas can be nested at most 3 levels deep (theme, subtheme, topic)")]
    MaxDepth,
    #[error("a task needs at least one idea")]
    LastIdeaLink,
    #[error("a task would be left without an idea")]
    IdeaHasTasks,
    #[error("restore the parent idea first")]
    ParentArchived,
    #[error("a label with this name already exists")]
    LabelExists,
    #[error("the idea is already under that parent")]
    AlreadyUnderParent,
    #[error("that would put the idea under itself")]
    IdeaLoop,
    #[error("a file must be given by its full path on this computer")]
    NotALocalPath,
    #[error("a trip cannot end before it starts")]
    TripEndsBeforeStart,
    #[error("invalid input: {0}")]
    InvalidInput(String),
    #[error("database schema version {found} is newer than this program supports ({supported})")]
    SchemaTooNew { found: i64, supported: i64 },
    #[error("invalid data in database: {0}")]
    InvalidData(String),
}

pub type Result<T> = std::result::Result<T, Error>;

use thiserror::Error;

#[derive(Debug, Error)]
pub enum PackError {
    #[error("sqlite error: {0}")]
    Sqlite(#[from] rusqlite::Error),

    #[error("io error: {0}")]
    Io(#[from] std::io::Error),

    #[error("not a Lichess puzzle database: {0}")]
    InvalidSource(String),

    #[error("source and destination are the same file")]
    SameFile,

    #[error("no puzzles matched the filters")]
    Empty,

    #[error("unsupported pack schema version {0}")]
    SchemaVersion(i64),

    #[error("output file is not a puzzle pack")]
    NotAPack,
}

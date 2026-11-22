/// Current pack schema version. Bump whenever the DDL changes.
pub const SCHEMA_VERSION: i64 = 1;

/// Tables are created without indexes first; indexes are built after the bulk insert.
pub const SCHEMA_SQL: &str = r#"
CREATE TABLE meta(
    key   TEXT PRIMARY KEY,
    value TEXT NOT NULL
);

CREATE TABLE puzzles(
    id         INTEGER PRIMARY KEY,
    fen        TEXT NOT NULL,
    moves      TEXT NOT NULL,
    rating     INTEGER NOT NULL,
    rd         INTEGER NOT NULL,
    popularity INTEGER NOT NULL,
    plays      INTEGER NOT NULL
);

CREATE TABLE themes(
    id   INTEGER PRIMARY KEY,
    name TEXT NOT NULL UNIQUE
);

-- rating is denormalized so the primary key doubles as the sampling index
CREATE TABLE puzzle_themes(
    theme_id  INTEGER NOT NULL,
    rating    INTEGER NOT NULL,
    puzzle_id INTEGER NOT NULL,
    PRIMARY KEY(theme_id, rating, puzzle_id)
) WITHOUT ROWID;

CREATE TABLE theme_bands(
    theme_id INTEGER NOT NULL,
    band     INTEGER NOT NULL,
    n        INTEGER NOT NULL,
    PRIMARY KEY(theme_id, band)
);
"#;

pub const INDEX_SQL: &str = r#"
CREATE INDEX ix_puzzle_rating    ON puzzles(rating);
CREATE INDEX ix_puzzle_themes_id ON puzzle_themes(puzzle_id);
"#;

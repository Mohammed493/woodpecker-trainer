//! Reading and writing `.wcourse` SQLite files.
//!
//! The CLI writes courses and the desktop shell reads them back, so both sides share one
//! schema here.

use std::path::Path;

use rusqlite::{params, Connection, OpenFlags};
use thiserror::Error;

use crate::model::{Chapter, ChapterKind, Course, CourseItem, Level};

#[derive(Debug, Error)]
pub enum StoreError {
    #[error("sqlite: {0}")]
    Sqlite(#[from] rusqlite::Error),
    #[error("json: {0}")]
    Json(#[from] serde_json::Error),
    #[error("io: {0}")]
    Io(#[from] std::io::Error),
    #[error("not a course file")]
    NotACourse,
}

const SCHEMA: &str = "
PRAGMA journal_mode = WAL;
CREATE TABLE meta(key TEXT PRIMARY KEY, value TEXT NOT NULL);
CREATE TABLE chapters(
    id INTEGER PRIMARY KEY, ord INTEGER NOT NULL, name TEXT NOT NULL,
    kind TEXT NOT NULL, level TEXT
);
CREATE TABLE items(
    id INTEGER PRIMARY KEY, chapter_id INTEGER NOT NULL, ord INTEGER NOT NULL,
    name TEXT NOT NULL, fen TEXT NOT NULL,
    solution_uci TEXT NOT NULL, solution_san TEXT NOT NULL,
    comments_json TEXT NOT NULL, preamble TEXT NOT NULL,
    check_plies TEXT NOT NULL
);
CREATE INDEX ix_items_chapter ON items(chapter_id, ord);
";

/// Write a course to a fresh `.wcourse` file, replacing any existing file.
pub fn write_course(path: &Path, course: &Course) -> Result<(), StoreError> {
    if path.exists() {
        std::fs::remove_file(path)?;
    }
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }

    let mut conn = Connection::open(path)?;
    conn.execute_batch(SCHEMA)?;

    let tx = conn.transaction()?;
    tx.execute(
        "INSERT INTO meta(key, value) VALUES ('schema_version', '1')",
        [],
    )?;
    tx.execute("INSERT INTO meta(key, value) VALUES ('name', ?1)", params![course.name])?;
    tx.execute(
        "INSERT INTO meta(key, value) VALUES ('source', ?1)",
        params![course.source],
    )?;

    for (ci, chapter) in course.chapters.iter().enumerate() {
        let chapter_id = ci as i64 + 1;
        tx.execute(
            "INSERT INTO chapters(id, ord, name, kind, level) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![
                chapter_id,
                chapter.ord as i64,
                chapter.name,
                format!("{:?}", chapter.kind),
                chapter.level.map(|l| format!("{l:?}"))
            ],
        )?;
        for (ii, item) in chapter.items.iter().enumerate() {
            tx.execute(
                "INSERT INTO items(id, chapter_id, ord, name, fen, solution_uci, solution_san,
                                    comments_json, preamble, check_plies)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
                params![
                    (ci * 10_000 + ii) as i64 + 1,
                    chapter_id,
                    item.ord as i64,
                    item.name,
                    item.fen,
                    item.solution_uci.join(" "),
                    item.solution_san.join(" "),
                    serde_json::to_string(&item.comments)?,
                    item.preamble,
                    item.check_plies
                        .iter()
                        .map(|n| n.to_string())
                        .collect::<Vec<_>>()
                        .join(" "),
                ],
            )?;
        }
    }
    tx.commit()?;
    conn.execute_batch("PRAGMA journal_mode = DELETE")?;
    Ok(())
}

fn parse_kind(value: &str) -> ChapterKind {
    match value {
        "Exercises" => ChapterKind::Exercises,
        "Examples" => ChapterKind::Examples,
        _ => ChapterKind::Text,
    }
}

fn parse_level(value: Option<String>) -> Option<Level> {
    match value.as_deref() {
        Some("Easy") => Some(Level::Easy),
        Some("Intermediate") => Some(Level::Intermediate),
        Some("Advanced") => Some(Level::Advanced),
        _ => None,
    }
}

fn split(value: &str) -> Vec<String> {
    value
        .split_whitespace()
        .map(|part| part.to_string())
        .collect()
}

/// Read a `.wcourse` file back into the domain model.
pub fn read_course(path: &Path) -> Result<Course, StoreError> {
    let conn = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    let mut meta = conn.prepare("SELECT key, value FROM meta")?;
    let meta: std::collections::HashMap<String, String> = meta
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?
        .collect::<Result<_, _>>()?;
    if meta.get("schema_version").map(String::as_str) != Some("1") {
        return Err(StoreError::NotACourse);
    }

    let mut chapters = Vec::new();
    {
        let mut stmt =
            conn.prepare("SELECT id, ord, name, kind, level FROM chapters ORDER BY ord")?;
        let rows = stmt.query_map([], |row| {
            Ok((
                row.get::<_, i64>(0)?,
                row.get::<_, i64>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, String>(3)?,
                row.get::<_, Option<String>>(4)?,
            ))
        })?;
        for row in rows {
            let (id, ord, name, kind, level) = row?;
            chapters.push((
                id,
                Chapter {
                    name,
                    kind: parse_kind(&kind),
                    level: parse_level(level),
                    ord: ord as u32,
                    items: Vec::new(),
                },
            ));
        }
    }

    for (id, chapter) in chapters.iter_mut() {
        let mut stmt = conn.prepare(
            "SELECT ord, name, fen, solution_uci, solution_san, comments_json, preamble,
                    check_plies
             FROM items WHERE chapter_id = ?1 ORDER BY ord",
        )?;
        let rows = stmt.query_map([*id], |row| {
            Ok((
                row.get::<_, i64>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, String>(3)?,
                row.get::<_, String>(4)?,
                row.get::<_, String>(5)?,
                row.get::<_, String>(6)?,
                row.get::<_, String>(7)?,
            ))
        })?;
        for row in rows {
            let (ord, name, fen, uci, san, comments, preamble, checks) = row?;
            chapter.items.push(CourseItem {
                name,
                fen,
                solution_uci: split(&uci),
                solution_san: split(&san),
                comments: serde_json::from_str(&comments).unwrap_or_default(),
                preamble,
                check_plies: split(&checks)
                    .iter()
                    .filter_map(|n| n.parse().ok())
                    .collect(),
                ord: ord as u32,
            });
        }
    }

    Ok(Course {
        name: meta.get("name").cloned().unwrap_or_else(|| "Course".into()),
        source: meta.get("source").cloned().unwrap_or_default(),
        chapters: chapters.into_iter().map(|(_, chapter)| chapter).collect(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_course() -> Course {
        Course {
            name: "Test".into(),
            source: "test.pgn".into(),
            chapters: vec![Chapter {
                name: "4) Easy".into(),
                kind: ChapterKind::Exercises,
                level: Some(Level::Easy),
                ord: 0,
                items: vec![CourseItem {
                    name: "Exercise 1".into(),
                    fen: "6k1/5ppp/8/8/8/8/5PPP/4R1K1 w - - 0 1".into(),
                    solution_uci: vec!["e1e8".into()],
                    solution_san: vec!["Re8#".into()],
                    comments: vec!["\u{2714}".into()],
                    preamble: "Back rank".into(),
                    check_plies: vec![0],
                    ord: 0,
                }],
            }],
        }
    }

    #[test]
    fn round_trips_a_course() {
        let dir = std::env::temp_dir().join("wt-course-store-test");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("course.wcourse");
        let course = sample_course();
        write_course(&path, &course).unwrap();
        let read = read_course(&path).unwrap();
        assert_eq!(read.name, "Test");
        assert_eq!(read.chapters.len(), 1);
        assert_eq!(read.exercise_count(), 1);
        assert_eq!(read.chapters[0].items[0].solution_uci, vec!["e1e8"]);
        assert_eq!(read.chapters[0].items[0].check_plies, vec![0]);
        std::fs::remove_file(&path).ok();
    }
}

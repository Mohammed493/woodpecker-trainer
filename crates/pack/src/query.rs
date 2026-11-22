use std::collections::HashMap;
use std::path::Path;

use rusqlite::types::Value;
use rusqlite::{params_from_iter, Connection, OpenFlags, OptionalExtension};
use serde::{Deserialize, Serialize};

use crate::error::PackError;
use crate::schema;

#[derive(Debug, Clone, Default)]
pub struct PuzzleFilter {
    /// Lichess theme names; empty means any.
    pub themes: Vec<String>,
    pub min_rating: u32,
    pub max_rating: u32,
    /// Ids already served in this session.
    pub exclude: Vec<i64>,
    pub limit: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PuzzleRow {
    pub id: i64,
    pub fen: String,
    pub moves: String,
    pub rating: u32,
    pub popularity: u32,
    pub plays: u32,
    pub themes: Vec<String>,
}

/// Open a pack and verify its schema version.
pub fn open_pack(path: &Path) -> Result<Connection, PackError> {
    let conn = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    let version: Option<String> = conn
        .query_row(
            "SELECT value FROM meta WHERE key = 'schema_version'",
            [],
            |row| row.get(0),
        )
        .optional()?;
    let version: i64 = version
        .ok_or(PackError::NotAPack)?
        .parse()
        .map_err(|_| PackError::NotAPack)?;
    if version != schema::SCHEMA_VERSION {
        return Err(PackError::SchemaVersion(version));
    }
    Ok(conn)
}

pub fn themes(conn: &Connection) -> Result<Vec<(i64, String)>, PackError> {
    let mut stmt = conn.prepare("SELECT id, name FROM themes ORDER BY name")?;
    let rows = stmt.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?;
    Ok(rows.collect::<Result<_, _>>()?)
}

pub fn puzzle_by_id(conn: &Connection, id: i64) -> Result<Option<PuzzleRow>, PackError> {
    let row = conn
        .query_row(
            "SELECT id, fen, moves, rating, popularity, plays FROM puzzles WHERE id = ?1",
            [id],
            |row| {
                Ok(PuzzleRow {
                    id: row.get(0)?,
                    fen: row.get(1)?,
                    moves: row.get(2)?,
                    rating: row.get::<_, i64>(3)? as u32,
                    popularity: row.get::<_, i64>(4)? as u32,
                    plays: row.get::<_, i64>(5)? as u32,
                    themes: Vec::new(),
                })
            },
        )
        .optional()?;

    match row {
        Some(mut puzzle) => {
            puzzle.themes = themes_for(conn, &[puzzle.id])?
                .remove(&puzzle.id)
                .unwrap_or_default();
            Ok(Some(puzzle))
        }
        None => Ok(None),
    }
}

/// Sample puzzles matching a filter. Uses the pack's rating index and theme index.
pub fn sample(conn: &Connection, filter: &PuzzleFilter) -> Result<Vec<PuzzleRow>, PackError> {
    let limit = filter.limit.clamp(1, 1_000);
    let mut sql = String::from(
        "SELECT p.id, p.fen, p.moves, p.rating, p.popularity, p.plays
         FROM puzzles p
         WHERE p.rating BETWEEN ? AND ?",
    );
    let mut values: Vec<Value> = vec![
        Value::Integer(filter.min_rating as i64),
        Value::Integer(filter.max_rating as i64),
    ];

    if !filter.themes.is_empty() {
        let placeholders = vec!["?"; filter.themes.len()].join(", ");
        sql.push_str(&format!(
            " AND EXISTS (
                 SELECT 1 FROM puzzle_themes pt JOIN themes th ON th.id = pt.theme_id
                 WHERE pt.puzzle_id = p.id AND th.name IN ({placeholders})
             )"
        ));
        for theme in &filter.themes {
            values.push(Value::Text(theme.clone()));
        }
    }

    if !filter.exclude.is_empty() {
        let placeholders = vec!["?"; filter.exclude.len()].join(", ");
        sql.push_str(&format!(" AND p.id NOT IN ({placeholders})"));
        for id in &filter.exclude {
            values.push(Value::Integer(*id));
        }
    }

    sql.push_str(" ORDER BY random() LIMIT ?");
    values.push(Value::Integer(limit as i64));

    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map(params_from_iter(values), |row| {
        Ok(PuzzleRow {
            id: row.get(0)?,
            fen: row.get(1)?,
            moves: row.get(2)?,
            rating: row.get::<_, i64>(3)? as u32,
            popularity: row.get::<_, i64>(4)? as u32,
            plays: row.get::<_, i64>(5)? as u32,
            themes: Vec::new(),
        })
    })?;
    let mut puzzles: Vec<PuzzleRow> = rows.collect::<Result<_, _>>()?;

    if !puzzles.is_empty() {
        let ids: Vec<i64> = puzzles.iter().map(|p| p.id).collect();
        let mut tags = themes_for(conn, &ids)?;
        for puzzle in &mut puzzles {
            puzzle.themes = tags.remove(&puzzle.id).unwrap_or_default();
        }
    }

    Ok(puzzles)
}

/// Fetch specific puzzles by id (used by spaced review). Order is not guaranteed.
pub fn puzzles_by_ids(conn: &Connection, ids: &[i64]) -> Result<Vec<PuzzleRow>, PackError> {
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    let placeholders = vec!["?"; ids.len()].join(", ");
    let sql = format!(
        "SELECT id, fen, moves, rating, popularity, plays
         FROM puzzles WHERE id IN ({placeholders})"
    );
    let mut stmt = conn.prepare(&sql)?;
    let mut puzzles: Vec<PuzzleRow> = stmt
        .query_map(params_from_iter(ids.iter()), |row| {
            Ok(PuzzleRow {
                id: row.get(0)?,
                fen: row.get(1)?,
                moves: row.get(2)?,
                rating: row.get::<_, i64>(3)? as u32,
                popularity: row.get::<_, i64>(4)? as u32,
                plays: row.get::<_, i64>(5)? as u32,
                themes: Vec::new(),
            })
        })?
        .collect::<Result<_, _>>()?;

    if !puzzles.is_empty() {
        let found: Vec<i64> = puzzles.iter().map(|p| p.id).collect();
        let mut tags = themes_for(conn, &found)?;
        for puzzle in &mut puzzles {
            puzzle.themes = tags.remove(&puzzle.id).unwrap_or_default();
        }
        // Return in the caller's order so review stays oldest-due first.
        let rank: HashMap<i64, usize> = ids.iter().enumerate().map(|(i, id)| (*id, i)).collect();
        puzzles.sort_by_key(|p| rank.get(&p.id).copied().unwrap_or(usize::MAX));
    }

    Ok(puzzles)
}

fn themes_for(
    conn: &Connection,
    ids: &[i64],
) -> Result<HashMap<i64, Vec<String>>, PackError> {
    let mut out: HashMap<i64, Vec<String>> = HashMap::new();
    if ids.is_empty() {
        return Ok(out);
    }
    let placeholders = vec!["?"; ids.len()].join(", ");
    let sql = format!(
        "SELECT pt.puzzle_id, th.name
         FROM puzzle_themes pt JOIN themes th ON th.id = pt.theme_id
         WHERE pt.puzzle_id IN ({placeholders})"
    );
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map(params_from_iter(ids.iter()), |row| {
        Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?))
    })?;
    for row in rows {
        let (id, name) = row?;
        out.entry(id).or_default().push(name);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filter_is_sane() {
        let filter = PuzzleFilter {
            themes: vec!["fork".into()],
            min_rating: 1200,
            max_rating: 1400,
            exclude: vec![],
            limit: 10,
        };
        assert_eq!(filter.limit, 10);
    }
}

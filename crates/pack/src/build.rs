use std::path::Path;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use rusqlite::{params, Connection, OpenFlags, OptionalExtension};

use crate::error::PackError;
use crate::schema;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Preset {
    Starter,
    Standard,
    Full,
}

impl Preset {
    pub fn name(self) -> &'static str {
        match self {
            Preset::Starter => "starter",
            Preset::Standard => "standard",
            Preset::Full => "full",
        }
    }

    pub fn target_rows(self) -> Option<usize> {
        match self {
            Preset::Starter => Some(20_000),
            Preset::Standard => Some(250_000),
            Preset::Full => None,
        }
    }

    pub fn quality(self) -> Quality {
        match self {
            Preset::Starter => Quality {
                min_popularity: 90,
                min_plays: 300,
                max_rd: 75,
                min_rating: 600,
                max_rating: 2200,
            },
            Preset::Standard => Quality {
                min_popularity: 80,
                min_plays: 100,
                max_rd: 100,
                min_rating: 600,
                max_rating: 2400,
            },
            Preset::Full => Quality {
                min_popularity: 0,
                min_plays: 0,
                max_rd: u32::MAX,
                min_rating: 0,
                max_rating: u32::MAX,
            },
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Quality {
    pub min_popularity: u32,
    pub min_plays: u32,
    pub max_rd: u32,
    pub min_rating: u32,
    pub max_rating: u32,
}

impl Quality {
    pub fn where_sql(self, alias: &str) -> String {
        format!(
            "{a}.popularity >= {pop} AND {a}.nb_plays >= {plays} \
             AND {a}.rating_deviation <= {rd} AND {a}.rating BETWEEN {lo} AND {hi}",
            a = alias,
            pop = self.min_popularity,
            plays = self.min_plays,
            rd = self.max_rd,
            lo = self.min_rating,
            hi = self.max_rating,
        )
    }
}

#[derive(Debug, Clone)]
pub struct BuildOptions {
    pub preset: Preset,
    /// Override the preset row target.
    pub target_rows: Option<usize>,
    /// Themes with fewer source puzzles than this are copied in full.
    pub rare_theme_threshold: usize,
    /// Stored in the pack metadata for reproducibility.
    pub seed: u64,
}

impl Default for BuildOptions {
    fn default() -> Self {
        Self {
            preset: Preset::Standard,
            target_rows: None,
            rare_theme_threshold: 3_000,
            seed: 0x5EED_1234,
        }
    }
}

#[derive(Debug, Clone)]
pub struct Progress {
    pub stage: &'static str,
    pub done: u64,
    pub total: Option<u64>,
}

#[derive(Debug, Clone)]
pub struct BuildReport {
    pub puzzles: i64,
    pub themes: i64,
    pub theme_links: i64,
    pub bytes: u64,
    pub elapsed_ms: u128,
}

/// Build a pack from a Lichess-style SQLite database.
pub fn build_pack(
    source: &Path,
    out: &Path,
    options: &BuildOptions,
    mut on_progress: impl FnMut(Progress),
) -> Result<BuildReport, PackError> {
    let started = Instant::now();
    let source_str = source.to_string_lossy().to_string();

    if source == out {
        return Err(PackError::SameFile);
    }
    if out.exists() {
        std::fs::remove_file(out)?;
    }
    if let Some(parent) = out.parent() {
        std::fs::create_dir_all(parent)?;
    }

    // --- validate the source -------------------------------------------------------------
    let src = Connection::open_with_flags(source, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    let has_puzzles: Option<String> = src
        .query_row(
            "SELECT name FROM sqlite_master WHERE type = 'table' AND name = 'puzzles'",
            [],
            |row| row.get(0),
        )
        .optional()?;
    if has_puzzles.is_none() {
        return Err(PackError::InvalidSource(source_str));
    }

    // --- destination ---------------------------------------------------------------------
    let out_conn = Connection::open(out)?;
    out_conn.execute_batch(
        "PRAGMA page_size = 4096;
         PRAGMA journal_mode = OFF;
         PRAGMA synchronous = OFF;
         PRAGMA temp_store = MEMORY;
         PRAGMA cache_size = -262144;",
    )?;
    out_conn.execute("ATTACH DATABASE ?1 AS src", params![source_str])?;
    out_conn.execute_batch(schema::SCHEMA_SQL)?;

    on_progress(Progress { stage: "themes", done: 0, total: None });
    out_conn.execute("INSERT INTO themes(id, name) SELECT id, name FROM src.themes", [])?;

    let quality = options.preset.quality();
    let quality_where = quality.where_sql("p");
    let quality_count: i64 = out_conn.query_row(
        &format!("SELECT count(*) FROM src.puzzles p WHERE {quality_where}"),
        [],
        |row| row.get(0),
    )?;

    let total_links: i64 = out_conn
        .query_row("SELECT count(*) FROM src.puzzle_themes", [], |row| row.get(0))
        .unwrap_or(0);

    // --- selection -----------------------------------------------------------------------
    if options.preset == Preset::Full {
        on_progress(Progress { stage: "puzzles", done: 0, total: None });
        out_conn.execute_batch("BEGIN")?;
        out_conn.execute(
            "INSERT INTO puzzles(id, fen, moves, rating, rd, popularity, plays)
             SELECT id, fen, moves, rating, rating_deviation, popularity, nb_plays FROM src.puzzles",
            [],
        )?;
        on_progress(Progress { stage: "theme links", done: 0, total: None });
        out_conn.execute(
            "INSERT INTO puzzle_themes(theme_id, rating, puzzle_id)
             SELECT pt.theme_id, p.rating, pt.puzzle_id
             FROM src.puzzle_themes pt JOIN src.puzzles p ON p.id = pt.puzzle_id",
            [],
        )?;
        out_conn.execute_batch("COMMIT")?;
    } else {
        let target = options
            .target_rows
            .or_else(|| options.preset.target_rows())
            .unwrap_or(250_000);

        out_conn.execute_batch("CREATE TABLE _selected(id INTEGER PRIMARY KEY)")?;

        // 1. every puzzle of a rare theme, so rare motifs are always trainable
        on_progress(Progress { stage: "rare themes", done: 0, total: None });
        let rare: Vec<(i64, i64)> = {
            let mut stmt = out_conn.prepare(
                "SELECT theme_id, n FROM (
                     SELECT theme_id, count(*) AS n FROM src.puzzle_themes GROUP BY theme_id
                 ) WHERE n < ?1 ORDER BY n",
            )?;
            let rows = stmt.query_map(params![options.rare_theme_threshold as i64], |row| {
                Ok((row.get(0)?, row.get(1)?))
            })?;
            rows.collect::<Result<_, _>>()?
        };

        let mut insert_theme = out_conn.prepare(&format!(
            "INSERT OR IGNORE INTO _selected(id)
             SELECT p.id FROM src.puzzle_themes pt JOIN src.puzzles p ON p.id = pt.puzzle_id
             WHERE pt.theme_id = ?1 AND {quality_where}"
        ))?;
        for (index, (theme_id, _)) in rare.iter().enumerate() {
            insert_theme.execute(params![theme_id])?;
            on_progress(Progress {
                stage: "rare themes",
                done: index as u64 + 1,
                total: Some(rare.len() as u64),
            });
        }
        drop(insert_theme);

        let mut selected: i64 =
            out_conn.query_row("SELECT count(*) FROM _selected", [], |row| row.get(0))?;

        // 2. deterministic stride fill
        if selected < target as i64 && quality_count > selected {
            let remaining = target as i64 - selected;
            let stride = (quality_count / remaining).max(1);
            if stride > 1 {
                on_progress(Progress { stage: "sampling", done: 0, total: Some(remaining as u64) });
                out_conn.execute(
                    &format!(
                        "INSERT OR IGNORE INTO _selected(id)
                         SELECT p.id FROM src.puzzles p
                         WHERE {quality_where} AND (p.id % ?1) = 0 LIMIT ?2"
                    ),
                    params![stride as i64, remaining as i64],
                )?;
                selected = out_conn.query_row("SELECT count(*) FROM _selected", [], |row| row.get(0))?;
            }
        }

        // 3. fallback: random fill if the stride was too coarse
        if selected < target as i64 && quality_count > selected {
            let remaining = target as i64 - selected;
            on_progress(Progress { stage: "filling", done: 0, total: Some(remaining as u64) });
            out_conn.execute(
                &format!(
                    "INSERT OR IGNORE INTO _selected(id)
                     SELECT p.id FROM src.puzzles p WHERE {quality_where}
                     ORDER BY random() LIMIT ?1"
                ),
                params![remaining as i64],
            )?;
        }

        on_progress(Progress { stage: "copying puzzles", done: 0, total: None });
        out_conn.execute_batch("BEGIN")?;
        out_conn.execute(
            "INSERT INTO puzzles(id, fen, moves, rating, rd, popularity, plays)
             SELECT p.id, p.fen, p.moves, p.rating, p.rating_deviation, p.popularity, p.nb_plays
             FROM _selected s JOIN src.puzzles p ON p.id = s.id",
            [],
        )?;
        on_progress(Progress { stage: "copying theme links", done: 0, total: None });
        out_conn.execute(
            "INSERT INTO puzzle_themes(theme_id, rating, puzzle_id)
             SELECT pt.theme_id, p.rating, pt.puzzle_id
             FROM _selected s
             JOIN src.puzzle_themes pt ON pt.puzzle_id = s.id
             JOIN src.puzzles p ON p.id = s.id",
            [],
        )?;
        out_conn.execute_batch("COMMIT")?;
        out_conn.execute_batch("DROP TABLE _selected")?;
        on_progress(Progress { stage: "indexes", done: 0, total: None });
    }

    // The source is no longer needed; detach before ANALYZE/VACUUM so SQLite can compact in peace.
    out_conn.execute_batch("DETACH DATABASE src")?;

    on_progress(Progress { stage: "indexes", done: 0, total: None });
    out_conn.execute_batch(schema::INDEX_SQL)?;

    on_progress(Progress { stage: "bands", done: 0, total: None });
    out_conn.execute(
        "INSERT INTO theme_bands(theme_id, band, n)
         SELECT theme_id, rating / 50, count(*) FROM puzzle_themes GROUP BY theme_id, rating / 50",
        [],
    )?;

    // --- metadata ------------------------------------------------------------------------
    let puzzles: i64 = out_conn.query_row("SELECT count(*) FROM puzzles", [], |row| row.get(0))?;
    if puzzles == 0 {
        return Err(PackError::Empty);
    }
    let themes: i64 = out_conn.query_row("SELECT count(*) FROM themes", [], |row| row.get(0))?;
    let theme_links: i64 =
        out_conn.query_row("SELECT count(*) FROM puzzle_themes", [], |row| row.get(0))?;
    let built_at = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);

    let filters = serde_json::json!({
        "min_popularity": quality.min_popularity,
        "min_plays": quality.min_plays,
        "max_rd": quality.max_rd,
        "min_rating": quality.min_rating,
        "max_rating": quality.max_rating,
        "target_rows": options.target_rows.or_else(|| options.preset.target_rows()),
        "rare_theme_threshold": options.rare_theme_threshold,
    });

    {
        let mut meta = out_conn.prepare("INSERT INTO meta(key, value) VALUES (?1, ?2)")?;
        meta.execute(params!["schema_version", schema::SCHEMA_VERSION.to_string()])?;
        meta.execute(params!["preset", options.preset.name()])?;
        meta.execute(params!["source", source_str])?;
        meta.execute(params!["source_puzzles", quality_count.to_string()])?;
        meta.execute(params!["source_theme_links", total_links.to_string()])?;
        meta.execute(params!["puzzle_count", puzzles.to_string()])?;
        meta.execute(params!["built_at", built_at.to_string()])?;
        meta.execute(params!["seed", options.seed.to_string()])?;
        meta.execute(params!["filters", filters.to_string()])?;
    }

    on_progress(Progress { stage: "analyze", done: 0, total: None });
    out_conn.execute_batch("ANALYZE")?;

    on_progress(Progress { stage: "compact", done: 0, total: None });
    out_conn.execute_batch("VACUUM")?;

    let bytes = std::fs::metadata(out).map(|m| m.len()).unwrap_or(0);

    Ok(BuildReport {
        puzzles,
        themes,
        theme_links,
        bytes,
        elapsed_ms: started.elapsed().as_millis(),
    })
}

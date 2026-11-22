//! Desktop shell: exposes puzzle packs and courses to the Svelte frontend.

use std::path::{Path, PathBuf};

use serde::Serialize;
use tauri::{AppHandle, Manager};
use wt_pack::query::{self, PuzzleFilter};

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct PackSummary {
    path: String,
    name: String,
    puzzles: i64,
    preset: Option<String>,
    built_at: Option<i64>,
    bytes: u64,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct CourseSummary {
    path: String,
    name: String,
    source: String,
    exercises: usize,
    chapters: usize,
    bytes: u64,
}

fn data_dir(app: &AppHandle) -> Result<PathBuf, String> {
    let dir = app
        .path()
        .app_data_dir()
        .map_err(|e| format!("no app data directory: {e}"))?;
    std::fs::create_dir_all(dir.join("packs")).map_err(|e| e.to_string())?;
    std::fs::create_dir_all(dir.join("courses")).map_err(|e| e.to_string())?;
    Ok(dir)
}

fn packs_dir(app: &AppHandle) -> Result<PathBuf, String> {
    Ok(data_dir(app)?.join("packs"))
}

fn courses_dir(app: &AppHandle) -> Result<PathBuf, String> {
    Ok(data_dir(app)?.join("courses"))
}

fn meta(conn: &rusqlite::Connection, key: &str) -> Option<String> {
    conn.query_row("SELECT value FROM meta WHERE key = ?1", [key], |row| {
        row.get::<_, String>(0)
    })
    .ok()
}

fn summarize_pack(path: &Path) -> Option<PackSummary> {
    let conn = query::open_pack(path).ok()?;
    let puzzles: i64 = conn
        .query_row("SELECT count(*) FROM puzzles", [], |row| row.get(0))
        .ok()?;
    Some(PackSummary {
        path: path.to_string_lossy().to_string(),
        name: path
            .file_stem()
            .map(|s| s.to_string_lossy().replace(['-', '_'], " "))
            .unwrap_or_else(|| "Puzzle pack".into()),
        puzzles,
        preset: meta(&conn, "preset"),
        built_at: meta(&conn, "built_at").and_then(|v| v.parse().ok()),
        bytes: std::fs::metadata(path).map(|m| m.len()).unwrap_or(0),
    })
}

fn summarize_course(path: &Path) -> Option<CourseSummary> {
    let course = wt_course::read_course(path).ok()?;
    let exercises = course.exercise_count();
    let chapters = course.chapters.len();
    Some(CourseSummary {
        path: path.to_string_lossy().to_string(),
        name: course.name,
        source: course.source,
        exercises,
        chapters,
        bytes: std::fs::metadata(path).map(|m| m.len()).unwrap_or(0),
    })
}

#[tauri::command]
fn list_packs(app: AppHandle) -> Result<Vec<PackSummary>, String> {
    let dir = packs_dir(&app)?;
    let mut out = Vec::new();
    for entry in std::fs::read_dir(dir).map_err(|e| e.to_string())?.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        if let Some(summary) = summarize_pack(&path) {
            out.push(summary);
        }
    }
    out.sort_by(|a, b| b.puzzles.cmp(&a.puzzles));
    Ok(out)
}

#[tauri::command]
fn import_pack(app: AppHandle, source: String) -> Result<PackSummary, String> {
    let source = PathBuf::from(source);
    if !source.is_file() {
        return Err(format!("{} does not exist", source.display()));
    }
    // Validate before copying so a wrong file never lands in the data directory.
    query::open_pack(&source).map_err(|e| format!("not a puzzle pack: {e}"))?;
    let name = source
        .file_name()
        .ok_or_else(|| "invalid file name".to_string())?;
    let target = packs_dir(&app)?.join(name);
    if target != source {
        std::fs::copy(&source, &target).map_err(|e| e.to_string())?;
    }
    summarize_pack(&target).ok_or_else(|| "could not read the copied pack".into())
}

#[tauri::command]
fn delete_pack(app: AppHandle, path: String) -> Result<(), String> {
    let path = PathBuf::from(path);
    let dir = packs_dir(&app)?;
    let dir = dir.canonicalize().map_err(|e| e.to_string())?;
    let file = path.canonicalize().map_err(|e| e.to_string())?;
    if !file.starts_with(&dir) {
        return Err("refusing to delete a file outside the packs directory".into());
    }
    std::fs::remove_file(file).map_err(|e| e.to_string())
}

#[tauri::command]
fn pack_themes(path: String) -> Result<Vec<ThemeRow>, String> {
    let conn = query::open_pack(Path::new(&path)).map_err(|e| e.to_string())?;
    let rows = query::themes(&conn).map_err(|e| e.to_string())?;
    Ok(rows
        .into_iter()
        .map(|(id, name)| ThemeRow { id, name })
        .collect())
}

#[derive(Debug, Serialize)]
struct ThemeRow {
    id: i64,
    name: String,
}

#[tauri::command]
fn sample_pack(
    path: String,
    themes: Vec<String>,
    min_rating: u32,
    max_rating: u32,
    exclude: Vec<i64>,
    limit: usize,
) -> Result<Vec<query::PuzzleRow>, String> {
    let conn = query::open_pack(Path::new(&path)).map_err(|e| e.to_string())?;
    let filter = PuzzleFilter {
        themes,
        min_rating,
        max_rating,
        exclude,
        limit,
    };
    query::sample(&conn, &filter).map_err(|e| e.to_string())
}

#[tauri::command]
fn puzzles_by_id(
    path: String,
    ids: Vec<i64>,
) -> Result<Vec<query::PuzzleRow>, String> {
    let conn = query::open_pack(Path::new(&path)).map_err(|e| e.to_string())?;
    query::puzzles_by_ids(&conn, &ids).map_err(|e| e.to_string())
}

#[tauri::command]
fn list_courses(app: AppHandle) -> Result<Vec<CourseSummary>, String> {
    let dir = courses_dir(&app)?;
    let mut out = Vec::new();
    for entry in std::fs::read_dir(dir).map_err(|e| e.to_string())?.flatten() {
        let path = entry.path();
        // WAL side files are not courses.
        if path.extension().and_then(|e| e.to_str()) != Some("wcourse") {
            continue;
        }
        if let Some(summary) = summarize_course(&path) {
            out.push(summary);
        }
    }
    Ok(out)
}

#[tauri::command]
fn import_course(app: AppHandle, pgn: String, name: Option<String>) -> Result<CourseSummary, String> {
    let pgn_path = PathBuf::from(&pgn);
    let text = std::fs::read_to_string(&pgn_path)
        .or_else(|_| std::fs::read(&pgn_path).map(|bytes| String::from_utf8_lossy(&bytes).into_owned()))
        .map_err(|e| format!("reading {}: {e}", pgn_path.display()))?;

    let title = name.unwrap_or_else(|| {
        pgn_path
            .file_stem()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_else(|| "Imported course".into())
    });
    let report = wt_course::parse_course(&text, &title, &pgn);
    if report.course.exercise_count() == 0 {
        return Err("no trainable positions found in that PGN".into());
    }

    let safe: String = title
        .chars()
        .map(|c| if c.is_alphanumeric() || c == ' ' || c == '-' { c } else { '-' })
        .collect();
    let target = courses_dir(&app)?.join(format!("{}.wcourse", safe.trim()));
    wt_course::write_course(&target, &report.course).map_err(|e| e.to_string())?;
    summarize_course(&target).ok_or_else(|| "could not read the imported course".into())
}

#[tauri::command]
fn open_course(path: String) -> Result<wt_course::Course, String> {
    wt_course::read_course(Path::new(&path)).map_err(|e| e.to_string())
}

#[tauri::command]
fn delete_course(app: AppHandle, path: String) -> Result<(), String> {
    let path = PathBuf::from(path);
    let dir = courses_dir(&app)?.canonicalize().map_err(|e| e.to_string())?;
    let file = path.canonicalize().map_err(|e| e.to_string())?;
    if !file.starts_with(&dir) {
        return Err("refusing to delete a file outside the courses directory".into());
    }
    std::fs::remove_file(file).map_err(|e| e.to_string())?;
    let wal = PathBuf::from(format!("{}-wal", path.to_string_lossy()));
    std::fs::remove_file(wal).ok();
    Ok(())
}

#[tauri::command]
fn data_directory(app: AppHandle) -> Result<String, String> {
    Ok(data_dir(&app)?.to_string_lossy().to_string())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .invoke_handler(tauri::generate_handler![
            list_packs,
            import_pack,
            delete_pack,
            pack_themes,
            sample_pack,
            puzzles_by_id,
            list_courses,
            import_course,
            open_course,
            delete_course,
            data_directory
        ])
        .run(tauri::generate_context!())
        .expect("error while running Woodpecker Trainer");
}

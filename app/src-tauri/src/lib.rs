//! Desktop shell: exposes puzzle packs and courses to the Svelte frontend.

use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};
use wt_pack::query::{self, PuzzleFilter};

use base64::{engine::general_purpose::STANDARD as BASE64, Engine as _};

/// The OAuth redirect uses a loopback listener on an OS-assigned free port, so it never
/// collides with another program (AnkiConnect, for example, owns 8765).
const OAUTH_TIMEOUT: Duration = Duration::from_secs(300);

#[derive(Default)]
struct OAuthState {
    listener: Mutex<Option<TcpListener>>,
    cancelled: Arc<AtomicBool>,
}

const CALLBACK_PAGE: &str = r#"<!doctype html>
<html lang="en"><head><meta charset="utf-8"><title>Woodpecker Trainer</title>
<style>
body{margin:0;min-height:100vh;display:grid;place-items:center;background:#0e1116;color:#e8edf4;
font-family:'Segoe UI',system-ui,sans-serif}
main{max-width:420px;padding:32px;text-align:center}
h1{font-size:20px;margin:0 0 8px}
p{color:#9aa7b8;line-height:1.5;margin:0}
</style></head>
<body><main><h1>Sign-in complete</h1>
<p>You can close this tab and return to Woodpecker Trainer.</p></main></body></html>"#;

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

/// A course plus the timestamp used to pick the newer copy during cloud sync.
#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct SyncCourse {
    course: wt_course::Course,
    modified_at: u64,
}

fn modified_ms(path: &Path) -> u64 {
    std::fs::metadata(path)
        .ok()
        .and_then(|meta| meta.modified().ok())
        .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
        .map(|duration| duration.as_millis() as u64)
        .unwrap_or(0)
}

fn set_modified_ms(path: &Path, modified_at: u64) -> Result<(), String> {
    if modified_at == 0 {
        return Ok(());
    }
    let time = UNIX_EPOCH + Duration::from_millis(modified_at);
    let file = std::fs::OpenOptions::new()
        .write(true)
        .open(path)
        .map_err(|e| e.to_string())?;
    file.set_modified(time).map_err(|e| e.to_string())
}

fn course_file_name(title: &str) -> Result<String, String> {
    let safe: String = title
        .chars()
        .map(|c| if c.is_alphanumeric() || c == ' ' || c == '-' { c } else { '-' })
        .collect();
    let safe = safe.trim();
    if safe.is_empty() {
        return Err("course name is empty".into());
    }
    Ok(format!("{safe}.wcourse"))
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

/// Rolling progress snapshots kept next to packs and courses.
const BACKUP_LIMIT: usize = 10;
const BACKUP_MAX_BYTES: u64 = 16 * 1024 * 1024;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct BackupInfo {
    name: String,
    bytes: u64,
    /// Milliseconds since the Unix epoch.
    modified_at: u64,
}

fn backups_dir(app: &AppHandle) -> Result<PathBuf, String> {
    let dir = data_dir(app)?.join("backups");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    Ok(dir)
}

/// Backup files are created here, so only accept `wt-<digits>.json` in this directory.
fn is_backup_name(name: &str) -> bool {
    if !name.starts_with("wt-") || !name.ends_with(".json") {
        return false;
    }
    let middle = &name[3..name.len() - 5];
    !middle.is_empty() && middle.chars().all(|c| c.is_ascii_digit())
}

fn backup_path(app: &AppHandle, name: &str) -> Result<PathBuf, String> {
    if !is_backup_name(name) {
        return Err("invalid backup name".into());
    }
    Ok(backups_dir(app)?.join(name))
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn backup_info(path: &Path) -> Option<BackupInfo> {
    let meta = std::fs::metadata(path).ok()?;
    let name = path.file_name()?.to_string_lossy().into_owned();
    if !is_backup_name(&name) {
        return None;
    }
    let modified_at = meta
        .modified()
        .ok()
        .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0);
    Some(BackupInfo {
        name,
        bytes: meta.len(),
        modified_at,
    })
}

fn list_backup_infos(dir: &Path) -> Vec<BackupInfo> {
    let mut items: Vec<BackupInfo> = std::fs::read_dir(dir)
        .map(|entries| {
            entries
                .filter_map(|entry| entry.ok())
                .filter_map(|entry| backup_info(&entry.path()))
                .collect()
        })
        .unwrap_or_default();
    items.sort_by(|a, b| {
        b.modified_at
            .cmp(&a.modified_at)
            .then_with(|| b.name.cmp(&a.name))
    });
    items
}

#[tauri::command]
fn backup_write(app: AppHandle, data: String) -> Result<BackupInfo, String> {
    if data.len() as u64 > BACKUP_MAX_BYTES {
        return Err("backup is too large".into());
    }
    let value: serde_json::Value =
        serde_json::from_str(&data).map_err(|e| format!("backup is not valid JSON: {e}"))?;
    if !value.is_object() {
        return Err("backup must be a JSON object".into());
    }

    let dir = backups_dir(&app)?;
    let mut stamp = now_ms();
    let mut path = dir.join(format!("wt-{stamp}.json"));
    while path.exists() {
        stamp += 1;
        path = dir.join(format!("wt-{stamp}.json"));
    }
    std::fs::write(&path, data.as_bytes()).map_err(|e| e.to_string())?;

    let items = list_backup_infos(&dir);
    for old in items.iter().skip(BACKUP_LIMIT) {
        let _ = std::fs::remove_file(dir.join(&old.name));
    }

    backup_info(&path).ok_or_else(|| "backup was written but could not be read back".to_string())
}

#[tauri::command]
fn backup_list(app: AppHandle) -> Result<Vec<BackupInfo>, String> {
    Ok(list_backup_infos(&backups_dir(&app)?))
}

#[tauri::command]
fn backup_read(app: AppHandle, name: String) -> Result<String, String> {
    let path = backup_path(&app, &name)?;
    let meta = std::fs::metadata(&path).map_err(|_| "backup not found".to_string())?;
    if meta.len() > BACKUP_MAX_BYTES {
        return Err("backup is too large".into());
    }
    std::fs::read_to_string(&path).map_err(|e| e.to_string())
}

#[tauri::command]
fn backup_delete(app: AppHandle, name: String) -> Result<(), String> {
    std::fs::remove_file(backup_path(&app, &name)?).map_err(|e| e.to_string())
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

/// Install a pack transferred from the web view. Android file pickers hand the
/// web layer a `content://` URI, which native code cannot open by path, so the
/// frontend sends the bytes instead.
fn install_pack(app: &AppHandle, name: &str, bytes: &[u8]) -> Result<PackSummary, String> {
    let file_name = Path::new(name)
        .file_name()
        .and_then(|n| n.to_str())
        .filter(|n| !n.is_empty())
        .unwrap_or("imported.wpack")
        .to_string();
    let dir = packs_dir(app)?;
    let temp = dir.join(format!(".incoming-{}.tmp", std::process::id()));
    std::fs::write(&temp, bytes).map_err(|e| e.to_string())?;
    if let Err(e) = query::open_pack(&temp) {
        std::fs::remove_file(&temp).ok();
        return Err(format!("not a puzzle pack: {e}"));
    }
    let target = dir.join(file_name);
    // Windows refuses to rename over an existing file, so drop the old pack first.
    std::fs::remove_file(&target).ok();
    std::fs::rename(&temp, &target).map_err(|e| {
        std::fs::remove_file(&temp).ok();
        e.to_string()
    })?;
    summarize_pack(&target).ok_or_else(|| "could not read the copied pack".into())
}

#[tauri::command]
fn import_pack_base64(app: AppHandle, name: String, data: String) -> Result<PackSummary, String> {
    let bytes = BASE64
        .decode(data.as_bytes())
        .map_err(|e| format!("invalid file data: {e}"))?;
    install_pack(&app, &name, &bytes)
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
    install_course(&app, &text, &title, &pgn)
}

/// Parse a PGN and store it as a course. Shared by the path-based desktop
/// import and the byte-based import used on Android.
fn install_course(
    app: &AppHandle,
    text: &str,
    title: &str,
    source: &str,
) -> Result<CourseSummary, String> {
    let report = wt_course::parse_course(text, title, source);
    if report.course.exercise_count() == 0 {
        return Err("no trainable positions found in that PGN".into());
    }

    let target = courses_dir(app)?.join(course_file_name(title)?);
    wt_course::write_course(&target, &report.course).map_err(|e| e.to_string())?;
    summarize_course(&target).ok_or_else(|| "could not read the imported course".into())
}

fn export_courses_from(dir: &Path) -> Result<Vec<SyncCourse>, String> {
    let mut out = Vec::new();
    for entry in std::fs::read_dir(dir).map_err(|e| e.to_string())?.flatten() {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("wcourse") {
            continue;
        }
        let Ok(course) = wt_course::read_course(&path) else {
            continue;
        };
        out.push(SyncCourse {
            modified_at: modified_ms(&path),
            course,
        });
    }
    out.sort_by(|a, b| a.course.name.cmp(&b.course.name));
    Ok(out)
}

fn import_courses_into(dir: &Path, courses: Vec<SyncCourse>) -> Result<usize, String> {
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let mut installed = 0;
    for incoming in courses {
        if incoming.course.exercise_count() == 0 {
            continue;
        }
        let target = dir.join(course_file_name(&incoming.course.name)?);
        if target.exists() {
            if incoming.modified_at < modified_ms(&target) {
                continue;
            }
            if let Ok(existing) = wt_course::read_course(&target) {
                if existing == incoming.course {
                    let _ = set_modified_ms(&target, incoming.modified_at);
                    continue;
                }
            }
        }
        wt_course::write_course(&target, &incoming.course).map_err(|e| e.to_string())?;
        set_modified_ms(&target, incoming.modified_at)?;
        installed += 1;
    }
    Ok(installed)
}

/// Every locally installed course, for the private cloud sync row.
#[tauri::command]
fn export_courses(app: AppHandle) -> Result<Vec<SyncCourse>, String> {
    export_courses_from(&courses_dir(&app)?)
}

/// Install courses pulled from the private cloud sync row. Existing files are only
/// replaced when the incoming copy is newer, or when the local file is missing.
#[tauri::command]
fn import_courses(app: AppHandle, courses: Vec<SyncCourse>) -> Result<usize, String> {
    import_courses_into(&courses_dir(&app)?, courses)
}

#[tauri::command]
fn import_course_base64(app: AppHandle, name: String, data: String) -> Result<CourseSummary, String> {
    let bytes = BASE64
        .decode(data.as_bytes())
        .map_err(|e| format!("invalid file data: {e}"))?;
    let text = String::from_utf8_lossy(&bytes);
    let title = Path::new(&name)
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "Imported course".into());
    install_course(&app, &text, &title, &name)
}

/// The largest shared PGN the link importer will accept.
const MAX_SHARED_PGN_BYTES: usize = 5_000_000;

/// Fetch a shared PGN over https. Kept separate from the command so the
/// network path can be exercised without a Tauri app handle.
fn download_shared_pgn(url: &str) -> Result<String, String> {
    if !url.starts_with("https://") {
        return Err("only https:// links are supported".into());
    }
    let response = ureq::get(url)
        .timeout(Duration::from_secs(20))
        .call()
        .map_err(|e| format!("download failed: {e}"))?;
    let text = response
        .into_string()
        .map_err(|e| format!("reading the download: {e}"))?;
    if text.len() > MAX_SHARED_PGN_BYTES {
        return Err("that PGN is larger than 5 MB".into());
    }
    Ok(text)
}

/// Download a shared PGN. The request runs in Rust, so a host without CORS
/// headers still works; only https is accepted and the body is size-capped.
#[tauri::command]
fn import_course_url(
    app: AppHandle,
    url: String,
    name: Option<String>,
) -> Result<CourseSummary, String> {
    let text = download_shared_pgn(&url)?;

    let fallback = url
        .split('?')
        .next()
        .unwrap_or(&url)
        .rsplit('/')
        .next()
        .unwrap_or("")
        .trim_end_matches(".pgn")
        .to_string();
    let title = name
        .filter(|value| !value.trim().is_empty())
        .unwrap_or_else(|| {
            if fallback.is_empty() {
                "Imported course".into()
            } else {
                fallback
            }
        });
    install_course(&app, &text, &title, &url)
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

#[tauri::command]
fn oauth_begin(state: tauri::State<'_, OAuthState>) -> Result<u16, String> {
    let listener = TcpListener::bind(("127.0.0.1", 0))
        .map_err(|e| format!("cannot open a loopback listener: {e}"))?;
    let port = listener
        .local_addr()
        .map_err(|e| format!("cannot read the loopback address: {e}"))?
        .port();
    listener.set_nonblocking(true).map_err(|e| e.to_string())?;
    state.cancelled.store(false, Ordering::SeqCst);
    *state
        .listener
        .lock()
        .map_err(|_| "sign-in state is poisoned")? = Some(listener);
    Ok(port)
}

#[tauri::command]
fn oauth_cancel(state: tauri::State<'_, OAuthState>) {
    state.cancelled.store(true, Ordering::SeqCst);
    if let Ok(mut listener) = state.listener.lock() {
        listener.take();
    }
}

#[tauri::command]
async fn oauth_wait(state: tauri::State<'_, OAuthState>) -> Result<String, String> {
    let listener = state
        .listener
        .lock()
        .map_err(|_| "sign-in state is poisoned")?
        .take()
        .ok_or("sign-in was not started")?;
    let cancelled = state.cancelled.clone();
    tauri::async_runtime::spawn_blocking(move || wait_for_oauth(listener, cancelled))
        .await
        .map_err(|e| format!("sign-in task failed: {e}"))?
}

fn wait_for_oauth(listener: TcpListener, cancelled: Arc<AtomicBool>) -> Result<String, String> {
    let deadline = Instant::now() + OAUTH_TIMEOUT;
    loop {
        if cancelled.load(Ordering::SeqCst) {
            return Err("cancelled".into());
        }
        match listener.accept() {
            Ok((mut stream, _)) => {
                stream.set_read_timeout(Some(Duration::from_secs(5))).ok();
                let mut buffer = [0u8; 8192];
                let read = match stream.read(&mut buffer) {
                    Ok(0) => continue,
                    Ok(read) => read,
                    Err(_) => continue,
                };
                let request = String::from_utf8_lossy(&buffer[..read]);
                let target = request
                    .lines()
                    .next()
                    .and_then(|line| line.split_whitespace().nth(1))
                    .unwrap_or("/")
                    .to_string();

                if target.starts_with("/callback") {
                    write_http(&mut stream, 200, "OK", CALLBACK_PAGE)?;
                    return Ok(target);
                }
                write_http(&mut stream, 404, "Not Found", "Not found")?;
            }
            Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                if Instant::now() >= deadline {
                    return Err("Google sign-in timed out".into());
                }
                std::thread::sleep(Duration::from_millis(100));
            }
            Err(error) => return Err(error.to_string()),
        }
    }
}

fn write_http(
    stream: &mut std::net::TcpStream,
    status: u16,
    reason: &str,
    body: &str,
) -> Result<(), String> {
    let response = format!(
        "HTTP/1.1 {status} {reason}\r\nContent-Type: text/html; charset=utf-8\r\nCache-Control: no-store\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    stream
        .write_all(response.as_bytes())
        .map_err(|e| e.to_string())?;
    stream.flush().map_err(|e| e.to_string())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let builder = tauri::Builder::default()
        .manage(OAuthState::default())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_deep_link::init());

    // The updater and process plugins are desktop-only; Android ships new APKs instead.
    #[cfg(desktop)]
    let builder = builder
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_process::init());

    // Android checks GitHub Releases itself, downloads the APK, and opens the
    // system installer (the OS always asks the user to confirm).
    #[cfg(mobile)]
    let builder = builder
        .plugin(tauri_plugin_upload::init())
        .plugin(tauri_plugin_android_installer::init());

    builder
        .invoke_handler(tauri::generate_handler![
            list_packs,
            import_pack,
            import_pack_base64,
            delete_pack,
            pack_themes,
            sample_pack,
            puzzles_by_id,
            list_courses,
            import_course,
            import_course_base64,
            import_course_url,
            open_course,
            delete_course,
            export_courses,
            import_courses,
            data_directory,
            oauth_begin,
            oauth_wait,
            oauth_cancel,
            backup_write,
            backup_list,
            backup_read,
            backup_delete
        ])
        .run(tauri::generate_context!())
        .expect("error while running Woodpecker Trainer");
}

#[cfg(test)]
mod oauth_tests {
    use super::*;

    fn listener() -> (TcpListener, u16) {
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        listener.set_nonblocking(true).unwrap();
        (listener, port)
    }

    #[test]
    fn captures_the_callback_target() {
        let (listener, port) = listener();
        let waiter = std::thread::spawn(move || {
            wait_for_oauth(listener, Arc::new(AtomicBool::new(false)))
        });

        let mut stream = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
        write!(
            stream,
            "GET /callback?code=abc123 HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n"
        )
        .unwrap();
        stream.flush().unwrap();

        assert_eq!(waiter.join().unwrap().unwrap(), "/callback?code=abc123");
    }

    #[test]
    fn ignores_other_paths_until_the_callback() {
        let (listener, port) = listener();
        let waiter = std::thread::spawn(move || {
            wait_for_oauth(listener, Arc::new(AtomicBool::new(false)))
        });

        let mut favicon = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
        write!(favicon, "GET /favicon.ico HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n").unwrap();
        let mut response = [0u8; 256];
        let _ = favicon.read(&mut response);
        drop(favicon);

        let mut callback = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
        write!(callback, "GET /callback?code=xyz HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n").unwrap();
        callback.flush().unwrap();

        assert_eq!(waiter.join().unwrap().unwrap(), "/callback?code=xyz");
    }

    #[test]
    fn cancellation_stops_the_listener() {
        let (listener, _) = listener();
        let cancelled = Arc::new(AtomicBool::new(true));
        assert!(wait_for_oauth(listener, cancelled).is_err());
    }
}

#[cfg(test)]
mod backup_tests {
    use super::is_backup_name;

    #[test]
    fn accepts_generated_backup_names() {
        assert!(is_backup_name("wt-1796678123456.json"));
        assert!(is_backup_name("wt-1.json"));
    }

    #[test]
    fn rejects_paths_and_unrelated_files() {
        for name in [
            "",
            "wt-.json",
            "wt-123.txt",
            "backup-123.json",
            "wt-12a3.json",
            "../wt-123.json",
            "wt-123.json.exe",
            "C:\\wt-123.json",
        ] {
            assert!(!is_backup_name(name), "{name:?} should be rejected");
        }
    }
}

#[cfg(test)]
mod import_url_tests {
    use super::download_shared_pgn;

    #[test]
    fn only_https_is_accepted() {
        for url in ["http://example.com/a.pgn", "file:///tmp/a.pgn", "ftp://x/a.pgn"] {
            assert!(download_shared_pgn(url).is_err(), "{url} should be rejected");
        }
    }

    /// Hits the network. Run with `cargo test -p woodpecker -- --ignored`.
    #[test]
    #[ignore = "downloads a file from the internet"]
    fn downloads_a_shared_pgn() {
        let text = download_shared_pgn(
            "https://raw.githubusercontent.com/Mohammed493/woodpecker-trainer/main/docs/fixtures/link-import.pgn",
        )
        .unwrap();
        assert!(text.contains("[Event \"Link import test\"]"));
    }
}

#[cfg(test)]
mod course_sync_tests {
    use super::*;

    const PGN: &str = r#"[Event "?"]
[White "4) Easy Exercises"]
[Black "Exercise 1"]
[SetUp "1"]
[FEN "6k1/5ppp/8/8/8/8/5PPP/4R1K1 w - - 0 1"]
[PlyCount "1"]

{1. Test Player - Other Player, Testville 2024} 1. Re8# {✔ Back rank.} *
"#;

    fn sample(timestamp: u64) -> SyncCourse {
        SyncCourse {
            course: wt_course::parse_course(PGN, "Test Course", "test.pgn").course,
            modified_at: timestamp,
        }
    }

    fn temp_dir() -> PathBuf {
        std::env::temp_dir().join(format!(
            "wt-course-sync-{}-{}",
            std::process::id(),
            now_ms()
        ))
    }

    #[test]
    fn round_trips_a_synced_course_and_preserves_its_timestamp() {
        let dir = temp_dir();
        assert_eq!(import_courses_into(&dir, vec![sample(1_700_000_000_000)]).unwrap(), 1);
        let exported = export_courses_from(&dir).unwrap();
        assert_eq!(exported.len(), 1);
        assert_eq!(exported[0].modified_at, 1_700_000_000_000);
        assert_eq!(exported[0].course.name, "Test Course");

        // Installing the same copy again is a no-op.
        assert_eq!(import_courses_into(&dir, exported).unwrap(), 0);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn newer_wins_and_older_is_ignored() {
        let dir = temp_dir();
        assert_eq!(import_courses_into(&dir, vec![sample(2_000)]).unwrap(), 1);
        let mut newer = sample(3_000);
        newer.course.name = "Test Course".into();
        newer.course.source = "newer.pgn".into();
        assert_eq!(import_courses_into(&dir, vec![newer]).unwrap(), 1);
        let exported = export_courses_from(&dir).unwrap();
        assert_eq!(exported[0].course.source, "newer.pgn");
        assert_eq!(exported[0].modified_at, 3_000);

        let mut older = sample(1_000);
        older.course.source = "older.pgn".into();
        assert_eq!(import_courses_into(&dir, vec![older]).unwrap(), 0);
        assert_eq!(export_courses_from(&dir).unwrap()[0].course.source, "newer.pgn");
        std::fs::remove_dir_all(&dir).ok();
    }
}

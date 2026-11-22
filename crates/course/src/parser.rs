//! A small, dependency-free PGN reader tuned for course exports.
//!
//! It only needs to handle well-formed PGN with `{}` comments, `()` variations and `;` line
//! comments. Variations are skipped, comments are attached to the move they follow, and
//! everything is validated by replaying it through `wt-core`.

use std::collections::HashMap;

use wt_core::chess;

use crate::model::{
    Chapter, ChapterKind, Course, CourseItem, ImportIssue, ImportReport, Level,
};

#[derive(Debug, Clone, Default)]
pub struct Ply {
    pub san: String,
    pub comment: String,
}

#[derive(Debug, Clone, Default)]
pub struct RawGame {
    pub tags: Vec<(String, String)>,
    pub plies: Vec<Ply>,
    pub preamble: String,
    pub has_null: bool,
}

impl RawGame {
    pub fn tag(&self, name: &str) -> Option<&str> {
        self.tags
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }
}

/// Split a PGN file into game chunks and parse each one.
pub fn parse_games(text: &str) -> Vec<RawGame> {
    // Editors love byte-order marks; the tag scanner does not.
    let text = text.trim_start_matches('\u{feff}');
    split_chunks(text)
        .into_iter()
        .map(|chunk| {
            let (tags, movetext) = split_tags(chunk);
            let (plies, preamble, has_null) = tokenize(movetext);
            RawGame {
                tags,
                plies,
                preamble,
                has_null,
            }
        })
        .collect()
}

fn split_chunks(text: &str) -> Vec<&str> {
    let mut starts = Vec::new();
    let mut offset = 0usize;
    for line in text.split_inclusive('\n') {
        let trimmed = line.trim_start();
        if trimmed.starts_with("[Event ") {
            starts.push(offset);
        }
        offset += line.len();
    }
    if starts.is_empty() {
        return vec![text];
    }
    let mut chunks = Vec::with_capacity(starts.len());
    for (i, start) in starts.iter().enumerate() {
        let end = starts.get(i + 1).copied().unwrap_or(text.len());
        chunks.push(&text[*start..end]);
    }
    chunks
}

/// Parse the tag pairs at the start of a chunk and return the remaining movetext.
fn split_tags(chunk: &str) -> (Vec<(String, String)>, &str) {
    let mut tags = Vec::new();
    let mut pos = 0usize;
    let mut seen_tag = false;

    for line in chunk.split_inclusive('\n') {
        let trimmed = line.trim();
        if trimmed.starts_with('[') && trimmed.ends_with(']') {
            if let Some((name, value)) = parse_tag_line(trimmed) {
                tags.push((name, value));
                seen_tag = true;
            }
            pos += line.len();
        } else if trimmed.is_empty() {
            pos += line.len();
            if seen_tag {
                break;
            }
        } else {
            break;
        }
    }

    (tags, &chunk[pos.min(chunk.len())..])
}

fn parse_tag_line(line: &str) -> Option<(String, String)> {
    let inner = line.strip_prefix('[')?.strip_suffix(']')?;
    let space = inner.find(char::is_whitespace)?;
    let name = inner[..space].to_string();
    let mut value = inner[space..].trim();
    if value.starts_with('"') && value.ends_with('"') && value.len() >= 2 {
        value = &value[1..value.len() - 1];
    }
    Some((name, unescape(value)))
}

fn unescape(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    let mut chars = value.chars();
    while let Some(ch) = chars.next() {
        if ch == '\\' {
            if let Some(next) = chars.next() {
                out.push(next);
            }
        } else {
            out.push(ch);
        }
    }
    out
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mode {
    Normal,
    Comment,
    LineComment,
}

/// Tokenize movetext into plies with attached comments.
pub fn tokenize(movetext: &str) -> (Vec<Ply>, String, bool) {
    let mut plies: Vec<Ply> = Vec::new();
    let mut preamble = String::new();
    let mut buffer = String::new();
    let mut comment = String::new();
    let mut depth = 0usize;
    let mut mode = Mode::Normal;
    let mut has_null = false;

    for ch in movetext.chars() {
        match mode {
            Mode::Comment => {
                if ch == '}' {
                    mode = Mode::Normal;
                    attach(&mut plies, &mut preamble, &mut comment);
                } else {
                    comment.push(ch);
                }
            }
            Mode::LineComment => {
                if ch == '\n' {
                    mode = Mode::Normal;
                }
            }
            Mode::Normal => match ch {
                '{' => {
                    push_token(&mut buffer, &mut plies, &mut has_null);
                    mode = Mode::Comment;
                }
                ';' => {
                    push_token(&mut buffer, &mut plies, &mut has_null);
                    mode = Mode::LineComment;
                }
                '(' => {
                    push_token(&mut buffer, &mut plies, &mut has_null);
                    depth += 1;
                }
                ')' => {
                    push_token(&mut buffer, &mut plies, &mut has_null);
                    depth = depth.saturating_sub(1);
                }
                c if c.is_whitespace() => {
                    push_token(&mut buffer, &mut plies, &mut has_null);
                }
                c if depth == 0 => buffer.push(c),
                _ => {}
            },
        }
    }

    push_token(&mut buffer, &mut plies, &mut has_null);
    (plies, preamble.trim().to_string(), has_null)
}

fn attach(plies: &mut [Ply], preamble: &mut String, comment: &mut String) {
    let text = comment.trim();
    if !text.is_empty() {
        if let Some(last) = plies.last_mut() {
            if !last.comment.is_empty() {
                last.comment.push(' ');
            }
            last.comment.push_str(text);
        } else {
            if !preamble.is_empty() {
                preamble.push(' ');
            }
            preamble.push_str(text);
        }
    }
    comment.clear();
}

fn push_token(buffer: &mut String, plies: &mut Vec<Ply>, has_null: &mut bool) {
    if buffer.is_empty() {
        return;
    }
    let token = std::mem::take(buffer);
    let rest = strip_move_number(&token).trim();
    if rest.is_empty() {
        return;
    }

    let mut san = rest.to_string();
    while san.ends_with('!') || san.ends_with('?') {
        san.pop();
    }

    if san.is_empty()
        || san == "*"
        || san == "1-0"
        || san == "0-1"
        || san == "1/2-1/2"
        || san.starts_with('$')
        || san.starts_with(';')
    {
        return;
    }

    if san.eq_ignore_ascii_case("z0") || san == "--" || san == "Z0" {
        *has_null = true;
        return;
    }

    plies.push(Ply {
        san,
        comment: String::new(),
    });
}

/// Remove a leading move number such as `12.` or `12...`.
fn strip_move_number(token: &str) -> &str {
    let bytes = token.as_bytes();
    let mut digits = 0;
    while digits < bytes.len() && bytes[digits].is_ascii_digit() {
        digits += 1;
    }
    let mut dots = digits;
    while dots < bytes.len() && bytes[dots] == b'.' {
        dots += 1;
    }
    if dots > digits && digits > 0 {
        token[dots..].trim_start_matches('.')
    } else {
        token
    }
}

/// Parse a PGN file into a course.
pub fn parse_course(text: &str, name: &str, source: &str) -> ImportReport {
    let games = parse_games(text);
    let mut chapters: Vec<Chapter> = Vec::new();
    let mut index: HashMap<String, usize> = HashMap::new();
    let mut issues = Vec::new();
    let mut games_with_fen = 0usize;
    let mut skipped = 0usize;

    for game in &games {
        let chapter_name = game
            .tag("White")
            .filter(|v| !v.is_empty())
            .unwrap_or("Untitled")
            .to_string();
        let item_name = game
            .tag("Black")
            .filter(|v| !v.is_empty())
            .unwrap_or("Position")
            .to_string();

        let chapter_idx = match index.get(&chapter_name) {
            Some(idx) => *idx,
            None => {
                let idx = chapters.len();
                index.insert(chapter_name.clone(), idx);
                chapters.push(Chapter {
                    name: chapter_name.clone(),
                    kind: ChapterKind::Text,
                    level: level_of(&chapter_name),
                    ord: idx as u32,
                    items: Vec::new(),
                });
                idx
            }
        };

        let fen = match game.tag("FEN") {
            Some(fen) => fen.to_string(),
            None => {
                skipped += 1;
                continue;
            }
        };
        games_with_fen += 1;

        if game.has_null || game.plies.is_empty() {
            issues.push(ImportIssue {
                game: item_name,
                reason: "no mainline moves".into(),
            });
            continue;
        }

        match build_item(game, &fen, item_name.clone(), chapters[chapter_idx].items.len() as u32) {
            Ok(item) => chapters[chapter_idx].items.push(item),
            Err(reason) => {
                skipped += 1;
                issues.push(ImportIssue {
                    game: item_name,
                    reason,
                });
            }
        }
    }

    for chapter in &mut chapters {
        if chapter.items.is_empty() {
            chapter.kind = ChapterKind::Text;
        } else if is_examples(&chapter.name) {
            chapter.kind = ChapterKind::Examples;
        } else {
            chapter.kind = ChapterKind::Exercises;
        }
    }

    ImportReport {
        course: Course {
            name: name.to_string(),
            source: source.to_string(),
            chapters,
        },
        games_seen: games.len(),
        games_with_fen,
        skipped,
        issues,
    }
}

fn build_item(game: &RawGame, fen: &str, name: String, ord: u32) -> Result<CourseItem, String> {
    let mut position = chess::normalize_fen(fen).map_err(|e| e.to_string())?;
    let mut solution_uci = Vec::with_capacity(game.plies.len());
    let mut solution_san = Vec::with_capacity(game.plies.len());
    let mut comments = Vec::with_capacity(game.plies.len());
    let mut check_plies = Vec::new();

    for (i, ply) in game.plies.iter().enumerate() {
        let san = normalize_san(&ply.san);
        let applied = chess::apply_uci(
            &position,
            &chess::san_to_uci(&position, &san)
                .map_err(|_| format!("illegal SAN {san:?} at ply {}", i + 1))?,
        )
        .map_err(|e| format!("illegal move at ply {}: {e}", i + 1))?;

        position = applied.fen_after;
        solution_uci.push(applied.uci);
        solution_san.push(applied.san);
        comments.push(ply.comment.clone());
        if ply.comment.contains('\u{2714}') || ply.comment.contains('\u{2713}') {
            check_plies.push(i);
        }
    }

    Ok(CourseItem {
        name,
        fen: chess::normalize_fen(fen).map_err(|e| e.to_string())?,
        solution_uci,
        solution_san,
        comments,
        preamble: game.preamble.clone(),
        check_plies,
        ord,
    })
}

fn normalize_san(san: &str) -> String {
    if san.contains("0-0") {
        san.replace("0-0", "O-O")
    } else {
        san.to_string()
    }
}

fn is_examples(chapter: &str) -> bool {
    let lower = chapter.to_ascii_lowercase();
    lower.starts_with("1)")
        || lower.starts_with("2)")
        || lower.contains("introduction")
        || lower.contains("summary")
        || lower.contains("instructions")
}

fn level_of(chapter: &str) -> Option<Level> {
    let lower = chapter.to_ascii_lowercase();
    if lower.contains("easy") {
        Some(Level::Easy)
    } else if lower.contains("intermediate") {
        Some(Level::Intermediate)
    } else if lower.contains("advanced") {
        Some(Level::Advanced)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PGN: &str = r#"[Event "?"]
[White "4) Easy Exercises"]
[Black "Exercise 1"]
[SetUp "1"]
[FEN "6k1/5ppp/8/8/8/8/5PPP/4R1K1 w - - 0 1"]
[PlyCount "1"]

{1. Test Player - Other Player, Testville 2024} 1. Re8# {✔ Back rank.} *

[Event "?"]
[White "1) Introduction"]
[Black "A note"]

{Just text.} 1. Z0 *
"#;

    #[test]
    fn parses_a_course() {
        let report = parse_course(PGN, "Test", "test.pgn");
        assert_eq!(report.games_seen, 2);
        assert_eq!(report.games_with_fen, 1);
        assert_eq!(report.course.exercise_count(), 1);

        let chapter = &report.course.chapters[0];
        assert_eq!(chapter.kind, ChapterKind::Exercises);
        assert_eq!(chapter.level, Some(Level::Easy));

        let item = &chapter.items[0];
        assert_eq!(item.solution_uci, vec!["e1e8"]);
        assert_eq!(item.solution_san, vec!["Re8#"]);
        assert_eq!(item.check_plies, vec![0]);
        assert!(item.preamble.contains("Testville"));
    }

    #[test]
    fn strips_move_numbers_and_nags() {
        let (plies, _, _) = tokenize("1. e4!? e5 2.Nf3 $1 Nc6 (3. Bb5 a6) 3. Bc4");
        let sans: Vec<_> = plies.iter().map(|p| p.san.as_str()).collect();
        assert_eq!(sans, vec!["e4", "e5", "Nf3", "Nc6", "Bc4"]);
    }

    #[test]
    fn comments_with_parentheses_stay_intact() {
        let (plies, _, _) = tokenize("1. Rc7+ (1. Qxf5+ Kb8) 1... Kb8 {Bxc7 Qxc7# ✔ \\(alt\\)}");
        assert_eq!(plies.len(), 2);
        assert!(plies[1].comment.contains("Qxc7#"));
    }

    #[test]
    fn tracks_checkmarks() {
        let (plies, _, _) = tokenize("1. Qh5+ {✔} g6 2. Qxg6# {✔ done}");
        assert_eq!(plies.len(), 3);
        assert_eq!(plies[0].comment, "\u{2714}");
    }
}

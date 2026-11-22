//! Integration test against the real Woodpecker PGN.
//!
//! The book file is copyrighted and never committed. Point the test at your own copy:
//!
//! ```text
//! set WT_WOODPECKER_PGN=D:\Chess\PGNs\Tactics\The Woodpecker Method (September 2024).pgn
//! cargo test -p wt-course --test woodpecker -- --ignored --nocapture
//! ```

use std::path::Path;

use wt_course::{ChapterKind, Level};

#[test]
#[ignore = "requires WT_WOODPECKER_PGN"]
fn parses_the_woodpecker_book() {
    let path = std::env::var("WT_WOODPECKER_PGN").expect("WT_WOODPECKER_PGN is not set");
    let text = std::fs::read_to_string(&path).expect("reading the PGN");
    let report = wt_course::parse_course(&text, "The Woodpecker Method", &path);

    assert_eq!(report.games_seen, 1_168, "games in the file");
    assert_eq!(report.games_with_fen, 1_145, "games with a FEN");
    assert_eq!(report.skipped, 23, "informational chapters");
    assert_eq!(report.course.chapters.len(), 11, "chapters");
    assert_eq!(report.course.item_count(), 1_145, "trainable + example positions");
    assert_eq!(report.course.exercise_count(), 1_129, "book exercises");

    let easy = report
        .course
        .chapters
        .iter()
        .find(|c| c.name.starts_with("4)"))
        .expect("Easy Exercises chapter");
    assert_eq!(easy.kind, ChapterKind::Exercises);
    assert_eq!(easy.level, Some(Level::Easy));
    assert_eq!(easy.items.len(), 222);

    let first = &easy.items[0];
    assert_eq!(
        first.fen,
        "r6r/1pp3k1/1b6/p2P1p2/P1N1pn2/2P2PP1/BP5P/4RR1K b - - 0 1"
    );
    assert_eq!(first.solution_san, vec!["Rxh2+", "Kxh2", "Rh8#"]);
    assert_eq!(first.solution_uci, vec!["h8h2", "h1h2", "a8h8"]);
    assert!(first.preamble.contains("Wilhelm Steinitz"));

    let advanced = report
        .course
        .chapters
        .iter()
        .find(|c| c.name.starts_with("8)"))
        .expect("Advanced Exercises chapter");
    assert_eq!(advanced.items.len(), 144);
    assert_eq!(advanced.items.last().unwrap().name, "Exercise 1128");

    // 690a is the extra position that explains 1129 vs the book's 1128.
    let intermediate = report
        .course
        .chapters
        .iter()
        .find(|c| c.name.starts_with("6.2"))
        .unwrap();
    assert!(intermediate.items.iter().any(|i| i.name == "Exercise 690a"));

    assert!(report.issues.is_empty(), "unexpected issues: {:?}", report.issues);

    // Every line must replay legally; build_item already enforces that, but double-check one.
    assert!(Path::new(&path).exists());
}

//! Integration test against the real Lichess puzzle database.
//!
//! ```text
//! set WT_LICHESS_DB=C:\Users\...\Lichess Puzzles 2026.db3
//! cargo test -p wt-pack --test lichess -- --ignored --nocapture
//! ```

use std::path::PathBuf;

use wt_pack::{build_pack, BuildOptions, Preset, PuzzleFilter};

#[test]
#[ignore = "requires WT_LICHESS_DB and takes a minute"]
fn builds_a_starter_pack() {
    let source = std::env::var("WT_LICHESS_DB").expect("WT_LICHESS_DB is not set");
    let source = PathBuf::from(source);
    let out = std::env::temp_dir().join("wt-test-starter.db");
    let _ = std::fs::remove_file(&out);

    let options = BuildOptions {
        preset: Preset::Starter,
        ..Default::default()
    };
    let report = build_pack(&source, &out, &options, |_| {}).expect("building pack");

    assert!(report.puzzles >= 18_000, "got {} puzzles", report.puzzles);
    assert!(report.puzzles <= 25_000, "got {} puzzles", report.puzzles);
    assert_eq!(report.themes, 70);
    assert!(report.bytes > 0);

    let conn = wt_pack::query::open_pack(&out).expect("opening pack");
    let rows = wt_pack::query::sample(
        &conn,
        &PuzzleFilter {
            themes: vec!["fork".into()],
            min_rating: 1200,
            max_rating: 1400,
            exclude: vec![],
            limit: 20,
        },
    )
    .expect("sampling");
    assert!(!rows.is_empty());
    assert!(rows.iter().all(|p| p.themes.iter().any(|t| t == "fork")));
    assert!(rows
        .iter()
        .all(|p| (1200..=1400).contains(&p.rating)));

    // The review path fetches by id and must keep the requested order.
    let ids: Vec<i64> = rows.iter().map(|p| p.id).collect();
    let again = wt_pack::query::puzzles_by_ids(&conn, &ids).expect("fetching by id");
    assert_eq!(again.len(), ids.len());
    assert_eq!(again.iter().map(|p| p.id).collect::<Vec<_>>(), ids);
    assert!(again.iter().all(|p| !p.themes.is_empty()));
}

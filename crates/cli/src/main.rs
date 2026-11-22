use std::path::{Path, PathBuf};
use std::time::Instant;

use anyhow::{bail, Context, Result};
use clap::{Parser, Subcommand};
use rusqlite::Connection;
use wt_course::{parse_course, ChapterKind};
use wt_pack::{build_pack, BuildOptions, Preset};

#[derive(Parser)]
#[command(name = "wt", version, about = "Woodpecker Trainer data tools")]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Build and inspect Lichess puzzle packs
    Pack {
        #[command(subcommand)]
        command: PackCommand,
    },
    /// Import and inspect PGN courses
    Course {
        #[command(subcommand)]
        command: CourseCommand,
    },
}

#[derive(Subcommand)]
enum PackCommand {
    /// Build a pack from a Lichess-style SQLite database
    Build {
        #[arg(long)]
        source: PathBuf,
        #[arg(long)]
        out: PathBuf,
        #[arg(long, default_value = "standard")]
        preset: String,
        #[arg(long)]
        target: Option<usize>,
    },
    /// Show pack metadata
    Info { pack: PathBuf },
}

#[derive(Subcommand)]
enum CourseCommand {
    /// Parse a PGN into a .wcourse SQLite file
    Import {
        pgn: PathBuf,
        #[arg(long)]
        out: PathBuf,
        #[arg(long)]
        name: Option<String>,
    },
    /// Parse a PGN and print a report without writing anything
    Info { pgn: PathBuf },
}

fn main() -> Result<()> {
    let cli = Cli::parse();
    match cli.command {
        Command::Pack { command } => match command {
            PackCommand::Build {
                source,
                out,
                preset,
                target,
            } => pack_build(&source, &out, &preset, target),
            PackCommand::Info { pack } => pack_info(&pack),
        },
        Command::Course { command } => match command {
            CourseCommand::Import { pgn, out, name } => course_import(&pgn, &out, name),
            CourseCommand::Info { pgn } => course_info(&pgn),
        },
    }
}

fn parse_preset(value: &str) -> Result<Preset> {
    match value.to_ascii_lowercase().as_str() {
        "starter" => Ok(Preset::Starter),
        "standard" => Ok(Preset::Standard),
        "full" => Ok(Preset::Full),
        other => bail!("unknown preset '{other}' (starter, standard, full)"),
    }
}

fn pack_build(source: &Path, out: &Path, preset: &str, target: Option<usize>) -> Result<()> {
    let preset = parse_preset(preset)?;
    let options = BuildOptions {
        preset,
        target_rows: target,
        ..Default::default()
    };

    println!("Building {} pack", preset.name());
    println!("  source: {}", source.display());
    println!("  output: {}", out.display());

    let started = Instant::now();
    let mut last = "";
    let report = build_pack(source, out, &options, |progress| {
        if progress.stage != last {
            last = progress.stage;
            match progress.total {
                Some(total) => println!("  {} ({total})", progress.stage),
                None => println!("  {}", progress.stage),
            }
        }
    })
    .context("building pack")?;

    println!(
        "Done in {:.1}s: {} puzzles, {} themes, {} theme links, {}",
        report.elapsed_ms as f64 / 1000.0,
        report.puzzles,
        report.themes,
        report.theme_links,
        human_bytes(report.bytes)
    );
    println!("  wall clock: {:.1}s", started.elapsed().as_secs_f64());
    Ok(())
}

fn pack_info(path: &Path) -> Result<()> {
    let conn = Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    let mut stmt = conn.prepare("SELECT key, value FROM meta ORDER BY key")?;
    let rows = stmt.query_map([], |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)))?;
    println!("Pack: {}", path.display());
    for row in rows {
        let (key, value) = row?;
        println!("  {key:22} {value}");
    }
    let size = std::fs::metadata(path).map(|m| m.len()).unwrap_or(0);
    println!("  {:22} {}", "file_size", human_bytes(size));
    Ok(())
}

fn course_import(pgn: &Path, out: &Path, name: Option<String>) -> Result<()> {
    let report = load_report(pgn, name)?;
    print_report(&report);
    wt_course::write_course(out, &report.course).context("writing course")?;
    println!("Wrote {}", out.display());
    Ok(())
}

fn course_info(pgn: &Path) -> Result<()> {
    let report = load_report(pgn, None)?;
    print_report(&report);
    Ok(())
}

fn load_report(pgn: &Path, name: Option<String>) -> Result<wt_course::ImportReport> {
    let text = std::fs::read_to_string(pgn)
        .or_else(|_| std::fs::read(pgn).map(|b| String::from_utf8_lossy(&b).into_owned()))
        .with_context(|| format!("reading {}", pgn.display()))?;
    let name = name.unwrap_or_else(|| {
        pgn.file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("Imported course")
            .to_string()
    });
    Ok(parse_course(&text, &name, &pgn.to_string_lossy()))
}

fn print_report(report: &wt_course::ImportReport) {
    let course = &report.course;
    println!("Course: {}", course.name);
    println!(
        "  games: {} · with FEN: {} · skipped: {}",
        report.games_seen, report.games_with_fen, report.skipped
    );
    println!("  exercises: {}", course.exercise_count());
    for chapter in &course.chapters {
        let kind = match chapter.kind {
            ChapterKind::Text => "text",
            ChapterKind::Examples => "examples",
            ChapterKind::Exercises => "exercises",
        };
        let level = chapter
            .level
            .map(|l| format!("{l:?}"))
            .unwrap_or_else(|| "-".into());
        println!(
            "  {:>2}. {:<42} {:>4} items  {:<9} {}",
            chapter.ord + 1,
            chapter.name,
            chapter.items.len(),
            kind,
            level
        );
    }
    if !report.issues.is_empty() {
        println!("  issues:");
        for issue in report.issues.iter().take(20) {
            println!("    {}: {}", issue.game, issue.reason);
        }
    }
}

fn human_bytes(bytes: u64) -> String {
    const UNITS: [&str; 4] = ["B", "KB", "MB", "GB"];
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    format!("{value:.1} {}", UNITS[unit])
}

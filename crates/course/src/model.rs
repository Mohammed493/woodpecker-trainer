use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Level {
    Easy,
    Intermediate,
    Advanced,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChapterKind {
    /// No trainable positions (introduction, instructions).
    Text,
    /// Positions shown as examples, excluded from training sets.
    Examples,
    /// Solvable positions.
    Exercises,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CourseItem {
    /// Exercise name from the PGN ("Exercise 12", "Fork", …).
    pub name: String,
    pub fen: String,
    /// Full mainline in UCI (solver moves at even indices).
    pub solution_uci: Vec<String>,
    /// Full mainline in SAN.
    pub solution_san: Vec<String>,
    /// Comment attached after each ply (empty string when none).
    pub comments: Vec<String>,
    /// Comment before the first move (citation, instructions).
    pub preamble: String,
    /// Ply indices whose comment carries the author's checkmark. Display only.
    pub check_plies: Vec<usize>,
    pub ord: u32,
}

impl CourseItem {
    pub fn solver_side(&self) -> Result<wt_core::Side, wt_core::CoreError> {
        wt_core::chess::side_to_move(&self.fen)
    }

    pub fn solution_len(&self) -> usize {
        self.solution_uci.len()
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Chapter {
    pub name: String,
    pub kind: ChapterKind,
    pub level: Option<Level>,
    pub ord: u32,
    pub items: Vec<CourseItem>,
}

impl Chapter {
    pub fn exercise_count(&self) -> usize {
        if self.kind == ChapterKind::Exercises {
            self.items.len()
        } else {
            0
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Course {
    pub name: String,
    pub source: String,
    pub chapters: Vec<Chapter>,
}

impl Course {
    pub fn exercise_count(&self) -> usize {
        self.chapters.iter().map(Chapter::exercise_count).sum()
    }

    pub fn item_count(&self) -> usize {
        self.chapters.iter().map(|c| c.items.len()).sum()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImportIssue {
    pub game: String,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImportReport {
    pub course: Course,
    pub games_seen: usize,
    pub games_with_fen: usize,
    pub skipped: usize,
    pub issues: Vec<ImportIssue>,
}

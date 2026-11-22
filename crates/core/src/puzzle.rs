//! A puzzle is a start position, an optional automatically played setup move, and a solution line.
//!
//! Two dialects share this representation:
//!
//! * **Lichess** – `fen` is the position *before* the opponent's move; `setup` is that move and
//!   `solution` starts with the solver's reply.
//! * **Book / PGN course** – `fen` is the puzzle position, `setup` is `None`, and `solution` is the
//!   mainline starting with the solver's move.

use serde::{Deserialize, Serialize};

use crate::{chess, CoreError, Side};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Puzzle {
    /// Position at the start of the puzzle (before `setup`, when present).
    pub fen: String,
    /// Move played automatically by the opponent before the solver moves.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub setup: Option<String>,
    /// UCI moves, starting with the solver's first move.
    pub solution: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Verdict {
    Correct,
    Wrong,
    /// The index is past the end of the solution.
    OutOfRange,
}

impl Puzzle {
    pub fn new(fen: impl Into<String>, setup: Option<String>, solution: Vec<String>) -> Result<Self, CoreError> {
        let puzzle = Puzzle {
            fen: fen.into(),
            setup,
            solution,
        };
        puzzle.validate()?;
        Ok(puzzle)
    }

    /// Build a puzzle from a Lichess row (`fen`, space separated UCI including the setup move).
    pub fn lichess(fen: &str, moves: &str) -> Result<Self, CoreError> {
        let mut iter = moves.split_whitespace();
        let setup = iter
            .next()
            .ok_or(CoreError::EmptySolution)?
            .to_string();
        let solution: Vec<String> = iter.map(|m| m.to_ascii_lowercase()).collect();
        if solution.is_empty() {
            return Err(CoreError::EmptySolution);
        }
        Self::new(fen, Some(setup), solution)
    }

    /// Build a puzzle from a book position and a SAN mainline.
    pub fn book(fen: &str, san_line: &[String]) -> Result<Self, CoreError> {
        if san_line.is_empty() {
            return Err(CoreError::EmptySolution);
        }
        let mut pos_fen = chess::normalize_fen(fen)?;
        let mut solution = Vec::with_capacity(san_line.len());
        for san in san_line {
            let uci = chess::san_to_uci(&pos_fen, san)?;
            pos_fen = chess::apply_uci(&pos_fen, &uci)?.fen_after;
            solution.push(uci);
        }
        Self::new(fen, None, solution)
    }

    fn validate(&self) -> Result<(), CoreError> {
        if self.solution.is_empty() {
            return Err(CoreError::EmptySolution);
        }
        let mut fen = chess::normalize_fen(&self.fen)?;
        if let Some(setup) = &self.setup {
            fen = chess::apply_uci(&fen, setup)?.fen_after;
        }
        for uci in &self.solution {
            fen = chess::apply_uci(&fen, uci)?.fen_after;
        }
        Ok(())
    }

    /// Side the user plays.
    pub fn solver_side(&self) -> Result<Side, CoreError> {
        let side = chess::side_to_move(&self.fen)?;
        Ok(if self.setup.is_some() { side.opposite() } else { side })
    }

    /// Position the board shows once the setup move (if any) has been played.
    pub fn start_fen(&self) -> Result<String, CoreError> {
        match &self.setup {
            Some(setup) => Ok(chess::apply_uci(&self.fen, setup)?.fen_after),
            None => chess::normalize_fen(&self.fen),
        }
    }

    pub fn expected(&self, index: usize) -> Option<&str> {
        self.solution.get(index).map(String::as_str)
    }

    pub fn check(&self, index: usize, uci: &str) -> Verdict {
        match self.solution.get(index) {
            Some(expected) if expected.eq_ignore_ascii_case(uci.trim()) => Verdict::Correct,
            Some(_) => Verdict::Wrong,
            None => Verdict::OutOfRange,
        }
    }

    /// Number of moves the user has to play (every other ply).
    pub fn solver_move_count(&self) -> usize {
        self.solution.len().div_ceil(2)
    }

    /// Mainline in SAN, starting after the setup move.
    pub fn mainline_san(&self) -> Result<Vec<String>, CoreError> {
        chess::uci_line_to_san(&self.start_fen()?, &self.solution)
    }

    /// Position after a given number of solution plies (setup already applied).
    pub fn fen_after_plies(&self, plies: usize) -> Result<String, CoreError> {
        let mut fen = self.start_fen()?;
        for uci in self.solution.iter().take(plies) {
            fen = chess::apply_uci(&fen, uci)?.fen_after;
        }
        Ok(fen)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LICHESS_FEN: &str = "r4k1r/6pp/2p2n2/ppQ2R2/3Pq3/2P5/P5PP/5RK1 b - - 1 26";
    const LICHESS_MOVES: &str = "e4e7 f5f6 g7f6 f1f6 f8e8 c5c6";

    #[test]
    fn lichess_semantics() {
        let p = Puzzle::lichess(LICHESS_FEN, LICHESS_MOVES).unwrap();
        assert_eq!(p.setup.as_deref(), Some("e4e7"));
        assert_eq!(p.solution.len(), 5);
        assert_eq!(p.solver_side().unwrap(), Side::White);
        assert_eq!(p.solver_move_count(), 3);
        assert_eq!(p.expected(0), Some("f5f6"));
        assert_eq!(p.check(0, "f5f6"), Verdict::Correct);
        assert_eq!(p.check(0, "f1f6"), Verdict::Wrong);
    }

    #[test]
    fn book_semantics() {
        let fen = "r6r/1pp3k1/1b6/p2P1p2/P1N1pn2/2P2PP1/BP5P/4RR1K b - - 0 1";
        let p = Puzzle::book(fen, &["Rxh2+".into(), "Kxh2".into(), "Rh8#".into()]).unwrap();
        assert!(p.setup.is_none());
        assert_eq!(p.solver_side().unwrap(), Side::Black);
        assert_eq!(p.solution, vec!["h8h2", "h1h2", "a8h8"]);
        assert_eq!(p.mainline_san().unwrap(), vec!["Rxh2+", "Kxh2", "Rh8#"]);
    }

    #[test]
    fn book_rejects_bad_line() {
        let fen = "r6r/1pp3k1/1b6/p2P1p2/P1N1pn2/2P2PP1/BP5P/4RR1K b - - 0 1";
        assert!(Puzzle::book(fen, &["Nf6".into()]).is_err());
    }
}

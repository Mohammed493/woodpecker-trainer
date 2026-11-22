//! Thin, serializable wrappers around `shakmaty`.
//!
//! The UI never needs to know about shakmaty types: it asks for a FEN, receives legal moves,
//! and sends back UCI strings.

use serde::Serialize;
use shakmaty::{
    fen::Fen, san::SanPlus, uci::UciMove, CastlingMode, Chess, EnPassantMode, Move, Position, Role,
};

use crate::{CoreError, Side};

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct MoveInfo {
    pub uci: String,
    pub san: String,
    pub from: String,
    pub to: String,
    pub promotion: Option<char>,
}

#[derive(Debug, Clone, Serialize)]
pub struct AppliedMove {
    pub uci: String,
    pub san: String,
    pub fen_after: String,
    pub check: bool,
    pub checkmate: bool,
    pub stalemate: bool,
}

/// Parse a FEN into a standard-chess position.
pub fn position(fen: &str) -> Result<Chess, CoreError> {
    let fen = Fen::from_ascii(fen.trim().as_bytes())?;
    Ok(fen.into_position(CastlingMode::Standard)?)
}

/// Canonical FEN for a position (legal en-passant mode).
pub fn normalize_fen(fen: &str) -> Result<String, CoreError> {
    let pos = position(fen)?;
    Ok(Fen::from_position(&pos, EnPassantMode::Legal).to_string())
}

pub fn side_to_move(fen: &str) -> Result<Side, CoreError> {
    Ok(position(fen)?.turn().into())
}

pub fn legal_moves(fen: &str) -> Result<Vec<MoveInfo>, CoreError> {
    let pos = position(fen)?;
    let mut out = Vec::new();
    for mv in pos.legal_moves() {
        out.push(MoveInfo {
            uci: mv.to_uci(CastlingMode::Standard).to_string(),
            san: SanPlus::from_move(pos.clone(), mv).to_string(),
            from: mv.from().map(|sq| sq.to_string()).unwrap_or_default(),
            to: mv.to().to_string(),
            promotion: mv.promotion().map(promotion_char),
        });
    }
    Ok(out)
}

/// Apply a UCI move to a FEN and describe the resulting position.
pub fn apply_uci(fen: &str, uci: &str) -> Result<AppliedMove, CoreError> {
    let pos = position(fen)?;
    let parsed: UciMove = uci
        .trim()
        .to_ascii_lowercase()
        .parse()
        .map_err(|_| CoreError::Uci(uci.to_string()))?;
    let mv: Move = parsed
        .to_move(&pos)
        .map_err(|_| CoreError::IllegalMove(uci.to_string()))?;

    let san = SanPlus::from_move(pos.clone(), mv).to_string();
    let mut next = pos.clone();
    next.play_unchecked(mv);

    Ok(AppliedMove {
        uci: mv.to_uci(CastlingMode::Standard).to_string(),
        san,
        fen_after: Fen::from_position(&next, EnPassantMode::Legal).to_string(),
        check: next.is_check(),
        checkmate: next.is_checkmate(),
        stalemate: next.is_stalemate(),
    })
}

/// Convert a SAN move (with or without check/mate suffix) into UCI for a position.
pub fn san_to_uci(fen: &str, san: &str) -> Result<String, CoreError> {
    let pos = position(fen)?;
    let parsed = SanPlus::from_ascii(san.trim().as_bytes())
        .map_err(|_| CoreError::San(san.to_string()))?;
    let mv = parsed
        .san
        .to_move(&pos)
        .map_err(|_| CoreError::San(san.to_string()))?;
    Ok(mv.to_uci(CastlingMode::Standard).to_string())
}

/// Replay a UCI line starting from `fen` and return SAN for every move.
pub fn uci_line_to_san(fen: &str, moves: &[String]) -> Result<Vec<String>, CoreError> {
    let mut pos = position(fen)?;
    let mut out = Vec::with_capacity(moves.len());
    for uci in moves {
        let parsed: UciMove = uci
            .parse()
            .map_err(|_| CoreError::Uci(uci.clone()))?;
        let mv = parsed
            .to_move(&pos)
            .map_err(|_| CoreError::IllegalMove(uci.clone()))?;
        out.push(SanPlus::from_move(pos.clone(), mv).to_string());
        pos.play_unchecked(mv);
    }
    Ok(out)
}

fn promotion_char(role: Role) -> char {
    match role {
        Role::Queen => 'q',
        Role::Rook => 'r',
        Role::Bishop => 'b',
        Role::Knight => 'n',
        _ => 'q',
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const START: &str = "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1";

    #[test]
    fn start_position_has_twenty_moves() {
        assert_eq!(legal_moves(START).unwrap().len(), 20);
    }

    #[test]
    fn applies_e4_and_reports_fen() {
        let applied = apply_uci(START, "e2e4").unwrap();
        assert_eq!(applied.san, "e4");
        assert_eq!(
            applied.fen_after,
            "rnbqkbnr/pppppppp/8/8/4P3/8/PPPP1PPP/RNBQKBNR b KQkq - 0 1"
        );
    }

    #[test]
    fn rejects_illegal_move() {
        assert!(apply_uci(START, "e2e5").is_err());
    }

    #[test]
    fn converts_san_to_uci() {
        assert_eq!(san_to_uci(START, "Nf3").unwrap(), "g1f3");
        assert_eq!(san_to_uci(START, "O-O").is_err(), true); // no castling yet
    }

    #[test]
    fn detects_checkmate() {
        let fen = "6k1/5ppp/8/8/8/8/5PPP/4R1K1 w - - 0 1";
        let applied = apply_uci(fen, "e1e8").unwrap();
        assert!(applied.checkmate);
        assert_eq!(applied.san, "Re8#");
    }
}

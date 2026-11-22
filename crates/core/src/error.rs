use thiserror::Error;

/// Everything that can go wrong while interpreting a puzzle.
#[derive(Debug, Error)]
pub enum CoreError {
    #[error("invalid FEN: {0}")]
    Fen(#[from] shakmaty::fen::ParseFenError),

    #[error("illegal position: {0}")]
    Position(#[from] shakmaty::PositionError<shakmaty::Chess>),

    #[error("illegal move: {0}")]
    IllegalMove(String),

    #[error("invalid UCI move: {0}")]
    Uci(String),

    #[error("invalid SAN move: {0}")]
    San(String),

    #[error("puzzle has no solution moves")]
    EmptySolution,
}

//! Pure domain logic for Woodpecker Trainer.
//!
//! This crate intentionally has no I/O, no database and no UI dependencies so it can be
//! compiled for native targets and for WebAssembly.

pub mod chess;
pub mod cycle;
pub mod error;
pub mod motif;
pub mod puzzle;
pub mod srs;

pub use error::CoreError;

use serde::{Deserialize, Serialize};

/// The side a player is on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Side {
    White,
    Black,
}

impl Side {
    pub fn opposite(self) -> Self {
        match self {
            Side::White => Side::Black,
            Side::Black => Side::White,
        }
    }
}

impl From<shakmaty::Color> for Side {
    fn from(color: shakmaty::Color) -> Self {
        match color {
            shakmaty::Color::White => Side::White,
            shakmaty::Color::Black => Side::Black,
        }
    }
}

impl From<Side> for shakmaty::Color {
    fn from(side: Side) -> Self {
        match side {
            Side::White => shakmaty::Color::White,
            Side::Black => shakmaty::Color::Black,
        }
    }
}

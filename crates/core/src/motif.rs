//! Grouping of the 70 Lichess theme tags into human-sized motif families.
//!
//! The exact tag set is: fork, pin, skewer, discoveredAttack, discoveredCheck, doubleCheck,
//! xRayAttack, sacrifice, deflection, attraction, clearance, interference, hangingPiece,
//! trappedPiece, capturingDefender, quietMove, intermezzo, zugzwang, promotion, underPromotion,
//! enPassant, advancedPawn, castling, kingsideAttack, queensideAttack, exposedKing, attackingF2F7,
//! mate, mateIn1..mateIn5, the named mates, the endgame tags, opening, middlegame and the meta tags.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MotifGroup {
    Fork,
    LineTactics,
    Deflection,
    LoosePieces,
    QuietMove,
    Pawns,
    KingAttack,
    Mate,
    Endgame,
    Phase,
    Meta,
}

impl MotifGroup {
    pub const ALL: [MotifGroup; 11] = [
        MotifGroup::Fork,
        MotifGroup::LineTactics,
        MotifGroup::Deflection,
        MotifGroup::LoosePieces,
        MotifGroup::QuietMove,
        MotifGroup::Pawns,
        MotifGroup::KingAttack,
        MotifGroup::Mate,
        MotifGroup::Endgame,
        MotifGroup::Phase,
        MotifGroup::Meta,
    ];

    pub fn label(self) -> &'static str {
        match self {
            MotifGroup::Fork => "Fork & double attack",
            MotifGroup::LineTactics => "Pins, skewers & discoveries",
            MotifGroup::Deflection => "Deflection & decoys",
            MotifGroup::LoosePieces => "Loose pieces",
            MotifGroup::QuietMove => "Quiet moves",
            MotifGroup::Pawns => "Pawns & promotion",
            MotifGroup::KingAttack => "King attack",
            MotifGroup::Mate => "Mating patterns",
            MotifGroup::Endgame => "Endgames",
            MotifGroup::Phase => "Game phase",
            MotifGroup::Meta => "Length & quality",
        }
    }
}

/// Map one Lichess tag to a family.
pub fn group_of(tag: &str) -> Option<MotifGroup> {
    Some(match tag {
        "fork" => MotifGroup::Fork,

        "pin" | "skewer" | "discoveredAttack" | "discoveredCheck" | "doubleCheck" | "xRayAttack" => {
            MotifGroup::LineTactics
        }

        "deflection" | "attraction" | "clearance" | "interference" | "sacrifice" => {
            MotifGroup::Deflection
        }

        "hangingPiece" | "trappedPiece" | "capturingDefender" => MotifGroup::LoosePieces,

        "quietMove" | "intermezzo" | "zugzwang" => MotifGroup::QuietMove,

        "promotion" | "underPromotion" | "enPassant" | "advancedPawn" | "castling" => {
            MotifGroup::Pawns
        }

        "kingsideAttack" | "queensideAttack" | "exposedKing" | "attackingF2F7" => {
            MotifGroup::KingAttack
        }

        "mate" | "mateIn1" | "mateIn2" | "mateIn3" | "mateIn4" | "mateIn5" | "anastasiaMate"
        | "arabianMate" | "backRankMate" | "balestraMate" | "blindSwineMate" | "bodenMate"
        | "cornerMate" | "dovetailMate" | "doubleBishopMate" | "hookMate" | "killBoxMate"
        | "morphysMate" | "operaMate" | "pillsburysMate" | "smotheredMate" | "triangleMate"
        | "vukovicMate" => MotifGroup::Mate,

        "endgame" | "pawnEndgame" | "bishopEndgame" | "knightEndgame" | "rookEndgame"
        | "queenEndgame" | "queenRookEndgame" => MotifGroup::Endgame,

        "opening" | "middlegame" => MotifGroup::Phase,

        "oneMove" | "short" | "long" | "veryLong" | "crushing" | "advantage" | "equality"
        | "defensiveMove" | "master" | "masterVsMaster" | "superGM" => MotifGroup::Meta,

        _ => return None,
    })
}

/// Most specific family for a set of tags, used for balanced pack sampling.
pub fn primary_group<'a>(tags: impl IntoIterator<Item = &'a str>) -> MotifGroup {
    let tags: Vec<&str> = tags.into_iter().collect();
    for group in MotifGroup::ALL {
        if tags.iter().any(|t| group_of(t) == Some(group)) {
            return group;
        }
    }
    MotifGroup::Meta
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_known_tags() {
        assert_eq!(group_of("fork"), Some(MotifGroup::Fork));
        assert_eq!(group_of("smotheredMate"), Some(MotifGroup::Mate));
        assert_eq!(group_of("rookEndgame"), Some(MotifGroup::Endgame));
        assert_eq!(group_of("nonsense"), None);
    }

    #[test]
    fn primary_prefers_specific_motif_over_meta() {
        let tags = ["short", "mate", "fork", "middlegame"];
        assert_eq!(primary_group(tags), MotifGroup::Fork);
    }

    #[test]
    fn primary_falls_back_to_meta() {
        assert_eq!(primary_group(["short", "crushing"]), MotifGroup::Meta);
    }
}

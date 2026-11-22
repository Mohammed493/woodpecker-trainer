import type { Puzzle } from './types';

/**
 * A tiny CC0 sample of Lichess puzzles, so the trainer is usable before any pack is
 * imported. The setup move (first move of the Lichess line) is played automatically.
 */
const rows: [number, string, string, number, string][] = [
  [2, '5rk1/1p3ppp/pq3b2/8/8/1P1Q1N2/P4PPP/3R2K1 w - - 2 27', 'd3d6 f8d8 d6d8 f6d8', 1455, 'advantage,endgame,short'],
  [6, '2Q2bk1/5p1p/p5p1/2p3P1/2r1B3/7P/qPQ2P2/2K4R b - - 0 32', 'c4c2 e4c2 a2a1 c2b1', 1481, 'advantage,endgame,short'],
  [24, '2R2r1k/pQ4pp/5rp1/3B4/q2n4/7P/P4PP1/5RK1 w - - 3 30', 'c8c7 d4e2 g1h2 a4f4 h2h1 e2g3 f2g3 f4f1', 1474, 'middlegame,advantage,veryLong'],
  [80, 'r4k1r/pNqnppb1/6pn/2p3Np/7P/2P2Q2/PP3PP1/R1B1K2R b KQ - 2 15', 'a8b8 g5e6 f8g8 e6c7', 1348, 'middlegame,advantage,short,pin'],
  [97, 'r7/p2k1pp1/p1p1pn2/3p4/3P4/P3PQp1/1PP2P1q/2K4R w - - 0 20', 'h1h2 g3h2 f3h3 f6g4', 1333, 'advantage,endgame,short,advancedPawn'],
  [101, '4r3/p5k1/2p2R1p/2Pp4/1P1pr1P1/P6P/8/3R3K w - - 1 35', 'f6c6 e4e1 d1e1 e8e1 h1g2 d4d3', 1156, 'crushing,long,endgame,rookEndgame,exposedKing'],
  [107, '8/p1p4p/4Pk2/2PP1p1P/1r3r2/5B2/P3RK2/8 b - - 3 38', 'f6e7 d5d6 c7d6 c5d6 e7d6 e6e7', 1324, 'long,advantage,endgame,master,exposedKing,advancedPawn'],
  [119, '5Q2/8/1b1kp1p1/5p2/3p4/5qPK/7P/8 b - - 1 51', 'd6c6 f8a8 c6d6 a8f3', 1295, 'advantage,endgame,short,skewer'],
  [129, '4rk2/p1q5/1p3Q1b/8/1p5N/2P1p3/P3P3/2K5 b - - 0 43', 'c7f7 h4g6 f8g8 f6h8', 1287, 'endgame,short,mate,mateIn2,pin'],
  [180, '6k1/p4p2/1p5p/4r3/P3B3/1P3P2/2PK2PP/8 w - - 0 29', 'd2e3 f7f5 g2g4 f5e4', 1242, 'advantage,endgame,short'],
];

export const SAMPLE_PUZZLES: Puzzle[] = rows.map(([id, fen, moves, rating, themes]) => {
  const [setup, ...solution] = moves.split(' ');
  return {
    id: `lichess:${id}`,
    fen,
    setup,
    solution,
    rating,
    themes: themes.split(','),
    source: 'lichess',
  };
});

const THEME_LABELS: Record<string, string> = {
  fork: 'Fork',
  pin: 'Pin',
  skewer: 'Skewer',
  sacrifice: 'Sacrifice',
  discoveredAttack: 'Discovered attack',
  discoveredCheck: 'Discovered check',
  doubleCheck: 'Double check',
  deflection: 'Deflection',
  attraction: 'Attraction',
  clearance: 'Clearance',
  interference: 'Interference',
  hangingPiece: 'Hanging piece',
  trappedPiece: 'Trapped piece',
  capturingDefender: 'Remove the defender',
  quietMove: 'Quiet move',
  intermezzo: 'In-between move',
  zugzwang: 'Zugzwang',
  promotion: 'Promotion',
  underPromotion: 'Under-promotion',
  enPassant: 'En passant',
  advancedPawn: 'Advanced pawn',
  exposedKing: 'Exposed king',
  kingsideAttack: 'Kingside attack',
  queensideAttack: 'Queenside attack',
  attackingF2F7: 'Attack on f2/f7',
  mate: 'Mate',
  mateIn1: 'Mate in 1',
  mateIn2: 'Mate in 2',
  mateIn3: 'Mate in 3',
  mateIn4: 'Mate in 4',
  backRankMate: 'Back-rank mate',
  smotheredMate: 'Smothered mate',
  endgame: 'Endgame',
  rookEndgame: 'Rook endgame',
  pawnEndgame: 'Pawn endgame',
  middlegame: 'Middlegame',
  opening: 'Opening',
  advantage: 'Advantage',
  crushing: 'Crushing',
  equality: 'Equality',
  defensiveMove: 'Defensive move',
  short: 'Short',
  long: 'Long',
  veryLong: 'Very long',
  oneMove: 'One move',
  master: 'Master game',
  masterVsMaster: 'Master vs master',
  superGM: 'Super-GM game',
};

export function themeLabel(theme: string): string {
  return THEME_LABELS[theme] ?? theme;
}

/** Only the motifs worth showing as chips. */
export function motifChips(themes: string[]): string[] {
  const noisy = new Set(['short', 'long', 'veryLong', 'oneMove', 'advantage', 'crushing', 'equality', 'master', 'masterVsMaster', 'superGM', 'opening', 'middlegame', 'endgame', 'mate']);
  return themes.filter((t) => !noisy.has(t)).slice(0, 4).map(themeLabel);
}

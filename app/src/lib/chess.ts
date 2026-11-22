import { Chess, type Move, type Square } from 'chess.js';

export type Key = string;

export interface AppliedMove {
  fen: string;
  san: string;
  check: boolean;
  checkmate: boolean;
  uci: string;
}

export function sideToMove(fen: string): 'white' | 'black' {
  const parts = fen.split(' ');
  return parts[1] === 'b' ? 'black' : 'white';
}

export function other(side: 'white' | 'black'): 'white' | 'black' {
  return side === 'white' ? 'black' : 'white';
}

function game(fen: string): Chess {
  return new Chess(fen);
}

/** Legal destination squares keyed by origin square, for chessground. */
export function legalDests(fen: string, color: 'white' | 'black'): Map<Key, Key[]> {
  const dests = new Map<Key, Key[]>();
  let moves: Move[];
  try {
    moves = game(fen).moves({ verbose: true });
  } catch {
    return dests;
  }
  if (sideToMove(fen) !== color) return dests;
  for (const move of moves) {
    const list = dests.get(move.from) ?? [];
    if (!list.includes(move.to)) list.push(move.to);
    dests.set(move.from, list);
  }
  return dests;
}

export function isPromotion(fen: string, from: string, to: string): boolean {  try {
    return game(fen)
      .moves({ verbose: true })
      .some((m) => m.from === from && m.to === to && m.promotion !== undefined);
  } catch {
    return false;
  }
}

export function applyUci(fen: string, uci: string): AppliedMove {  const chess = game(fen);
  const move = chess.move({
    from: uci.slice(0, 2) as Square,
    to: uci.slice(2, 4) as Square,
    promotion: uci.length > 4 ? uci[4] : undefined,
  });
  return {
    fen: chess.fen(),
    san: move.san,
    check: chess.isCheck(),
    checkmate: chess.isCheckmate(),
    uci,
  };
}

export function sanOf(fen: string, uci: string): string {
  try {
    return applyUci(fen, uci).san;
  } catch {
    return uci;
  }
}

/** Replay a UCI line and return SAN moves with move numbers for display. */
export function lineToSan(fen: string, line: string[]): { san: string; ply: number; solver: boolean }[] {
  const out: { san: string; ply: number; solver: boolean }[] = [];
  let current = fen;
  for (let i = 0; i < line.length; i++) {
    try {
      const applied = applyUci(current, line[i]);
      current = applied.fen;
      out.push({ san: applied.san, ply: i, solver: i % 2 === 0 });
    } catch {
      break;
    }
  }
  return out;
}

export function moveList(fen: string, line: string[]): string[] {
  const startTurn = sideToMove(fen);
  const sans = lineToSan(fen, line);
  const rows: string[] = [];
  let number = 1;
  let whiteFirst = startTurn === 'white';
  for (let i = 0; i < sans.length; i += 1) {
    const isWhite = whiteFirst ? i % 2 === 0 : i % 2 === 1;
    if (isWhite) rows.push(`${number}. ${sans[i].san}`);
    else if (i === 0) rows.push(`${number}… ${sans[i].san}`);
    else rows[rows.length - 1] += ` ${sans[i].san}`;
    if (!isWhite) number += 1;
  }
  return rows;
}

export function otherSide(side: 'white' | 'black'): 'white' | 'black' {
  return other(side);
}

/** Which side's king is in check, if any. */
export function inCheck(fen: string): 'white' | 'black' | null {
  try {
    const chess = new Chess(fen);
    if (!chess.isCheck()) return null;
    return chess.turn() === 'w' ? 'white' : 'black';
  } catch {
    return null;
  }
}

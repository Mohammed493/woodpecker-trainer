/**
 * Rebuild a course as PGN so it can be shared. The importer keys chapters on
 * the `White` tag and exercise names on `Black`, so those two carry the course
 * structure; every game keeps its starting FEN and its mainline.
 */
import { applyUci, sideToMove } from './chess';
import type { Course, Puzzle } from './types';

function tag(value: string): string {
  return value.replace(/\\/g, '\\\\').replace(/"/g, '\\"').replace(/\r?\n/g, ' ').trim();
}

function comment(value: string): string {
  return value.replace(/\}/g, ')').replace(/\r?\n/g, ' ').replace(/\s+/g, ' ').trim();
}

/** The position the mainline starts from: after the automatic setup move, if any. */
function startFenOf(item: Puzzle): string {
  if (!item.setup) return item.fen;
  try {
    return applyUci(item.fen, item.setup).fen;
  } catch {
    return item.fen;
  }
}

function sansFor(item: Puzzle, startFen: string): string[] {
  if (item.solutionSan && item.solutionSan.length === item.solution.length) {
    return item.solutionSan;
  }
  const out: string[] = [];
  let fen = startFen;
  for (const uci of item.solution) {
    try {
      const applied = applyUci(fen, uci);
      out.push(applied.san);
      fen = applied.fen;
    } catch {
      break;
    }
  }
  return out;
}

/** Number the mainline, attaching any per-ply comments after their moves. */
function moveText(fen: string, sans: string[], comments: string[]): string {
  const parts: string[] = [];
  let white = sideToMove(fen) === 'white';
  let number = Number(fen.split(' ')[5] ?? 1) || 1;
  let openWhite = false;

  sans.forEach((san, i) => {
    const raw = comments[i] ?? '';
    const annotation = raw.trim() ? ` {${comment(raw)}}` : '';
    if (white) {
      parts.push(`${number}. ${san}${annotation}`);
      openWhite = true;
    } else {
      if (openWhite) {
        parts[parts.length - 1] += ` ${san}${annotation}`;
        openWhite = false;
      } else {
        parts.push(`${number}... ${san}${annotation}`);
      }
      number += 1;
    }
    white = !white;
  });

  return parts.join(' ');
}

function itemToPgn(course: Course, chapter: string, item: Puzzle): string {
  const now = new Date();
  const date = `${now.getFullYear()}.${String(now.getMonth() + 1).padStart(2, '0')}.${String(now.getDate()).padStart(2, '0')}`;
  const startFen = startFenOf(item);
  const headers = [
    ['Event', course.name],
    ['Site', 'Woodpecker Trainer'],
    ['Date', date],
    ['Round', '-'],
    ['White', chapter],
    ['Black', item.name || 'Position'],
    ['Result', '*'],
    ['SetUp', '1'],
    ['FEN', startFen],
    ['Annotator', 'Woodpecker Trainer'],
  ];
  const tags = headers.map(([name, value]) => `[${name} "${tag(value)}"]`).join('\n');
  const sans = sansFor(item, startFen);
  const moves = moveText(startFen, sans, item.comments ?? []);
  const preamble = item.preamble?.trim() ? `{${comment(item.preamble)}} ` : '';
  return `${tags}\n\n${preamble}${moves} *`;
}

export function courseToPgn(course: Course): string {
  const games: string[] = [];
  for (const chapter of course.chapters) {
    for (const item of chapter.items) {
      if (item.solution.length === 0) continue;
      games.push(itemToPgn(course, chapter.name, item));
    }
  }
  return `${games.join('\n\n')}\n`;
}

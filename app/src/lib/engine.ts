/**
 * Stockfish in a Web Worker, used to explain a wrong move.
 *
 * The engine is the "lite single-threaded" WASM build (Stockfish 19, ~1.8 MB),
 * shipped in `public/engine/` so it works offline on desktop, Android and the
 * PWA. Single-threaded means no SharedArrayBuffer, so no COOP/COEP headers.
 *
 * Analysis is serialised: the worker runs one search at a time and every call
 * queues behind the previous one. Results are cached per position and budget,
 * because the same position is asked about more than once (book move vs played
 * move, retries, and the explanation itself).
 */
import { applyUci, sanOf, sideToMove } from './chess';

export type Side = 'white' | 'black';

export interface EngineScore {
  /** Centipawns, from the side to move in the analysed position. */
  cp: number | null;
  /** Mate distance, from the side to move: positive mates, negative is mated. */
  mate: number | null;
}

export interface EngineLine extends EngineScore {
  depth: number;
  multipv: number;
  pv: string[];
}

export interface EngineResult {
  best: string | null;
  lines: EngineLine[];
}

export interface AnalyseOptions {
  depth?: number;
  /** Wall-clock budget; the search stops at whichever of depth/movetime comes first. */
  movetime?: number;
  multiPv?: number;
}

export interface WrongReport {
  tone: 'bad' | 'warn' | 'ok';
  headline: string;
  detail: string;
}

const SCRIPT = 'engine/stockfish-19-lite-single.js';
const BOOT_TIMEOUT = 20_000;
/** Give the search this much slack over its budget before calling it stuck. */
const SLACK = 12_000;
const MAX_CACHE = 80;

class Stockfish {
  /** True once the worker could not start; the UI then hides engine features. */
  failed = false;

  private worker: Worker | null = null;
  private booting: Promise<Worker> | null = null;
  /** Serialises analyses so two positions never share the engine at once. */
  private chain: Promise<unknown> = Promise.resolve();
  private listeners = new Set<(line: string) => void>();
  private cache = new Map<string, EngineResult>();

  analyse(fen: string, options: AnalyseOptions = {}): Promise<EngineResult> {
    if (this.failed) return Promise.reject(new Error('Stockfish is unavailable'));
    const depth = options.depth ?? 16;
    const movetime = options.movetime ?? 1200;
    const multiPv = options.multiPv ?? 1;
    const key = `${fen}|${depth}|${movetime}|${multiPv}`;
    const cached = this.cache.get(key);
    if (cached) return Promise.resolve(cached);

    const run = this.chain.then(async () => {
      const worker = await this.boot();
      return new Promise<EngineResult>((resolve, reject) => {
        const lines = new Map<number, EngineLine>();
        let settled = false;
        const finish = (error: Error | null, result?: EngineResult): void => {
          if (settled) return;
          settled = true;
          clearTimeout(timer);
          this.listeners.delete(listener);
          if (error) reject(error);
          else resolve(result!);
        };
        const timer = setTimeout(() => {
          worker.postMessage('stop');
          finish(new Error('Stockfish took too long'));
        }, movetime + SLACK);
        const listener = (line: string): void => {
          if (line.startsWith('info ')) {
            const parsed = parseInfo(line);
            if (parsed) lines.set(parsed.multipv, parsed);
            return;
          }
          if (line.startsWith('bestmove')) {
            const move = line.split(/\s+/)[1];
            finish(null, {
              best: move && move !== '(none)' ? move : null,
              lines: [...lines.values()].sort((a, b) => a.multipv - b.multipv),
            });
          }
        };
        this.listeners.add(listener);
        worker.postMessage(`setoption name MultiPV value ${multiPv}`);
        worker.postMessage(`position fen ${fen}`);
        worker.postMessage(`go depth ${depth} movetime ${movetime}`);
      });
    });

    this.chain = run.catch(() => {});
    return run.then((result) => {
      this.cache.set(key, result);
      if (this.cache.size > MAX_CACHE) {
        const oldest = this.cache.keys().next().value;
        if (oldest !== undefined) this.cache.delete(oldest);
      }
      return result;
    });
  }

  private boot(): Promise<Worker> {
    if (this.booting) return this.booting;
    this.booting = this.start().catch((error: unknown) => {
      this.failed = true;
      this.booting = null;
      throw error;
    });
    return this.booting;
  }

  private start(): Promise<Worker> {
    return new Promise<Worker>((resolve, reject) => {
      let worker: Worker;
      try {
        worker = new Worker(new URL(SCRIPT, document.baseURI));
      } catch (error) {
        reject(error);
        return;
      }
      worker.onmessage = (event) => this.emit(String(event.data));
      worker.onerror = () => {
        this.failed = true;
      };

      let uciOk = false;
      let settled = false;
      const timer = setTimeout(() => finish(new Error('Stockfish did not start')), BOOT_TIMEOUT);
      const listener = (line: string): void => {
        if (!uciOk && line === 'uciok') {
          uciOk = true;
          worker.postMessage('setoption name Hash value 16');
          worker.postMessage('setoption name UCI_AnalyseMode value true');
          worker.postMessage('isready');
          return;
        }
        if (uciOk && line === 'readyok') finish(null);
      };
      const finish = (error: Error | null): void => {
        if (settled) return;
        settled = true;
        clearTimeout(timer);
        this.listeners.delete(listener);
        if (error) reject(error);
        else {
          this.worker = worker;
          resolve(worker);
        }
      };
      this.listeners.add(listener);
      worker.postMessage('uci');
    });
  }

  private emit(line: string): void {
    for (const listener of this.listeners) listener(line);
  }
}

export const stockfish = new Stockfish();

/** Parse one UCI `info` line into an evaluated line, or null if it carries no PV. */
export function parseInfo(line: string): EngineLine | null {
  if (!line.includes(' pv ') || line.includes('lowerbound') || line.includes('upperbound')) {
    return null;
  }
  const pv = / pv (.+)$/.exec(line);
  if (!pv) return null;
  const cp = / score cp (-?\d+)/.exec(line);
  const mate = / score mate (-?\d+)/.exec(line);
  return {
    depth: Number(/ depth (\d+)/.exec(line)?.[1] ?? 0),
    multipv: Number(/ multipv (\d+)/.exec(line)?.[1] ?? 1),
    cp: cp ? Number(cp[1]) : null,
    mate: mate ? Number(mate[1]) : null,
    pv: pv[1].trim().split(/\s+/),
  };
}

/** Flip a score so it is read from the given side's point of view. */
export function fromSide(score: EngineScore, side: Side, position: string): EngineScore {
  const sign = sideToMove(position) === side ? 1 : -1;
  return {
    cp: score.cp === null ? null : score.cp * sign,
    mate: score.mate === null ? null : score.mate * sign,
  };
}

/** A single comparable number: mate is worth more than any evaluation. */
export function centipawns(score: EngineScore): number {
  if (score.mate !== null) {
    return score.mate > 0 ? 100_000 - score.mate : -100_000 - score.mate;
  }
  return score.cp ?? 0;
}

export function formatScore(score: EngineScore): string {
  if (score.mate !== null) {
    return score.mate > 0 ? `mate in ${score.mate}` : `mated in ${-score.mate}`;
  }
  if (score.cp === null) return 'unclear';
  const pawns = score.cp / 100;
  return `${pawns >= 0 ? '+' : ''}${pawns.toFixed(1)}`;
}

/** Move number and side, as written in a scoresheet: `12…Nf6` or `12.Nf6`. */
function numbered(fen: string, san: string): string {
  const parts = fen.split(' ');
  const full = Number(parts[5] ?? 1);
  return parts[1] === 'b' ? `${full}…${san}` : `${full}.${san}`;
}

/**
 * Explain why a move was rejected. The puzzle's move is the reference, but the
 * engine judges the position: a move can be wrong for the book yet still hold
 * the win, and saying so is more useful than pretending it lost.
 */
export async function explainWrong(input: {
  fen: string;
  playedUci: string;
  bookUci: string;
  solver: Side;
}): Promise<WrongReport> {
  const { fen, playedUci, bookUci, solver } = input;
  const played = applyUci(fen, playedUci);
  const bookSan = sanOf(fen, bookUci) || bookUci;

  const [best, reply] = await Promise.all([
    stockfish.analyse(fen, { depth: 16, movetime: 1200 }),
    stockfish.analyse(played.fen, { depth: 16, movetime: 900 }),
  ]);

  const bestLine = best.lines[0];
  const replyLine = reply.lines[0];
  if (!bestLine || !replyLine) {
    return {
      tone: 'ok',
      headline: 'Stockfish could not judge that move.',
      detail: `The book move is ${bookSan}.`,
    };
  }

  const before = fromSide(bestLine, solver, fen);
  const after = fromSide(replyLine, solver, played.fen);
  const refutation = replyLine.pv[0] ? numbered(played.fen, sanOf(played.fen, replyLine.pv[0])) : '';
  const bestText = formatScore(before);
  const afterText = formatScore(after);
  const evalText = refutation
    ? `After ${refutation} you are at ${afterText} (best was ${bestText}).`
    : `You are at ${afterText} (best was ${bestText}).`;

  if (played.checkmate) {
    return {
      tone: 'warn',
      headline: 'That is checkmate, but not the line.',
      detail: `The puzzle expects ${bookSan}. ${evalText}`,
    };
  }

  const loss = centipawns(before) - centipawns(after);

  if (after.mate !== null && after.mate < 0) {
    return {
      tone: 'bad',
      headline:
        after.mate === -1 ? 'That allows mate in one.' : `That allows a forced mate in ${-after.mate}.`,
      detail: evalText,
    };
  }

  if (before.mate !== null && before.mate > 0) {
    return {
      tone: 'bad',
      headline: 'That throws away a forced mate.',
      detail: `${evalText} ${bookSan} keeps the mate.`,
    };
  }

  if (loss >= 250) {
    return { tone: 'bad', headline: 'That is a blunder.', detail: `${evalText} ${bookSan} was best.` };
  }
  if (loss >= 120) {
    return { tone: 'warn', headline: 'That is a mistake.', detail: `${evalText} ${bookSan} was best.` };
  }
  if (loss >= 60) {
    return {
      tone: 'warn',
      headline: 'That is an inaccuracy.',
      detail: `${evalText} ${bookSan} was stronger.`,
    };
  }

  return {
    tone: 'ok',
    headline: 'That move is nearly as strong as the book line.',
    detail: `Stockfish rates it ${afterText}, about the same as ${bookSan} (${bestText}). The puzzle still expects the book move.`,
  };
}

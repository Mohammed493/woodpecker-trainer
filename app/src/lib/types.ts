export type Side = 'white' | 'black';

/** One trainable position, in the same shape the Rust importer produces. */
export interface Puzzle {
  /** Stable id: `lichess:<id>` or `book:<chapter>:<ord>`. */
  id: string;
  /** Position before the automatic setup move (if any). */
  fen: string;
  /** Opponent move played automatically, in UCI. */
  setup?: string;
  /** UCI moves starting with the solver's first move. */
  solution: string[];
  /** The same line in SAN, when the source provides it (book courses). */
  solutionSan?: string[];
  rating?: number;
  themes: string[];
  source: 'lichess' | 'book';
  /** Book exercises carry a name and a level. */
  name?: string;
  chapter?: string;
  level?: 'easy' | 'intermediate' | 'advanced';
  /** Book comment after each ply (empty string when none). */
  comments?: string[];
  /** Text before the first move (citation, instructions). */
  preamble?: string;
}

export interface Course {
  id: string;
  name: string;
  source: string;
  chapters: Chapter[];
}

export interface Chapter {
  name: string;
  kind: 'text' | 'examples' | 'exercises';
  level?: 'easy' | 'intermediate' | 'advanced';
  items: Puzzle[];
}

export type Outcome = 'solved' | 'failed' | 'skipped';

export interface Attempt {
  puzzleId: string;
  outcome: Outcome;
  ms: number;
  firstMoveMs: number | null;
  hints: number;
  retries: number;
  at: number;
}

export interface Session {
  kind: 'pack' | 'course' | 'review';
  label: string;
  items: Puzzle[];
  index: number;
  results: Attempt[];
  startedAt: number;
  targetMs?: number;
  /** Book set this session trains (a chapter), when the session is a cycle. */
  setKey?: string;
  /** 1-based Woodpecker cycle number. */
  cycle?: number;
  /** Book name and chapter for the cycle record. */
  course?: string;
  chapter?: string;
}

/**
 * A session set aside when another one starts, so a Woodpecker cycle survives a
 * detour through a Lichess drill, an app restart, or moving to another device.
 */
export interface ParkedSession extends Session {
  /** Stable id for resume/discard actions. */
  id: string;
  /** When the session was set aside. */
  parkedAt: number;
}

/** One completed pass over a book set. */
export interface CycleRecord {
  setKey: string;
  course: string;
  chapter: string;
  /** 1-based cycle number. */
  number: number;
  items: number;
  solved: number;
  /** Total time spent on the pass, in ms. */
  ms: number;
  /** Time the pass was aiming at, in ms. */
  targetMs: number;
  startedAt: number;
  finishedAt: number;
}

export interface ResultRow extends Attempt {
  puzzle: Puzzle;
}

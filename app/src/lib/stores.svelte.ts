import type { Attempt, CycleRecord, Outcome, ParkedSession, Puzzle, Session } from './types';
import {
  listCourses,
  listPacks,
  puzzlesById,
  samplePack,
  type CourseSummary,
  type PackSummary,
} from './backend';
import { dayKey, prettyTheme, shuffle } from './format';
import { SAMPLE_PUZZLES } from './sample';

export type Route = 'home' | 'train' | 'summary' | 'courses' | 'lab' | 'stats' | 'settings';

export interface Settings {
  mode: 'key' | 'full';
  showTimer: boolean;
  sound: boolean;
  animationMs: number;
  autoNextMs: number;
  coordinates: boolean;
  /** Explain rejected moves with the bundled Stockfish engine. */
  engine: boolean;
  /** Share of the previous cycle's time a new cycle aims for. */
  cycleFactor: number;
}

/** Seconds per position a cycle target never drops below. */
export const CYCLE_FLOOR_SECONDS = 3;
/** First-cycle allowance: the book's 12 s per position. */
export const CYCLE_BASE_SECONDS = 12;
/** How many set-aside sessions Home keeps. */
export const MAX_PARKED_SESSIONS = 5;

export interface PuzzleProgress {
  attempts: number;
  solved: number;
  failed: number;
  bestMs: number | null;
  lastMs: number | null;
  lastSeen: number;
  dueAt: number | null;
  streak: number;
  /**
   * Lichess motif tags for this position, cached at the first attempt so the
   * weakness drill works offline and after a sync from another device.
   */
  themes?: string[];
}

/** Attempts and outcomes for one motif, aggregated over cached position tags. */
export interface MotifStat {
  theme: string;
  attempts: number;
  solved: number;
  failed: number;
  positions: number;
  lastSeen: number;
}

/**
 * Tags that describe length, phase or quality rather than a tactical idea.
 * They are excluded from weakness ranking (specific mate and endgame tags stay).
 */
const META_THEMES = new Set([
  'short',
  'long',
  'veryLong',
  'oneMove',
  'opening',
  'middlegame',
  'endgame',
  'crushing',
  'advantage',
  'equality',
  'defensiveMove',
  'master',
  'masterVsMaster',
  'superGM',
  'player',
  'mate',
]);

/** True for a tag that names a tactical idea, not length, phase or quality. */
export function isTacticalTheme(theme: string): boolean {
  return !META_THEMES.has(theme);
}

/** A motif needs this many attempts over at least this many positions to rank. */
const WEAK_MIN_ATTEMPTS = 3;
const WEAK_MIN_POSITIONS = 2;
/** Pseudo-count pulling small samples toward the player's overall miss rate. */
const WEAK_PRIOR_WEIGHT = 4;

/**
 * Today's training counters, kept per calendar day for quests. This is local
 * bookkeeping: it is persisted and exported, but not merged across devices, so
 * two phones cannot double-count the same day.
 */
export interface DayStats {
  attempts: number;
  solved: number;
  /** Solved without using a hint. */
  clean: number;
  /** Solved during a spaced-review session. */
  reviews: number;
}

export interface Quest {
  id: string;
  label: string;
  detail: string;
  goal: number;
  progress: number;
  done: boolean;
}

/** A rung on the solved-position ladder, shown as a belt. */
export interface Belt {
  index: number;
  name: string;
  color: string;
  next: { name: string; at: number } | null;
  /** Solves still needed for the next belt; 0 at the top. */
  toNext: number;
  /** Progress through the current belt, 0..1. */
  progress: number;
}

const BELTS: { name: string; at: number; color: string }[] = [
  { name: 'White', at: 0, color: '#e8eef7' },
  { name: 'Yellow', at: 25, color: '#e8c84a' },
  { name: 'Orange', at: 75, color: '#e8a33d' },
  { name: 'Green', at: 150, color: '#4cc38a' },
  { name: 'Blue', at: 300, color: '#5aa9e6' },
  { name: 'Brown', at: 600, color: '#b07d52' },
  { name: 'Black', at: 1200, color: '#c3ccd9' },
];

export interface HistoryEntry {
  at: number;
  kind: Session['kind'];
  label: string;
  total: number;
  solved: number;
  ms: number;
}

/** Result of the pass that just finished, shown on the summary screen. */
export interface CycleSummary {
  setKey: string;
  course: string;
  chapter: string;
  number: number;
  targetMs: number;
  ms: number;
  items: number;
  solved: number;
  /** Target for the next pass over the same set. */
  nextTargetMs: number;
}

const STORAGE_KEY = 'wt.v1';

/** A saved pack filter ("themed drill") that can be replayed from Home. */
export interface SavedSet {
  id: string;
  name: string;
  packPath: string;
  themes: string[];
  minRating: number;
  maxRating: number;
  count: number;
}

interface Persisted {
  settings: Settings;
  progress: Record<string, PuzzleProgress>;
  history: HistoryEntry[];
  cycles: CycleRecord[];
  sets: SavedSet[];
  streak: { days: string[]; current: number };
  journal: Record<string, DayStats>;
  session: Session | null;
  /** When the active session last changed; newest change wins across devices. */
  sessionUpdatedAt: number;
  parked: ParkedSession[];
  /** Parked session ids removed locally, with the removal time, so sync can't restore them. */
  parkedRemoved: Record<string, number>;
}

const DEFAULTS: Settings = {
  mode: 'full',
  showTimer: true,
  sound: true,
  animationMs: 180,
  autoNextMs: 900,
  coordinates: true,
  engine: true,
  cycleFactor: 0.6,
};

function todayKey(): string {
  const now = new Date();
  return `${now.getFullYear()}-${String(now.getMonth() + 1).padStart(2, '0')}-${String(now.getDate()).padStart(2, '0')}`;
}

function isRecord(value: unknown): value is Record<string, unknown> {
  return Boolean(value) && typeof value === 'object' && !Array.isArray(value);
}

export function isSession(value: unknown): value is Session {
  return (
    isRecord(value) &&
    typeof value.label === 'string' &&
    typeof value.index === 'number' &&
    Array.isArray(value.items) &&
    Array.isArray(value.results)
  );
}

export function isParkedSession(value: unknown): value is ParkedSession {
  return (
    isSession(value) &&
    typeof (value as ParkedSession).id === 'string' &&
    typeof (value as ParkedSession).parkedAt === 'number'
  );
}

function sanitizeJournal(value: unknown): Record<string, DayStats> {
  if (!isRecord(value)) return {};
  const out: Record<string, DayStats> = {};
  for (const [key, raw] of Object.entries(value)) {
    if (!isRecord(raw)) continue;
    const number = (field: unknown): number =>
      typeof field === 'number' && Number.isFinite(field) ? Math.max(0, Math.floor(field)) : 0;
    out[key] = {
      attempts: number(raw.attempts),
      solved: number(raw.solved),
      clean: number(raw.clean),
      reviews: number(raw.reviews),
    };
  }
  return out;
}

function sanitizeRemoved(value: unknown): Record<string, number> {
  if (!isRecord(value)) return {};
  const out: Record<string, number> = {};
  for (const [id, at] of Object.entries(value)) {
    if (typeof at === 'number' && Number.isFinite(at)) out[id] = at;
  }
  return out;
}

class AppState {
  route = $state<Route>('home');
  settings = $state<Settings>({ ...DEFAULTS });
  progress = $state<Record<string, PuzzleProgress>>({});
  history = $state<HistoryEntry[]>([]);
  cycles = $state<CycleRecord[]>([]);
  sets = $state<SavedSet[]>([]);
  streakDays = $state<string[]>([]);
  /** Per-day attempt counters for quests. Local to this device. */
  journal = $state<Record<string, DayStats>>({});
  session = $state<Session | null>(null);
  /** Timestamp of the latest active-session change, used to merge across devices. */
  sessionUpdatedAt = $state(0);
  /** Sessions set aside when another one started; resumable from Home and Courses. */
  parked = $state<ParkedSession[]>([]);
  /** Removed parked-session ids with timestamps, synced as deletion markers. */
  parkedRemoved = $state<Record<string, number>>({});
  /** Set by `AuthState` so session changes schedule a cloud sync. */
  onWorkChanged: (() => void) | null = null;
  summary = $state<{
    label: string;
    kind: Session['kind'];
    results: Attempt[];
    items: Puzzle[];
    /** Present when the pass just finished was recorded as a cycle. */
    cycle?: CycleSummary;
  } | null>(null);
  /** Installed data, refreshed from the desktop shell. */
  packs = $state<PackSummary[]>([]);
  courses = $state<CourseSummary[]>([]);
  libraryBusy = $state(false);
  libraryError = $state<string | null>(null);
  /** Side panel toast. */
  toast = $state<string | null>(null);

  // Persisted lazily; the store is created once at startup.
  loaded = false;
  private librarySeq = 0;

  load(): void {
    if (this.loaded || typeof localStorage === 'undefined') return;
    this.loaded = true;
    try {
      const raw = localStorage.getItem(STORAGE_KEY);
      if (!raw) return;
      this.applyPersisted(JSON.parse(raw) as Partial<Persisted>);
    } catch {
      // Corrupt storage: start clean rather than block the app.
    }
  }

  /** Everything that lives on this device, as a plain object (export and backups). */
  snapshot(): Persisted {
    return {
      settings: this.settings,
      progress: this.progress,
      history: this.history,
      cycles: this.cycles,
      sets: this.sets,
      streak: { days: this.streakDays, current: this.currentStreak },
      journal: this.journal,
      session: this.session,
      sessionUpdatedAt: this.sessionUpdatedAt,
      parked: this.parked,
      parkedRemoved: this.parkedRemoved,
    };
  }

  /** Replace local state from a snapshot. Returns false without touching state on bad JSON. */
  restoreSnapshot(raw: string): boolean {
    try {
      const data = JSON.parse(raw) as Partial<Persisted>;
      if (!data || typeof data !== 'object' || Array.isArray(data)) return false;
      this.applyPersisted(data);
      this.summary = null;
      this.save();
      return true;
    } catch {
      return false;
    }
  }

  private applyPersisted(data: Partial<Persisted>): void {
    const settings = isRecord(data.settings) ? data.settings : {};
    this.settings = { ...DEFAULTS, ...settings };
    this.progress = isRecord(data.progress) ? data.progress : {};
    this.history = Array.isArray(data.history) ? data.history : [];
    this.cycles = Array.isArray(data.cycles) ? data.cycles : [];
    this.sets = Array.isArray(data.sets) ? data.sets : [];
    this.streakDays = Array.isArray(data.streak?.days) ? data.streak.days : [];
    this.journal = sanitizeJournal(data.journal);
    this.session = isSession(data.session) ? data.session : null;
    // Snapshots saved before session sync have no timestamp: treat an existing
    // session as current so it is uploaded rather than discarded on next sync.
    this.sessionUpdatedAt =
      typeof data.sessionUpdatedAt === 'number' && Number.isFinite(data.sessionUpdatedAt)
        ? data.sessionUpdatedAt
        : this.session
          ? Date.now()
          : 0;
    this.parked = Array.isArray(data.parked) ? data.parked.filter(isParkedSession) : [];
    this.parkedRemoved = sanitizeRemoved(data.parkedRemoved);
  }

  private workChanged(): void {
    this.onWorkChanged?.();
  }

  /** Remember that a parked session was resumed, finished or discarded. */
  private removeParked(id: string): void {
    this.parked = this.parked.filter((item) => item.id !== id);
    const removed = { ...this.parkedRemoved, [id]: Date.now() };
    const kept = Object.entries(removed)
      .sort((a, b) => b[1] - a[1])
      .slice(0, 100);
    this.parkedRemoved = Object.fromEntries(kept);
  }

  save(): void {
    if (typeof localStorage === 'undefined') return;
    try {
      localStorage.setItem(STORAGE_KEY, JSON.stringify(this.snapshot()));
    } catch {
      this.notify('Could not save progress (storage full?)');
    }
  }

  notify(message: string, ms = 2400): void {
    this.toast = message;
    setTimeout(() => {
      if (this.toast === message) this.toast = null;
    }, ms);
  }

  get currentStreak(): number {
    let streak = 0;
    const day = new Date();
    for (;;) {
      const key = `${day.getFullYear()}-${String(day.getMonth() + 1).padStart(2, '0')}-${String(day.getDate()).padStart(2, '0')}`;
      if (!this.streakDays.includes(key)) break;
      streak += 1;
      day.setDate(day.getDate() - 1);
    }
    return streak;
  }

  get dueCount(): number {
    const now = Date.now();
    return Object.values(this.progress).filter((p) => p.dueAt !== null && p.dueAt <= now).length;
  }

  get solvedTotal(): number {
    return Object.values(this.progress).reduce((sum, p) => sum + p.solved, 0);
  }

  get attemptTotal(): number {
    return Object.values(this.progress).reduce((sum, p) => sum + p.attempts, 0);
  }

  get accuracy(): number {
    const attempts = this.attemptTotal;
    return attempts === 0 ? 0 : Math.round((this.solvedTotal / attempts) * 100);
  }

  /** Counters for today, used by quests. */
  get today(): DayStats {
    return this.journal[dayKey(new Date())] ?? { attempts: 0, solved: 0, clean: 0, reviews: 0 };
  }

  /**
   * Three small daily goals derived from today's attempts. They reset at local
   * midnight because the journal is keyed by date; nothing needs clearing.
   */
  get quests(): Quest[] {
    const day = this.today;
    const make = (id: string, label: string, detail: string, goal: number, progress: number): Quest => ({
      id,
      label,
      detail,
      goal,
      progress: Math.min(progress, goal),
      done: progress >= goal,
    });
    return [
      make('warmup', 'Warm up', 'Solve 5 positions', 5, day.solved),
      make('clean', 'Sharp eyes', 'Solve 3 with no hints', 3, day.clean),
      make('review', 'Review', 'Clear 3 due positions', 3, day.reviews),
    ];
  }

  get belt(): Belt {
    let index = 0;
    for (let i = 0; i < BELTS.length; i += 1) {
      if (this.solvedTotal >= BELTS[i].at) index = i;
    }
    const current = BELTS[index];
    const next = BELTS[index + 1] ?? null;
    return {
      index,
      name: current.name,
      color: current.color,
      next: next ? { name: next.name, at: next.at } : null,
      toNext: next ? Math.max(0, next.at - this.solvedTotal) : 0,
      progress: next
        ? Math.min(1, (this.solvedTotal - current.at) / (next.at - current.at))
        : 1,
    };
  }

  /** Share of attempts that were not solved, used as the weakness baseline. */
  private get missRate(): number {
    const attempts = this.attemptTotal;
    if (attempts === 0) return 0.25;
    return Math.min(0.95, Math.max(0.05, (attempts - this.solvedTotal) / attempts));
  }

  /**
   * Accuracy per motif, aggregated from the tags cached on each position.
   * Meta tags (length, phase, quality) are skipped; specific mate and endgame
   * motifs stay. Positions without cached tags are ignored until backfilled.
   */
  get motifStats(): MotifStat[] {
    const out = new Map<string, MotifStat>();
    for (const progress of Object.values(this.progress)) {
      if (!progress.themes?.length) continue;
      for (const theme of progress.themes) {
        if (META_THEMES.has(theme)) continue;
        const row = out.get(theme) ?? {
          theme,
          attempts: 0,
          solved: 0,
          failed: 0,
          positions: 0,
          lastSeen: 0,
        };
        row.attempts += progress.attempts;
        row.solved += progress.solved;
        row.failed += progress.failed;
        row.positions += 1;
        row.lastSeen = Math.max(row.lastSeen, progress.lastSeen);
        out.set(theme, row);
      }
    }
    return [...out.values()].sort(
      (a, b) => b.attempts - a.attempts || a.theme.localeCompare(b.theme),
    );
  }

  /**
   * The motifs this player misses most. Small samples are pulled toward the
   * overall miss rate, so one lucky miss does not top the list. Ranked worst
   * first; empty until a motif has been seen a few times.
   */
  weakMotifs(limit = 4): MotifStat[] {
    const prior = this.missRate;
    return this.motifStats
      .filter(
        (row) => row.attempts >= WEAK_MIN_ATTEMPTS && row.positions >= WEAK_MIN_POSITIONS,
      )
      .map((row) => ({
        row,
        score: (row.failed + prior * WEAK_PRIOR_WEIGHT) / (row.attempts + WEAK_PRIOR_WEIGHT),
      }))
      .sort(
        (a, b) =>
          b.score - a.score ||
          b.row.attempts - a.row.attempts ||
          a.row.theme.localeCompare(b.row.theme),
      )
      .slice(0, limit)
      .map((scored) => scored.row);
  }

  private backfillTask: Promise<void> | null = null;

  /**
   * Cache motif tags for positions recorded before themes were stored (or synced
   * from an older build). Runs once per call and only fetches the gaps.
   */
  backfillThemes(): Promise<void> {
    if (!this.backfillTask) {
      this.backfillTask = this.runBackfill().finally(() => {
        this.backfillTask = null;
      });
    }
    return this.backfillTask;
  }

  private async runBackfill(): Promise<void> {
    const pack = this.packs[0];
    if (!pack) return;
    const missing = Object.entries(this.progress)
      .filter(
        ([id, entry]) => id.startsWith('lichess:') && !entry.themes?.length,
      )
      .map(([id]) => Number(id.slice('lichess:'.length)))
      .filter((id) => Number.isFinite(id));
    if (missing.length === 0) return;

    let changed = false;
    for (let offset = 0; offset < missing.length; offset += 500) {
      const chunk = missing.slice(offset, offset + 500);
      try {
        const puzzles = await puzzlesById(pack.path, chunk);
        for (const puzzle of puzzles) {
          const entry = this.progress[puzzle.id];
          if (entry && !entry.themes?.length && puzzle.themes.length > 0) {
            entry.themes = [...puzzle.themes];
            changed = true;
          }
        }
      } catch {
        // Pack moved or replaced: leave the remaining entries untagged.
        return;
      }
    }
    if (changed) this.save();
  }

  /**
   * Start a mixed drill drawn from the player's weakest motifs: a few positions
   * per motif, topped up with a general sample when a motif is thin. Falls back
   * to the built-in sample in the browser. Returns the motifs used, or null when
   * there is not enough history.
   */
  async startWeaknessDrill(
    options: { count?: number; minRating?: number; maxRating?: number } = {},
  ): Promise<string[] | null> {
    await this.backfillThemes();
    const weak = this.weakMotifs(3);
    if (weak.length === 0) return null;

    const count = Math.max(1, options.count ?? 10);
    const minRating = options.minRating ?? 1000;
    const maxRating = options.maxRating ?? 1800;
    const themes = weak.map((row) => row.theme);
    const label = `Weakness drill: ${themes.map(prettyTheme).join(', ')}`;
    const pack = this.packs[0];

    if (!pack) {
      const wanted = new Set(themes);
      const pool = SAMPLE_PUZZLES.filter((puzzle) =>
        puzzle.themes.some((theme) => wanted.has(theme)),
      );
      if (pool.length === 0) return null;
      this.startSession(shuffle(pool).slice(0, count), 'pack', label);
      return themes;
    }

    const perTheme = Math.max(1, Math.ceil(count / weak.length));

    const batches = await Promise.all(
      weak.map((row) =>
        this.sampleFiltered({
          packPath: pack.path,
          themes: [row.theme],
          minRating,
          maxRating,
          count: perTheme,
        }),
      ),
    );

    const seen = new Set<string>();
    const items: Puzzle[] = [];
    for (const batch of batches) {
      for (const puzzle of batch) {
        if (!seen.has(puzzle.id)) {
          seen.add(puzzle.id);
          items.push(puzzle);
        }
      }
    }

    if (items.length < count) {
      const extra = await this.sampleFiltered({
        packPath: pack.path,
        themes: [],
        minRating,
        maxRating,
        count: count - items.length,
      });
      for (const puzzle of extra) {
        if (!seen.has(puzzle.id)) {
          seen.add(puzzle.id);
          items.push(puzzle);
        }
      }
    }
    if (items.length === 0) return null;

    this.startSession(shuffle(items).slice(0, count), 'pack', label);
    return themes;
  }

  startSession(
    items: Puzzle[],
    kind: Session['kind'],
    label: string,
    targetMs?: number,
    extras: Pick<Session, 'setKey' | 'cycle' | 'course' | 'chapter'> = {},
  ): void {
    // Keep the session in progress instead of losing it; it can be resumed from Home.
    this.parkCurrent();
    this.session = {
      kind,
      label,
      items,
      index: 0,
      results: [],
      startedAt: Date.now(),
      targetMs,
      ...extras,
    };
    this.sessionUpdatedAt = Date.now();
    this.summary = null;
    this.route = 'train';
    this.save();
    this.workChanged();
  }

  /**
   * Set the active session aside so another one can start. A session whose first
   * position was not touched yet has nothing worth keeping.
   * The per-position timers restart on resume, so paused time never counts.
   */
  private parkCurrent(): void {
    const session = this.session;
    if (!session) return;
    if (session.results.length === 0 && session.index === 0) return;
    this.parkSession(session);
  }

  private parkSession(session: Session): void {
    const key = this.parkKey(session);
    const entry: ParkedSession = {
      ...session,
      results: [...session.results],
      id: `park-${Date.now().toString(36)}-${Math.random().toString(36).slice(2, 7)}`,
      parkedAt: Date.now(),
    };
    // One parked pass per set (or label): a newer pause replaces the older one.
    this.parked = [
      entry,
      ...this.parked.filter((other) => this.parkKey(other) !== key),
    ].slice(0, MAX_PARKED_SESSIONS);
  }

  private parkKey(session: Session): string {
    return session.setKey ? `set:${session.setKey}` : `label:${session.label}`;
  }

  /** Resume a set-aside session, parking whatever is active now. */
  resumeParked(id: string): void {
    const entry = this.parked.find((item) => item.id === id);
    if (!entry) return;
    this.removeParked(id);
    this.parkCurrent();
    this.session = {
      kind: entry.kind,
      label: entry.label,
      items: entry.items,
      index: entry.index,
      results: [...entry.results],
      startedAt: entry.startedAt,
      targetMs: entry.targetMs,
      setKey: entry.setKey,
      cycle: entry.cycle,
      course: entry.course,
      chapter: entry.chapter,
    };
    this.sessionUpdatedAt = Date.now();
    this.summary = null;
    this.route = 'train';
    this.save();
    this.workChanged();
  }

  discardParked(id: string): void {
    this.removeParked(id);
    this.save();
    this.workChanged();
  }

  /** The set-aside pass over a book chapter, if any. */
  parkedForSet(setKey: string): ParkedSession | undefined {
    return this.parked.find((item) => item.setKey === setKey);
  }

  /** Completed passes over one book set, oldest first. */
  cyclesFor(setKey: string): CycleRecord[] {
    return this.cycles.filter((cycle) => cycle.setKey === setKey);
  }

  lastCycle(setKey: string): CycleRecord | undefined {
    const list = this.cyclesFor(setKey);
    return list.length > 0 ? list[list.length - 1] : undefined;
  }

  /**
   * Time a pass over `count` positions should aim for: the first cycle gets the
   * book's 12 s/position, later cycles a share of the previous total (0.6 by default).
   * Never below 3 s/position, so a fast pass cannot set an impossible target.
   */
  cycleTarget(setKey: string, count: number): number {
    const floor = count * CYCLE_FLOOR_SECONDS * 1000;
    const last = this.lastCycle(setKey);
    if (!last) return Math.max(count * CYCLE_BASE_SECONDS * 1000, floor);
    return Math.max(Math.round(last.ms * this.settings.cycleFactor), floor);
  }

  /** Start the next pass over a book chapter. */
  startCycle(course: string, chapter: string, items: Puzzle[], setKey: string): void {
    const number = (this.lastCycle(setKey)?.number ?? 0) + 1;
    this.startSession(
      [...items],
      'course',
      `${course} · ${chapter}`,
      this.cycleTarget(setKey, items.length),
      { setKey, cycle: number, course, chapter },
    );
  }

  resume(): void {
    if (this.session) this.route = 'train';
  }

  /** Mark the active session as changed after the trainer advances a position. */
  touchSession(): void {
    if (!this.session) return;
    this.sessionUpdatedAt = Date.now();
    this.save();
    this.workChanged();
  }

  /** Record one attempt. The cursor is advanced by the trainer, not here. */
  record(attempt: Attempt): void {
    const session = this.session;
    if (!session) return;
    session.results.push(attempt);
    this.sessionUpdatedAt = Date.now();
    const puzzle = session.items.find((item) => item.id === attempt.puzzleId);
    this.applyProgress(attempt, puzzle?.themes);
    this.touchJournal(attempt);
    this.save();
    this.workChanged();
  }

  /** Update today's quest counters. */
  private touchJournal(attempt: Attempt): void {
    const key = dayKey(new Date(attempt.at));
    const day = this.journal[key] ?? { attempts: 0, solved: 0, clean: 0, reviews: 0 };
    const next: DayStats = { ...day, attempts: day.attempts + 1 };
    if (attempt.outcome === 'solved') {
      next.solved += 1;
      if (attempt.hints === 0) next.clean += 1;
      if (this.session?.kind === 'review') next.reviews += 1;
    }
    const journal = { ...this.journal, [key]: next };
    const keys = Object.keys(journal);
    if (keys.length > 90) {
      for (const stale of keys.sort().slice(0, keys.length - 90)) delete journal[stale];
    }
    this.journal = journal;
  }

  applyProgress(attempt: Attempt, themes?: string[]): void {
    const entry = this.progress[attempt.puzzleId] ?? {
      attempts: 0,
      solved: 0,
      failed: 0,
      bestMs: null,
      lastMs: null,
      lastSeen: 0,
      dueAt: null,
      streak: 0,
    };
    // Motif tags never change for a position, so cache them once.
    if (!entry.themes?.length && themes?.length) entry.themes = [...themes];
    entry.attempts += 1;
    entry.lastSeen = attempt.at;
    if (attempt.outcome === 'solved') {
      entry.solved += 1;
      entry.streak += 1;
      entry.lastMs = attempt.ms;
      entry.bestMs = entry.bestMs === null ? attempt.ms : Math.min(entry.bestMs, attempt.ms);
      const ladder = [1, 3, 7, 16, 35, 75];
      const days = ladder[Math.min(entry.streak - 1, ladder.length - 1)];
      entry.dueAt = attempt.at + days * 86_400_000;
    } else {
      entry.failed += 1;
      entry.streak = 0;
      entry.dueAt = attempt.at + 86_400_000;
    }
    this.progress[attempt.puzzleId] = entry;
    this.touchStreak();
  }

  touchStreak(): void {
    const key = todayKey();
    if (!this.streakDays.includes(key)) {
      this.streakDays = [...this.streakDays, key].slice(-400);
    }
  }

  /**
   * Finish the current session and open the summary.
   * `completed` marks a pass that went through every position, which is what a
   * Woodpecker cycle is; ending early keeps the attempts but records no cycle.
   */
  finish(completed = false): void {
    const session = this.session;
    if (!session) return;

    // One outcome per position: the last attempt decides.
    const final = new Map<string, Attempt>();
    for (const result of session.results) final.set(result.puzzleId, result);
    const solved = [...final.values()].filter((r) => r.outcome === 'solved').length;
    const ms = session.results.reduce((sum, r) => sum + r.ms, 0);
    const finishedAt = Date.now();

    this.history = [
      {
        at: finishedAt,
        kind: session.kind,
        label: session.label,
        total: final.size,
        solved,
        ms,
      },
      ...this.history,
    ].slice(0, 60);

    let cycle: CycleSummary | undefined;
    if (session.setKey && session.cycle && completed && final.size >= session.items.length) {
      const record: CycleRecord = {
        setKey: session.setKey,
        course: session.course ?? session.label,
        chapter: session.chapter ?? '',
        number: session.cycle,
        items: session.items.length,
        solved,
        ms,
        targetMs: session.targetMs ?? this.cycleTarget(session.setKey, session.items.length),
        startedAt: session.startedAt,
        finishedAt,
      };
      this.cycles = [...this.cycles, record].slice(-400);
      cycle = {
        setKey: record.setKey,
        course: record.course,
        chapter: record.chapter,
        number: record.number,
        targetMs: record.targetMs,
        ms: record.ms,
        items: record.items,
        solved: record.solved,
        nextTargetMs: this.cycleTarget(record.setKey, record.items),
      };
    }

    this.summary = {
      label: session.label,
      kind: session.kind,
      results: session.results.slice(),
      items: session.items,
      cycle,
    };
    this.session = null;
    this.sessionUpdatedAt = Date.now();
    this.route = 'summary';
    this.save();
    this.workChanged();
  }

  abandon(): void {
    this.session = null;
    this.sessionUpdatedAt = Date.now();
    this.save();
    this.workChanged();
    this.route = 'home';
  }

  outcomeFor(puzzleId: string): Outcome | null {
    const progress = this.progress[puzzleId];
    if (!progress) return null;
    return progress.failed > 0 && progress.streak === 0 ? 'failed' : progress.solved > 0 ? 'solved' : null;
  }

  /** Reload packs and courses from the desktop shell (no-op in a plain browser). */
  async loadLibrary(): Promise<void> {
    const seq = ++this.librarySeq;
    this.libraryBusy = true;
    this.libraryError = null;
    try {
      const [packs, courses] = await Promise.all([listPacks(), listCourses()]);
      // A sync may finish installing courses while an earlier load is in flight.
      if (seq !== this.librarySeq) return;
      this.packs = packs;
      this.courses = courses;
    } catch (error) {
      if (seq === this.librarySeq) this.libraryError = String(error);
    } finally {
      if (seq === this.librarySeq) this.libraryBusy = false;
    }
  }

  /**
   * Ten-puzzle set: use the largest installed pack when there is one, otherwise the
   * built-in sample. Ratings default to a wide beginner/intermediate band.
   */
  async sampleFromLibrary(count: number, minRating = 1100, maxRating = 1700): Promise<Puzzle[] | null> {
    const pack = this.packs[0];
    if (!pack) return null;
    try {
      const puzzles = await samplePack(pack.path, { minRating, maxRating, limit: count });
      return puzzles.length > 0 ? puzzles : null;
    } catch (error) {
      this.libraryError = String(error);
      return null;
    }
  }

  /** Draw a set from a pack with theme and rating filters. */
  async sampleFiltered(options: {
    packPath?: string;
    themes: string[];
    minRating: number;
    maxRating: number;
    count: number;
  }): Promise<Puzzle[]> {
    const pack = options.packPath
      ? this.packs.find((p) => p.path === options.packPath)
      : this.packs[0];
    if (!pack) return [];
    try {
      return await samplePack(pack.path, {
        themes: options.themes,
        minRating: options.minRating,
        maxRating: options.maxRating,
        limit: options.count,
      });
    } catch (error) {
      this.libraryError = String(error);
      return [];
    }
  }

  addSet(set: SavedSet): void {
    this.sets = [...this.sets, set].slice(-30);
    this.save();
  }

  removeSet(id: string): void {
    this.sets = this.sets.filter((set) => set.id !== id);
    this.save();
  }
}

export const app = new AppState();

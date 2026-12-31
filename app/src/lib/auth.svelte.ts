import { createClient, type Session, type SupabaseClient, type User } from '@supabase/supabase-js';
import {
  exportCourses,
  importCourses,
  isAndroid,
  isTauri,
  oauthBegin,
  oauthCancel,
  oauthWait,
  type SyncCourseRecord,
} from './backend';
import {
  app,
  isParkedSession,
  isSession,
  MAX_PARKED_SESSIONS,
  type HistoryEntry,
  type PuzzleProgress,
  type SavedSet,
} from './stores.svelte';
import type { CycleRecord, ParkedSession, Session as WorkSession } from './types';

const SUPABASE_URL = (import.meta.env.VITE_SUPABASE_URL ?? '').trim();
const SUPABASE_ANON_KEY = (import.meta.env.VITE_SUPABASE_ANON_KEY ?? '').trim();
const TABLE = 'progress';
const STAMP_KEY = 'wt.sync.v1';
/** Custom-scheme redirect registered by the Android build (see docs/AUTH.md). */
const MOBILE_REDIRECT = 'woodpecker://auth-callback';
const MOBILE_TIMEOUT_MS = 5 * 60 * 1000;
const HANDLED_CALLBACK_KEY = 'wt.oauth.handled';

/**
 * Everything that follows the account across devices: training progress, the
 * imported Woodpecker courses (positions, lines, comments) and the unfinished
 * session plus paused sessions, so a pass can continue on another device. Board
 * settings, journal counters and Lichess packs stay local.
 */
export interface SyncBlob {
  progress: Record<string, PuzzleProgress>;
  history: HistoryEntry[];
  cycles: CycleRecord[];
  sets: SavedSet[];
  streakDays: string[];
  courses: SyncCourseRecord[];
  session: WorkSession | null;
  sessionUpdatedAt: number;
  parked: ParkedSession[];
  parkedRemoved: Record<string, number>;
  savedAt: number;
}

function normalizeRemoved(value: unknown): Record<string, number> {
  if (!value || typeof value !== 'object' || Array.isArray(value)) return {};
  const out: Record<string, number> = {};
  for (const [id, at] of Object.entries(value)) {
    if (typeof at === 'number' && Number.isFinite(at)) out[id] = at;
  }
  return out;
}

/** Courses are matched case-insensitively by title, mirroring the file name. */
function courseKey(entry: SyncCourseRecord): string {
  return entry.course.name.trim().toLowerCase();
}

function normalizeCourses(value: unknown): SyncCourseRecord[] {
  if (!Array.isArray(value)) return [];
  const out: SyncCourseRecord[] = [];
  for (const item of value) {
    if (!item || typeof item !== 'object') continue;
    const record = item as { course?: unknown; modifiedAt?: unknown };
    const course = record.course;
    if (!course || typeof course !== 'object') continue;
    const shape = course as { name?: unknown; chapters?: unknown };
    if (typeof shape.name !== 'string' || !shape.name.trim() || !Array.isArray(shape.chapters)) continue;
    out.push({
      course: course as SyncCourseRecord['course'],
      modifiedAt:
        typeof record.modifiedAt === 'number' && Number.isFinite(record.modifiedAt)
          ? record.modifiedAt
          : 0,
    });
  }
  return out;
}

interface SyncStamp {
  userId: string;
  at: number;
}

function clone<T>(value: T): T {
  return JSON.parse(JSON.stringify(value)) as T;
}

function readStamp(): SyncStamp | null {
  try {
    const raw = localStorage.getItem(STAMP_KEY);
    if (!raw) return null;
    const value = JSON.parse(raw) as Partial<SyncStamp>;
    return typeof value.userId === 'string' && typeof value.at === 'number'
      ? { userId: value.userId, at: value.at }
      : null;
  } catch {
    return null;
  }
}

function writeStamp(stamp: SyncStamp): void {
  try {
    localStorage.setItem(STAMP_KEY, JSON.stringify(stamp));
  } catch {
    // A full localStorage must not break sync.
  }
}

function readHandledCallback(): string | null {
  try {
    return sessionStorage.getItem(HANDLED_CALLBACK_KEY);
  } catch {
    return null;
  }
}

function writeHandledCallback(url: string): void {
  try {
    sessionStorage.setItem(HANDLED_CALLBACK_KEY, url);
  } catch {
    // Losing the dedupe marker only means a stale callback could be retried.
  }
}

function localBlob(courses: SyncCourseRecord[]): SyncBlob {
  return {
    progress: clone(app.progress),
    history: clone(app.history),
    cycles: clone(app.cycles),
    sets: clone(app.sets),
    streakDays: [...app.streakDays],
    courses,
    session: clone(app.session),
    sessionUpdatedAt: app.sessionUpdatedAt,
    parked: clone(app.parked),
    parkedRemoved: { ...app.parkedRemoved },
    savedAt: Date.now(),
  };
}

async function localCourses(): Promise<SyncCourseRecord[]> {
  try {
    return await exportCourses();
  } catch (error) {
    console.warn('[auth] could not read local courses for sync', error);
    return [];
  }
}

function applyBlob(blob: SyncBlob): void {
  app.progress = blob.progress;
  app.history = blob.history;
  app.cycles = blob.cycles;
  app.sets = blob.sets;
  app.streakDays = blob.streakDays;
  app.session = blob.session ? clone(blob.session) : null;
  app.sessionUpdatedAt = blob.sessionUpdatedAt;
  app.parked = clone(blob.parked);
  app.parkedRemoved = { ...blob.parkedRemoved };
  app.save();
}

function normalizeBlob(raw: unknown): SyncBlob | null {
  if (!raw || typeof raw !== 'object') return null;
  const value = raw as Partial<SyncBlob>;
  return {
    progress:
      value.progress && typeof value.progress === 'object' && !Array.isArray(value.progress)
        ? value.progress
        : {},
    history: Array.isArray(value.history) ? value.history : [],
    cycles: Array.isArray(value.cycles) ? value.cycles : [],
    sets: Array.isArray(value.sets) ? value.sets : [],
    streakDays: Array.isArray(value.streakDays)
      ? value.streakDays.filter((day): day is string => typeof day === 'string')
      : [],
    courses: normalizeCourses(value.courses),
    session: isSession(value.session) ? value.session : null,
    sessionUpdatedAt:
      typeof value.sessionUpdatedAt === 'number' && Number.isFinite(value.sessionUpdatedAt)
        ? value.sessionUpdatedAt
        : 0,
    parked: Array.isArray(value.parked) ? value.parked.filter(isParkedSession) : [],
    parkedRemoved: normalizeRemoved(value.parkedRemoved),
    savedAt: typeof value.savedAt === 'number' ? value.savedAt : 0,
  };
}

/**
 * Combine two snapshots without double-counting attempts: for each position keep the
 * entry seen most recently (lastSeen). History, cycles and sets are unioned; the local
 * side wins ties so unsynced work is never dropped.
 */
function mergeBlobs(local: SyncBlob, remote: SyncBlob | null): SyncBlob {
  if (!remote) return local;

  const progress: Record<string, PuzzleProgress> = { ...remote.progress };
  for (const [id, entry] of Object.entries(local.progress)) {
    const other = progress[id];
    if (!other || entry.lastSeen >= other.lastSeen) progress[id] = entry;
    // Motif tags are immutable per position: keep whichever side has them.
    else if (!other.themes?.length && entry.themes?.length) {
      progress[id] = { ...other, themes: entry.themes };
    }
  }

  const history = new Map<string, HistoryEntry>();
  for (const entry of remote.history) history.set(`${entry.at}|${entry.kind}|${entry.label}`, entry);
  for (const entry of local.history) history.set(`${entry.at}|${entry.kind}|${entry.label}`, entry);

  const cycles = new Map<string, CycleRecord>();
  for (const cycle of remote.cycles) cycles.set(`${cycle.setKey}|${cycle.number}`, cycle);
  for (const cycle of local.cycles) {
    const key = `${cycle.setKey}|${cycle.number}`;
    const previous = cycles.get(key);
    if (!previous || cycle.finishedAt >= previous.finishedAt) cycles.set(key, cycle);
  }

  const sets = new Map<string, SavedSet>();
  for (const set of remote.sets) sets.set(set.id, set);
  for (const set of local.sets) sets.set(set.id, set);

  // Courses are immutable imports with their own file timestamps; newest title wins.
  const courses = new Map<string, SyncCourseRecord>();
  for (const entry of remote.courses) courses.set(courseKey(entry), entry);
  for (const entry of local.courses) {
    const key = courseKey(entry);
    const previous = courses.get(key);
    if (!previous || entry.modifiedAt >= previous.modifiedAt) courses.set(key, entry);
  }

  // In-progress work: one active session (the most recent change wins) and a
  // small set of paused sessions. Paused sessions merge by id; deletions carry
  // tombstones so a finish, resume or discard is not undone by another device.
  const useLocalSession = local.sessionUpdatedAt >= remote.sessionUpdatedAt;
  const session = useLocalSession ? local.session : remote.session;
  const sessionUpdatedAt = Math.max(local.sessionUpdatedAt, remote.sessionUpdatedAt);

  const parkedById = new Map<string, ParkedSession>();
  for (const entry of [...remote.parked, ...local.parked]) {
    const previous = parkedById.get(entry.id);
    if (!previous || entry.parkedAt >= previous.parkedAt) parkedById.set(entry.id, entry);
  }
  const removedAt = new Map<string, number>();
  for (const source of [remote.parkedRemoved, local.parkedRemoved]) {
    for (const [id, at] of Object.entries(source)) {
      if (at > (removedAt.get(id) ?? 0)) removedAt.set(id, at);
    }
  }
  const parked = [...parkedById.values()]
    .filter((entry) => entry.parkedAt > (removedAt.get(entry.id) ?? 0))
    .sort((a, b) => b.parkedAt - a.parkedAt)
    .slice(0, MAX_PARKED_SESSIONS);
  const parkedRemoved: Record<string, number> = {};
  for (const [id, at] of [...removedAt.entries()].sort((a, b) => b[1] - a[1]).slice(0, 100)) {
    parkedRemoved[id] = at;
  }

  return {
    progress,
    history: [...history.values()].sort((a, b) => b.at - a.at).slice(0, 60),
    cycles: [...cycles.values()].sort((a, b) => a.finishedAt - b.finishedAt).slice(-400),
    sets: [...sets.values()].slice(-30),
    streakDays: [...new Set([...remote.streakDays, ...local.streakDays])].sort().slice(-400),
    courses: [...courses.values()],
    session,
    sessionUpdatedAt,
    parked,
    parkedRemoved,
    savedAt: Date.now(),
  };
}

function friendlyError(error: unknown): string {
  let message = '';
  if (typeof error === 'string') message = error;
  else if (error instanceof Error) message = error.message;
  else if (error && typeof error === 'object' && 'message' in error) {
    message = String((error as { message: unknown }).message);
  } else {
    message = String(error);
  }

  if (/cancel|access_denied/i.test(message)) return 'Sign-in cancelled';
  if (/failed to fetch|load failed|network ?error|err_(internet|name|connection|timed)/i.test(message)) {
    return 'Cannot reach Supabase. Check your connection and try again.';
  }
  return message || 'Something went wrong';
}

export class AuthState {
  readonly client: SupabaseClient | null =
    SUPABASE_URL && SUPABASE_ANON_KEY
      ? createClient(SUPABASE_URL, SUPABASE_ANON_KEY, {
          auth: {
            flowType: 'pkce',
            persistSession: true,
            autoRefreshToken: true,
            detectSessionInUrl: false,
          },
        })
      : null;

  readonly configured = this.client !== null;
  /** Sign-in needs the Tauri shell: loopback on desktop, a deep link on Android. */
  readonly available = isTauri;
  readonly mobile = isTauri && isAndroid;

  session = $state<Session | null>(null);
  busy = $state(false);
  waiting = $state(false);
  error = $state<string | null>(null);
  syncing = $state(false);
  syncError = $state<string | null>(null);
  lastSyncedAt = $state<number | null>(null);

  private started = false;
  private pendingSync: Promise<void> | null = null;
  private autoSyncTimer: ReturnType<typeof setTimeout> | null = null;
  private resumeListenersBound = false;
  private lastResumeSyncAt = 0;
  private pendingCallback: {
    resolve: (url: string) => void;
    reject: (error: Error) => void;
    timer: ReturnType<typeof setTimeout>;
  } | null = null;

  get user(): User | null {
    return this.session?.user ?? null;
  }

  get signedIn(): boolean {
    return this.session !== null;
  }

  get name(): string {
    const meta = (this.user?.user_metadata ?? {}) as Record<string, unknown>;
    for (const key of ['full_name', 'name', 'user_name']) {
      const value = meta[key];
      if (typeof value === 'string' && value.trim()) return value.trim();
    }
    return this.user?.email?.split('@')[0] ?? 'Account';
  }

  get email(): string {
    return this.user?.email ?? '';
  }

  get avatar(): string | null {
    const meta = (this.user?.user_metadata ?? {}) as Record<string, unknown>;
    return typeof meta.avatar_url === 'string' && meta.avatar_url ? meta.avatar_url : null;
  }

  get initials(): string {
    const name = this.name.trim();
    return name ? name[0].toUpperCase() : '?';
  }

  init(): void {
    if (this.started) return;
    this.started = true;
    // Starting, advancing, pausing or finishing a session pushes it to the account
    // (debounced) so another device can pick the pass up from Home.
    app.onWorkChanged = () => {
      if (this.session) this.scheduleSync(1500);
    };
    const stamp = readStamp();
    this.lastSyncedAt = stamp?.at ?? null;

    this.bindResumeSync();
    if (this.mobile) void this.initMobileDeepLinks();

    const client = this.client;
    if (!client) return;

    client.auth.onAuthStateChange((_event, session) => {
      this.session = session;
    });

    void client.auth.getSession().then(({ data }) => {
      if (data.session) {
        this.session = data.session;
        void this.syncProgress({ silent: true });
      }
    });
  }

  /**
   * Returning to an already-open app (or browser tab) pulls changes made on
   * another device. Desktop fires visibility/focus; Android also gets Tauri's
   * WINDOW_RESUMED event when the activity comes back from the background.
   */
  private bindResumeSync(): void {
    if (this.resumeListenersBound) return;
    this.resumeListenersBound = true;
    if (typeof document !== 'undefined') {
      document.addEventListener('visibilitychange', () => {
        if (document.visibilityState === 'visible') this.syncOnResume();
      });
    }
    if (typeof window !== 'undefined') {
      window.addEventListener('focus', () => this.syncOnResume());
    }
    if (isTauri) {
      void import('@tauri-apps/api/event')
        .then(({ listen, TauriEvent }) =>
          listen(TauriEvent.WINDOW_RESUMED, () => this.syncOnResume()),
        )
        .catch((error) => console.warn('[auth] resume listener unavailable', error));
    }
  }

  /** Debounced catch-up sync; skipped while signing in or already syncing. */
  private syncOnResume(): void {
    if (!this.session || this.busy || this.waiting) return;
    const now = Date.now();
    if (now - this.lastResumeSyncAt < 3000) return;
    this.lastResumeSyncAt = now;
    void this.syncProgress({ silent: true });
  }

  async signInWithGoogle(): Promise<void> {
    const client = this.client;
    if (!client) {
      this.error = 'Supabase is not configured in this build.';
      return;
    }
    if (!this.available) {
      this.error = 'Google sign-in is available in the desktop and Android apps.';
      return;
    }
    if (this.busy) return;

    this.busy = true;
    this.waiting = true;
    this.error = null;
    try {
      const redirectTo = this.mobile
        ? MOBILE_REDIRECT
        : `http://127.0.0.1:${await oauthBegin()}/callback`;
      const { data, error } = await client.auth.signInWithOAuth({
        provider: 'google',
        options: {
          redirectTo,
          skipBrowserRedirect: true,
          queryParams: { prompt: 'select_account' },
        },
      });
      if (error) throw error;
      if (!data.url) throw new Error('Supabase did not return a sign-in URL.');

      const callback = this.mobile ? this.waitForMobileCallback() : oauthWait();
      void callback.catch(() => {});
      const { openUrl } = await import('@tauri-apps/plugin-opener');
      await openUrl(data.url);

      await this.completeRedirect(await callback);
    } catch (error) {
      console.error('[auth] sign-in failed', error);
      this.error = friendlyError(error);
      if (this.mobile) this.clearPendingCallback();
      else await oauthCancel().catch(() => {});
    } finally {
      this.busy = false;
      this.waiting = false;
    }
  }

  cancelSignIn(): void {
    if (this.mobile) {
      this.clearPendingCallback();
      return;
    }
    void oauthCancel().catch(() => {});
  }

  private async initMobileDeepLinks(): Promise<void> {
    try {
      const { getCurrent, onOpenUrl } = await import('@tauri-apps/plugin-deep-link');
      await onOpenUrl((urls) => {
        for (const url of urls) {
          if (typeof url === 'string') this.handleCallbackUrl(url);
        }
      });
      const current = await getCurrent();
      for (const url of current ?? []) this.handleCallbackUrl(url);
    } catch (error) {
      console.warn('[auth] deep links are unavailable', error);
    }
  }

  private handleCallbackUrl(url: string): void {
    let parsed: URL;
    try {
      parsed = new URL(url);
    } catch {
      return;
    }
    if (parsed.protocol !== 'woodpecker:' || parsed.hostname !== 'auth-callback') return;
    if (this.signedIn || readHandledCallback() === url) return;
    writeHandledCallback(url);

    const pending = this.pendingCallback;
    if (pending) {
      this.pendingCallback = null;
      clearTimeout(pending.timer);
      pending.resolve(url);
      return;
    }
    // Cold start: the system closed the app while Google was open, then relaunched it
    // with the callback URL. The PKCE verifier is still in storage, so finish here.
    void this.finishMobileSignIn(url);
  }

  private async finishMobileSignIn(url: string): Promise<void> {
    if (!this.client || this.busy) return;
    this.busy = true;
    this.error = null;
    try {
      await this.completeRedirect(url);
    } catch (error) {
      console.error('[auth] sign-in failed', error);
      this.error = friendlyError(error);
    } finally {
      this.busy = false;
    }
  }

  private async completeRedirect(target: string): Promise<void> {
    const client = this.client;
    if (!client) throw new Error('Supabase is not configured in this build.');
    const params = new URL(target).searchParams;
    const oauthError = params.get('error_description') ?? params.get('error');
    if (oauthError) throw new Error(oauthError);
    const code = params.get('code');
    if (!code) throw new Error('The sign-in callback did not include a code.');

    const exchanged = await client.auth.exchangeCodeForSession(code);
    if (exchanged.error) throw exchanged.error;
    this.session = exchanged.data.session;
    app.notify('Signed in');
    await this.syncProgress();
  }

  private waitForMobileCallback(): Promise<string> {
    this.clearPendingCallback();
    return new Promise<string>((resolve, reject) => {
      const timer = setTimeout(() => {
        if (this.pendingCallback?.timer === timer) this.pendingCallback = null;
        reject(new Error('Google sign-in timed out'));
      }, MOBILE_TIMEOUT_MS);
      this.pendingCallback = { resolve, reject, timer };
    });
  }

  private clearPendingCallback(): void {
    const pending = this.pendingCallback;
    if (!pending) return;
    this.pendingCallback = null;
    clearTimeout(pending.timer);
    pending.reject(new Error('cancelled'));
  }

  async signOut(): Promise<void> {
    const client = this.client;
    if (!client) return;
    this.busy = true;
    this.error = null;
    try {
      const { error } = await client.auth.signOut();
      if (error) throw error;
      this.session = null;
      app.notify('Signed out');
    } catch (error) {
      this.error = friendlyError(error);
    } finally {
      this.busy = false;
    }
  }

  /** Pull the account's snapshot, merge it with local work, and write the result back. */
  async syncProgress(options: { silent?: boolean } = {}): Promise<void> {
    const client = this.client;
    const user = this.user;
    if (!client || !user) return;
    if (this.pendingSync) return this.pendingSync;

    this.pendingSync = this.runSync(client, user.id, options).finally(() => {
      this.pendingSync = null;
    });
    return this.pendingSync;
  }

  /** After a session ends, wait a moment and push in the background. */
  scheduleSync(delayMs = 1200): void {
    if (!this.session) return;
    if (this.autoSyncTimer !== null) clearTimeout(this.autoSyncTimer);
    this.autoSyncTimer = setTimeout(() => {
      this.autoSyncTimer = null;
      void this.syncProgress({ silent: true });
    }, delayMs);
  }

  private async runSync(
    client: SupabaseClient,
    userId: string,
    options: { silent?: boolean },
  ): Promise<void> {
    this.syncing = true;
    this.syncError = null;
    try {
      const { data, error } = await client
        .from(TABLE)
        .select('data')
        .eq('user_id', userId)
        .maybeSingle();
      if (error) throw error;

      const remote = normalizeBlob((data as { data?: unknown } | null)?.data);
      const localCourseList = await localCourses();
      // Snapshot local work after the round trip so nothing solved meanwhile is dropped.
      const merged = mergeBlobs(localBlob(localCourseList), remote);
      applyBlob(merged);

      // Install courses this device does not have (or has an older copy of).
      const localByKey = new Map(localCourseList.map((entry) => [courseKey(entry), entry]));
      const toInstall = (remote?.courses ?? []).filter((incoming) => {
        const local = localByKey.get(courseKey(incoming));
        return !local || incoming.modifiedAt > local.modifiedAt;
      });
      if (toInstall.length > 0) {
        const installed = await importCourses(toInstall);
        if (installed > 0) await app.loadLibrary();
      }

      const { error: writeError } = await client.from(TABLE).upsert({
        user_id: userId,
        data: merged,
        updated_at: new Date().toISOString(),
      });
      if (writeError) throw writeError;

      this.lastSyncedAt = Date.now();
      writeStamp({ userId, at: this.lastSyncedAt });
      if (!options.silent) app.notify('Progress synced');
    } catch (error) {
      this.syncError = friendlyError(error);
      if (!options.silent) app.notify('Sync failed');
    } finally {
      this.syncing = false;
    }
  }
}

export const auth = new AuthState();

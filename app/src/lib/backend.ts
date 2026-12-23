import type { Chapter, Course, Puzzle } from './types';

export interface PackSummary {
  path: string;
  name: string;
  puzzles: number;
  preset: string | null;
  builtAt: number | null;
  bytes: number;
}

export interface CourseSummary {
  path: string;
  name: string;
  source: string;
  exercises: number;
  chapters: number;
  bytes: number;
}

export interface PackTheme {
  id: number;
  name: string;
}

export interface BackupInfo {
  name: string;
  bytes: number;
  /** Milliseconds since the Unix epoch. */
  modifiedAt: number;
}

interface LichessRow {
  id: number;
  fen: string;
  moves: string;
  rating: number;
  popularity: number;
  plays: number;
  themes: string[];
}

/** Serialized `wt_course::model::Course` (snake_case, as Rust produces it). */
interface RawCourseItem {
  name: string;
  fen: string;
  solution_uci: string[];
  solution_san: string[];
  comments: string[];
  preamble: string;
  check_plies: number[];
  ord: number;
}

interface RawChapter {
  name: string;
  kind: Chapter['kind'];
  level: 'easy' | 'intermediate' | 'advanced' | null;
  ord: number;
  items: RawCourseItem[];
}

interface RawCourse {
  name: string;
  source: string;
  chapters: RawChapter[];
}

/** True when running inside the Tauri shell rather than a plain browser. */
export const isTauri = typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;

/** Android file pickers only expose content URIs, so the app reads bytes instead. */
export const isAndroid =
  typeof navigator !== 'undefined' && /android/i.test(navigator.userAgent);

/** Base64 encode a picked file for transfer over the IPC bridge. */
async function base64(file: File): Promise<string> {
  const bytes = new Uint8Array(await file.arrayBuffer());
  let binary = '';
  const chunk = 0x8000;
  for (let offset = 0; offset < bytes.length; offset += chunk) {
    binary += String.fromCharCode(...bytes.subarray(offset, offset + chunk));
  }
  return btoa(binary);
}

async function call<T>(command: string, args?: Record<string, unknown>): Promise<T> {
  const { invoke } = await import('@tauri-apps/api/core');
  return invoke<T>(command, args);
}

export async function listPacks(): Promise<PackSummary[]> {
  if (!isTauri) return [];
  return call<PackSummary[]>('list_packs');
}

/** Bind the loopback listener used by the Google sign-in redirect. */
export async function oauthBegin(): Promise<number> {
  return call<number>('oauth_begin');
}

/** Wait for the browser redirect and return its path plus query string. */
export async function oauthWait(): Promise<string> {
  return call<string>('oauth_wait');
}

/** Stop waiting for the browser redirect. */
export async function oauthCancel(): Promise<void> {
  return call<void>('oauth_cancel');
}

/** Theme names available in a pack, for the themed-drill picker. */
export async function packThemes(path: string): Promise<PackTheme[]> {
  if (!isTauri) return [];
  return call<PackTheme[]>('pack_themes', { path });
}

export async function importPack(source: string): Promise<PackSummary> {
  return call<PackSummary>('import_pack', { source });
}

/** No path available (Android pickers return content URIs): send the bytes. */
export async function importPackFile(file: File): Promise<PackSummary> {
  return call<PackSummary>('import_pack_base64', { name: file.name, data: await base64(file) });
}

export async function deletePack(path: string): Promise<void> {
  return call<void>('delete_pack', { path });
}

export async function samplePack(
  path: string,
  options: { themes?: string[]; minRating?: number; maxRating?: number; exclude?: number[]; limit?: number } = {},
): Promise<Puzzle[]> {
  const rows = await call<LichessRow[]>('sample_pack', {
    path,
    themes: options.themes ?? [],
    minRating: options.minRating ?? 0,
    maxRating: options.maxRating ?? 4000,
    exclude: options.exclude ?? [],
    limit: options.limit ?? 20,
  });
  return rows.map(fromLichess);
}

export async function puzzlesById(path: string, ids: number[]): Promise<Puzzle[]> {
  if (!isTauri || ids.length === 0) return [];
  const rows = await call<LichessRow[]>('puzzles_by_id', { path, ids });
  return rows.map(fromLichess);
}

function fromLichess(row: LichessRow): Puzzle {
  const [setup, ...solution] = row.moves.split(/\s+/);
  return {
    id: `lichess:${row.id}`,
    fen: row.fen,
    setup,
    solution,
    rating: row.rating,
    themes: row.themes,
    source: 'lichess',
  };
}

export async function listCourses(): Promise<CourseSummary[]> {
  if (!isTauri) return [];
  return call<CourseSummary[]>('list_courses');
}

export async function importCourse(pgn: string, name?: string): Promise<CourseSummary> {
  return call<CourseSummary>('import_course', { pgn, name });
}

/** No path available (Android pickers return content URIs): send the bytes. */
export async function importCourseFile(file: File): Promise<CourseSummary> {
  return call<CourseSummary>('import_course_base64', { name: file.name, data: await base64(file) });
}

/** Download a shared PGN in Rust, where the webview's CORS rules do not apply. */
export async function importCourseUrl(url: string, name?: string): Promise<CourseSummary> {
  return call<CourseSummary>('import_course_url', { url, name });
}

/** A locally installed course plus its modification time, for private cloud sync. */
export interface SyncCourseRecord {
  course: RawCourse;
  modifiedAt: number;
}

/** Every installed course as serialized data, so another device can recreate it. */
export async function exportCourses(): Promise<SyncCourseRecord[]> {
  if (!isTauri) return [];
  return call<SyncCourseRecord[]>('export_courses');
}

/** Install courses from the private cloud row; returns how many files were written. */
export async function importCourses(courses: SyncCourseRecord[]): Promise<number> {
  if (!isTauri || courses.length === 0) return 0;
  return call<number>('import_courses', { courses });
}

export async function openCourse(path: string): Promise<Course> {
  const raw = await call<RawCourse>(`open_course`, { path });
  return {
    id: path,
    name: raw.name,
    source: raw.source,
    chapters: raw.chapters.map((chapter) => ({
      name: chapter.name,
      kind: chapter.kind,
      level: chapter.level ?? undefined,
      items: chapter.items.map((item) => ({
        id: `book:${slug(raw.name)}:${slug(chapter.name)}:${item.ord}`,
        fen: item.fen,
        solution: item.solution_uci,
        solutionSan: item.solution_san,
        themes: [],
        source: 'book' as const,
        name: item.name,
        chapter: chapter.name,
        level: chapter.level ?? undefined,
        comments: item.comments,
        preamble: item.preamble,
      })),
    })),
  };
}

export async function deleteCourse(path: string): Promise<void> {
  return call<void>('delete_course', { path });
}

/** Store a progress snapshot in the app data directory; the newest ten are kept. */
export async function backupWrite(data: string): Promise<BackupInfo> {
  return call<BackupInfo>('backup_write', { data });
}

export async function backupList(): Promise<BackupInfo[]> {
  if (!isTauri) return [];
  return call<BackupInfo[]>('backup_list');
}

export async function backupRead(name: string): Promise<string> {
  return call<string>('backup_read', { name });
}

export async function backupDelete(name: string): Promise<void> {
  return call<void>('backup_delete', { name });
}

/** Pseudo-course made from the built-in CC0 sample, so the app works in a browser. */
export function sampleCourse(puzzles: Puzzle[]): Course {
  return {
    id: 'sample',
    name: 'Sample pack',
    source: 'Lichess puzzle database (CC0)',
    chapters: [
      {
        name: 'Mixed motifs',
        kind: 'exercises',
        level: 'intermediate',
        items: puzzles.map((p) => ({ ...p, source: 'book', chapter: 'Mixed motifs' })),
      } satisfies Chapter,
    ],
  };
}

/** Native file picker; resolves null when the dialog plugin is unavailable. */
export async function pickFile(kind: 'pack' | 'course' | 'pgn'): Promise<string | null> {
  if (!isTauri) return null;
  try {
    const { open } = await import('@tauri-apps/plugin-dialog');
    const filters =
      kind === 'pack'
        ? [{ name: 'Puzzle pack', extensions: ['wpack', 'db', 'db3', 'sqlite'] }]
        : kind === 'course'
          ? [{ name: 'Course', extensions: ['wcourse'] }]
          : [{ name: 'PGN', extensions: ['pgn'] }];
    const selected = await open({ multiple: false, directory: false, filters });
    return typeof selected === 'string' ? selected : null;
  } catch {
    return null;
  }
}

export function slug(value: string): string {
  return value
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, '-')
    .replace(/^-|-$/g, '');
}

export function formatBytes(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  const units = ['KB', 'MB', 'GB'];
  let value = bytes / 1024;
  let unit = 0;
  while (value >= 1024 && unit < units.length - 1) {
    value /= 1024;
    unit += 1;
  }
  return `${value.toFixed(1)} ${units[unit]}`;
}

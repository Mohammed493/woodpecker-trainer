<script lang="ts">
  import { app } from '../stores.svelte';
  import { openCourse, slug, type CourseSummary } from '../backend';
  import { formatDuration } from '../format';
  import { courseToPgn } from '../pgn';
  import CycleHistory from '../CycleHistory.svelte';
  import type { Chapter, Course, CycleRecord } from '../types';

  let course = $state<Course | null>(null);
  let loading = $state(false);
  let error = $state<string | null>(null);
  /** Chapter whose cycle history is open, by chapter name. */
  let expanded = $state<string | null>(null);

  const summaries = $derived(app.courses);

  async function open(summary: CourseSummary): Promise<void> {
    loading = true;
    error = null;
    try {
      course = await openCourse(summary.path);
      if (course.chapters.every((c) => c.kind === 'text')) {
        error = 'That course has no trainable positions.';
      }
    } catch (e) {
      error = String(e);
    } finally {
      loading = false;
    }
  }

  function close(): void {
    course = null;
    error = null;
    expanded = null;
  }

  function trainable(chapter: Chapter): boolean {
    return chapter.kind === 'exercises' && chapter.items.length > 0;
  }

  /** Stable key shared with the item ids, so cycle history survives reimports. */
  function setKeyOf(chapter: Chapter): string {
    const first = chapter.items[0]?.id;
    if (first) return first.slice(0, first.lastIndexOf(':'));
    return `book:${slug(course?.name ?? '')}:${slug(chapter.name)}`;
  }

  function historyOf(chapter: Chapter): CycleRecord[] {
    return app.cyclesFor(setKeyOf(chapter));
  }

  function nextCycleNumber(chapter: Chapter): number {
    const last = app.lastCycle(setKeyOf(chapter));
    return (last?.number ?? 0) + 1;
  }

  function targetOf(chapter: Chapter): number {
    return app.cycleTarget(setKeyOf(chapter), chapter.items.length);
  }

  function startChapter(chapter: Chapter): void {
    if (!course || !trainable(chapter)) return;
    app.startCycle(course.name, chapter.name, chapter.items, setKeyOf(chapter));
  }

  function progressFor(chapter: Chapter): string {
    const done = chapter.items.filter((item) => app.outcomeFor(item.id) === 'solved').length;
    return `${done}/${chapter.items.length}`;
  }

  function levelLabel(level?: string): string {
    return level ? level.charAt(0).toUpperCase() + level.slice(1) : 'Mixed';
  }

  function lastLabel(chapter: Chapter): string {
    const last = app.lastCycle(setKeyOf(chapter));
    if (!last) return `${formatDuration(12_000 * chapter.items.length)} first-cycle target`;
    const diff = last.ms - last.targetMs;
    const size =
      Math.abs(diff) >= 60_000 ? formatDuration(Math.abs(diff)) : `${Math.max(1, Math.round(Math.abs(diff) / 1000))}s`;
    const verdict = diff <= 0 ? `${size} under target` : `${size} over target`;
    return `last ${formatDuration(last.ms)} · ${verdict}`;
  }

  function toggleHistory(chapter: Chapter): void {
    expanded = expanded === chapter.name ? null : chapter.name;
  }

  /**
   * Rebuild the course as one PGN so it can be shared; the chapter and exercise
   * names survive as White/Black tags, so it imports back into the same shape.
   */
  function exportPgn(): void {
    if (!course) return;
    const pgn = courseToPgn(course);
    const blob = new Blob([pgn], { type: 'application/x-chess-pgn' });
    const url = URL.createObjectURL(blob);
    const link = document.createElement('a');
    link.href = url;
    link.download = `${slug(course.name) || 'course'}.pgn`;
    link.click();
    URL.revokeObjectURL(url);
    app.notify(`Exported ${course.name}`);
  }
</script>

<section class="stack">
  <header class="spread">
    <div>
      <h1 class="screen-title">{course ? course.name : 'Courses'}</h1>
      <p class="screen-sub">
        {#if course}
          {course.chapters.reduce((n, c) => n + c.items.length, 0)} positions ·
          {course.source}
        {:else}
          Book positions, in order, cycle after cycle.
        {/if}
      </p>
    </div>
    {#if course}
      <div class="row">
        <button class="btn" onclick={exportPgn}>Export PGN</button>
        <button class="btn ghost" onclick={close}>All courses</button>
      </div>
    {/if}
  </header>

  {#if error}
    <p class="error">{error}</p>
  {/if}

  {#if course}
    <div class="chapters">
      {#each course.chapters as chapter (chapter.name)}
        {@const history = historyOf(chapter)}
        {@const paused = app.parkedForSet(setKeyOf(chapter))}
        <div class="chapter-block">
          <div class="chapter" class:pending={!trainable(chapter)}>
            <div class="info">
              <div class="row">
                <strong>{chapter.name}</strong>
                {#if chapter.level}<span class="tag">{levelLabel(chapter.level)}</span>{/if}
                {#if paused}<span class="tag paused">Paused</span>{/if}
                {#if chapter.kind === 'exercises' && chapter.items.length > 0}
                  <span class="tag">
                    {#if history.length > 0}
                      last {history[history.length - 1].solved}/{chapter.items.length}
                    {:else}
                      {progressFor(chapter)} solved
                    {/if}
                  </span>
                {/if}
              </div>
              <p class="muted small">
                {#if trainable(chapter)}
                  {chapter.items.length} exercises · cycle {nextCycleNumber(chapter)} · target
                  {formatDuration(targetOf(chapter))}
                {:else if chapter.kind === 'examples'}
                  Examples only
                {:else}
                  Text chapter, nothing to solve
                {/if}
              </p>
              {#if trainable(chapter) && history.length > 0}
                <p class="small last">{lastLabel(chapter)}</p>
              {/if}
            </div>
            <div class="actions">
              {#if history.length > 0}
                <button
                  class="btn ghost"
                  aria-expanded={expanded === chapter.name}
                  onclick={() => toggleHistory(chapter)}
                >
                  History {history.length}
                </button>
              {/if}
              {#if trainable(chapter)}
                {#if paused}
                  <button class="btn primary" onclick={() => app.resumeParked(paused.id)}>
                    Resume cycle {paused.cycle ?? nextCycleNumber(chapter)}
                  </button>
                {:else}
                  <button class="btn primary" onclick={() => startChapter(chapter)}>
                    Start cycle {nextCycleNumber(chapter)}
                  </button>
                {/if}
              {/if}
            </div>
          </div>

          {#if expanded === chapter.name && history.length > 0}
            <CycleHistory {history} />
          {/if}
        </div>
      {/each}
    </div>
  {:else if loading}
    <div class="empty">Opening course…</div>
  {:else if summaries.length > 0}
    <div class="chapters">
      {#each summaries as summary (summary.path)}
        <button class="chapter as-button" onclick={() => open(summary)}>
          <div>
            <strong>{summary.name}</strong>
            <p class="muted small">
              {summary.exercises.toLocaleString()} exercises · {summary.chapters} chapters
            </p>
          </div>
          <span class="tag">Open</span>
        </button>
      {/each}
    </div>
  {:else}
    <div class="card hero">
      <div>
        <span class="tag">no courses installed</span>
        <h2>The Woodpecker Method</h2>
        <p class="muted">
          Import your own PGN to build cycles, or import a prepared <code>.wcourse</code> file from
          Settings.
        </p>
      </div>
    </div>

    <div class="card">
      <h2 class="section">How import works</h2>
      <ol class="steps">
        <li>Open Settings → Data and pick the book PGN.</li>
        <li>The importer keeps the mainline, comments and chapter structure locally.</li>
        <li>Pick a chapter here and start cycle 1 against the 12 s/position target.</li>
      </ol>
      <p class="muted small">
        Nothing from the book is bundled. If you sign in, imported courses, progress and
        unfinished sessions sync through your private account row; signed out, they stay on
        this device.
      </p>
    </div>
  {/if}
</section>

<style>
  .chapters {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .chapter-block {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .chapter {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 16px;
    padding: 14px 16px;
    background: var(--panel);
    border: 1px solid var(--line);
    border-radius: var(--radius);
  }

  .chapter.pending {
    opacity: 0.7;
  }

  .paused {
    border-color: color-mix(in srgb, var(--accent) 55%, var(--line));
    color: var(--accent);
  }

  .info {
    min-width: 0;
  }

  .actions {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-shrink: 0;
  }

  .last {
    margin-top: 4px;
    color: var(--text);
    opacity: 0.8;
  }

  .chapter.as-button {
    text-align: left;
    color: var(--text);
    cursor: pointer;
    width: 100%;
  }

  .chapter.as-button:hover {
    background: var(--panel-2);
  }

  .small {
    font-size: 12px;
    margin: 4px 0 0;
  }

  @media (max-width: 700px) {
    .chapter {
      flex-direction: column;
      align-items: stretch;
    }

    .actions {
      justify-content: flex-end;
    }
  }

  .section {
    margin: 0 0 8px;
    font-size: 16px;
  }

  .steps {
    margin: 0;
    padding-left: 20px;
    display: flex;
    flex-direction: column;
    gap: 8px;
    font-size: 14px;
  }

  .error {
    margin: 0;
    padding: 10px 12px;
    border-radius: 8px;
    background: color-mix(in srgb, var(--bad) 14%, transparent);
    color: var(--bad);
    font-size: 14px;
  }

  code {
    background: var(--bg-2);
    padding: 1px 5px;
    border-radius: 4px;
    font-size: 12px;
  }
</style>

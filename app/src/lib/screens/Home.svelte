<script lang="ts">
  import { app } from '../stores.svelte';
  import { SAMPLE_PUZZLES } from '../sample';
  import { openCourse, puzzlesById } from '../backend';
  import { formatDuration, shuffle } from '../format';
  import Icon from '../Icon.svelte';
  import type { Puzzle } from '../types';

  const continueSession = $derived(app.session);
  const recent = $derived(app.history.slice(0, 5));
  let busy = $state(false);

  async function quickStart(count: number, label = 'Quick start'): Promise<void> {
    if (busy) return;
    busy = true;
    const fromPack = await app.sampleFromLibrary(count);
    busy = false;
    const items: Puzzle[] = fromPack ?? shuffle(SAMPLE_PUZZLES).slice(0, count);
    const title = fromPack && app.packs[0] ? `${app.packs[0].name} · ${count}` : label;
    app.startSession(items, 'pack', title);
  }

  async function reviewSession(count: number): Promise<void> {
    if (busy) return;
    busy = true;
    try {
      const due = Object.entries(app.progress)
        .filter(([, p]) => p.dueAt !== null && p.dueAt <= Date.now())
        .sort((a, b) => (a[1].dueAt ?? 0) - (b[1].dueAt ?? 0))
        .map(([id]) => id);

      const byId = new Map<string, Puzzle>(SAMPLE_PUZZLES.map((p) => [p.id, p]));

      // Lichess puzzles from the largest installed pack.
      const packDue: number[] = [];
      for (const id of due) {
        if (!byId.has(id) && id.startsWith('lichess:')) {
          packDue.push(Number(id.slice('lichess:'.length)));
        }
      }
      if (packDue.length > 0 && app.packs[0]) {
        try {
          for (const puzzle of await puzzlesById(app.packs[0].path, packDue)) {
            byId.set(puzzle.id, puzzle);
          }
        } catch {
          // Pack removed or replaced: skip those.
        }
      }

      // Book positions live inside .wcourse files; open them only when needed.
      if (due.some((id) => id.startsWith('book:') && !byId.has(id))) {
        for (const summary of app.courses) {
          try {
            const course = await openCourse(summary.path);
            for (const chapter of course.chapters) {
              for (const item of chapter.items) byId.set(item.id, item);
            }
          } catch {
            // Skip a course that moved.
          }
        }
      }

      let items = due
        .map((id) => byId.get(id))
        .filter((puzzle): puzzle is Puzzle => puzzle !== undefined);

      if (items.length === 0) {
        const fromPack = await app.sampleFromLibrary(count);
        items = fromPack ?? shuffle(SAMPLE_PUZZLES).slice(0, count);
      }

      app.startSession(items.slice(0, count), 'review', 'Spaced review');
    } finally {
      busy = false;
    }
  }

  function resume(): void {
    app.resume();
  }

  function abandon(): void {
    app.abandon();
  }
</script>

<section class="stack">
  <header>
    <h1 class="screen-title">Home</h1>
    <p class="screen-sub">Solve tactically, then solve faster.</p>
  </header>

  {#if continueSession}
    <div class="card continue">
      <div>
        <span class="tag">Continue</span>
        <h2 class="continue-title">{continueSession.label}</h2>
        <p class="muted">
          Position {Math.min(continueSession.index + 1, continueSession.items.length)} of
          {continueSession.items.length} · {continueSession.results.length} solved attempts
        </p>
      </div>
      <div class="row">
        <button class="btn primary" onclick={resume}>Resume</button>
        <button class="btn ghost" onclick={abandon}>Discard</button>
      </div>
    </div>
  {/if}

  <div class="grid-cards">
    <button class="action" onclick={() => quickStart(10, 'Ten puzzles')}>
      <Icon name="play" size={20} />
      <strong>Train 10</strong>
      <span class="muted">
        {app.packs[0] ? `A quick set from ${app.packs[0].name}` : 'A quick set from the sample pack'}
      </span>
    </button>
    <button class="action" onclick={() => reviewSession(10)}>
      <Icon name="check" size={20} />
      <strong>Due review</strong>
      <span class="muted">{app.dueCount} position{app.dueCount === 1 ? '' : 's'} due today</span>
    </button>
    <button class="action" onclick={() => quickStart(5, 'Speed round')}>
      <Icon name="chart" size={20} />
      <strong>Speed round</strong>
      <span class="muted">Five positions, timer on</span>
    </button>
  </div>

  <div class="metrics">
    <div class="metric">
      <span class="value">{app.solvedTotal}</span>
      <span class="label">Solved</span>
    </div>
    <div class="metric">
      <span class="value">{app.accuracy}%</span>
      <span class="label">Accuracy</span>
    </div>
    <div class="metric">
      <span class="value">{app.currentStreak}</span>
      <span class="label">Day streak</span>
    </div>
    <div class="metric">
      <span class="value">{app.dueCount}</span>
      <span class="label">Due</span>
    </div>
  </div>

  <div class="card">
    <div class="spread">
      <h2 class="section">Recent sessions</h2>
    </div>
    {#if recent.length === 0}
      <p class="muted">No sessions yet. Ten puzzles is a good start.</p>
    {:else}
      <ul class="recent">
        {#each recent as entry}
          <li>
            <div>
              <strong>{entry.label}</strong>
              <span class="muted"> · {new Date(entry.at).toLocaleDateString()}</span>
            </div>
            <div class="score">
              <span>{entry.solved}/{entry.total}</span>
              <span class="muted">{formatDuration(entry.ms)}</span>
            </div>
          </li>
        {/each}
      </ul>
    {/if}
  </div>

  <div class="card data">
    <div>
      <h2 class="section">Data</h2>
      {#if app.packs.length > 0}
        <p class="muted">
          Training from <strong>{app.packs[0].name}</strong> · {app.packs[0].puzzles.toLocaleString()}
          puzzles. {app.courses.length} course{app.courses.length === 1 ? '' : 's'} installed.
        </p>
      {:else}
        <p class="muted">
          Running on the built-in CC0 sample of 10 Lichess puzzles. Build a pack with
          <code>wt pack build</code> and import it from Settings.
        </p>
      {/if}
    </div>
    <span class="tag">
      {app.packs.length > 0 ? `${app.packs.length} pack${app.packs.length === 1 ? '' : 's'}` : 'sample pack · 10'}
    </span>
  </div>
</section>

<style>
  .continue {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 18px;
    flex-wrap: wrap;
  }

  .continue-title {
    margin: 8px 0 4px;
    font-size: 20px;
  }

  .action {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 6px;
    text-align: left;
    padding: 18px;
    border-radius: var(--radius);
    border: 1px solid var(--line);
    background: var(--panel);
    color: var(--text);
    cursor: pointer;
  }

  .action:hover {
    border-color: color-mix(in srgb, var(--accent) 45%, var(--line));
    background: var(--panel-2);
  }

  .action :global(svg) {
    color: var(--accent);
  }

  .metrics {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(120px, 1fr));
    gap: 10px;
  }

  .section {
    margin: 0 0 8px;
    font-size: 16px;
  }

  .recent {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
  }

  .recent li {
    display: flex;
    justify-content: space-between;
    gap: 12px;
    padding: 10px 0;
    border-bottom: 1px solid var(--line);
    font-size: 14px;
  }

  .recent li:last-child {
    border-bottom: 0;
  }

  .score {
    display: flex;
    gap: 12px;
    font-variant-numeric: tabular-nums;
  }

  .data {
    display: flex;
    justify-content: space-between;
    gap: 16px;
    align-items: center;
    flex-wrap: wrap;
  }

  code {
    background: var(--bg-2);
    padding: 1px 5px;
    border-radius: 4px;
    font-size: 12px;
  }
</style>

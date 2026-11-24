<script lang="ts">
  import { app } from '../stores.svelte';
  import { puzzlesById } from '../backend';
  import { dayKey, formatDuration } from '../format';

  const days = $derived.by(() => {
    const out: { key: string; label: string; active: boolean }[] = [];
    const today = new Date();
    for (let i = 27; i >= 0; i -= 1) {
      const date = new Date(today);
      date.setDate(today.getDate() - i);
      const key = dayKey(date);
      out.push({
        key,
        label: date.toLocaleDateString(undefined, { month: 'short', day: 'numeric' }),
        active: app.streakDays.includes(key),
      });
    }
    return out;
  });

  const results = $derived(
    Object.entries(app.progress)
      .map(([id, p]) => ({ id, ...p, rate: p.attempts ? p.solved / p.attempts : 0 }))
      .sort((a, b) => a.rate - b.rate),
  );

  const slowest = $derived(
    [...results].sort((a, b) => (b.lastMs ?? 0) - (a.lastMs ?? 0)).slice(0, 8),
  );

  /** Compact label for a progress id; the full id stays in the tooltip. */
  function shortId(id: string): string {
    if (id.startsWith('lichess:')) return `#${id.slice('lichess:'.length)}`;
    if (id.startsWith('book:')) {
      const parts = id.split(':');
      const ord = Number(parts[parts.length - 1]);
      return Number.isFinite(ord) ? `Book #${ord + 1}` : 'Book';
    }
    return id;
  }

  interface MotifRow {
    theme: string;
    attempts: number;
    solved: number;
    positions: number;
  }

  let motifs = $state<MotifRow[]>([]);
  let motifsLoading = $state(false);
  /** Theme tags are stable per Lichess id, so fetch each position only once. */
  const themeCache = new Map<number, string[]>();

  // Theme tags live in the pack, so look up solved Lichess positions and aggregate.
  $effect(() => {
    const pack = app.packs[0];
    const progress = app.progress;
    // Touch each entry so a new attempt re-runs the aggregation.
    let stamp = 0;
    for (const value of Object.values(progress)) stamp += value.attempts + value.solved;
    void stamp;

    const ids = Object.keys(progress)
      .filter((id) => id.startsWith('lichess:'))
      .map((id) => Number(id.slice('lichess:'.length)))
      .filter((id) => Number.isFinite(id));

    if (!pack || ids.length === 0) {
      motifs = [];
      motifsLoading = false;
      return;
    }

    let cancelled = false;
    motifsLoading = true;
    void (async () => {
      const missing = ids.filter((id) => !themeCache.has(id));
      for (let offset = 0; offset < missing.length; offset += 500) {
        const chunk = missing.slice(offset, offset + 500);
        try {
          for (const puzzle of await puzzlesById(pack.path, chunk)) {
            themeCache.set(Number(puzzle.id.slice('lichess:'.length)), puzzle.themes ?? []);
          }
        } catch {
          // Pack removed or replaced: leave those positions untagged.
        }
      }
      if (cancelled) return;

      const aggregate = new Map<string, MotifRow>();
      for (const id of ids) {
        const list = themeCache.get(id);
        const row = progress[`lichess:${id}`];
        if (!list || !row) continue;
        for (const theme of list) {
          const entry = aggregate.get(theme) ?? { theme, attempts: 0, solved: 0, positions: 0 };
          entry.attempts += row.attempts;
          entry.solved += row.solved;
          entry.positions += 1;
          aggregate.set(theme, entry);
        }
      }

      motifs = [...aggregate.values()]
        .sort((a, b) => b.attempts - a.attempts || a.theme.localeCompare(b.theme))
        .slice(0, 12);
      motifsLoading = false;
    })();

    return () => {
      cancelled = true;
    };
  });
</script>

<section class="stack">
  <header>
    <h1 class="screen-title">Stats</h1>
    <p class="screen-sub">Everything is stored on this device.</p>
  </header>

  <div class="metrics">
    <div class="metric">
      <span class="value">{app.solvedTotal}</span>
      <span class="label">Solved</span>
    </div>
    <div class="metric">
      <span class="value">{app.attemptTotal}</span>
      <span class="label">Attempts</span>
    </div>
    <div class="metric">
      <span class="value">{app.accuracy}%</span>
      <span class="label">Accuracy</span>
    </div>
    <div class="metric">
      <span class="value">{app.currentStreak}</span>
      <span class="label">Streak</span>
    </div>
  </div>

  <div class="card">
    <h2 class="section">Last 28 days</h2>
    <div class="heat" role="img" aria-label="Training activity over the last 28 days">
      {#each days as day}
        <span class="cell" class:active={day.active} title={day.label}></span>
      {/each}
    </div>
  </div>

  <div class="card">
    <h2 class="section">Weakest positions</h2>
    {#if results.length === 0}
      <p class="muted">Solve a few puzzles and the leeches will show up here.</p>
    {:else}
      <ul class="rows">
        {#each results.slice(0, 8) as row}
          <li>
            <span class="mono" title={row.id}>{shortId(row.id)}</span>
            <span class="bar"><span style={`width:${Math.round(row.rate * 100)}%`}></span></span>
            <span class="muted">{row.solved}/{row.attempts}</span>
          </li>
        {/each}
      </ul>
    {/if}
  </div>

  <div class="card">
    <h2 class="section">Slowest recent solves</h2>
    {#if slowest.length === 0}
      <p class="muted">No timed attempts yet.</p>
    {:else}
      <ul class="rows">
        {#each slowest as row}
          <li>
            <span class="mono" title={row.id}>{shortId(row.id)}</span>
            <span class="muted">{row.lastMs ? `${(row.lastMs / 1000).toFixed(1)}s` : '—'}</span>
          </li>
        {/each}
      </ul>
    {/if}
  </div>

  <div class="card">
    <div class="spread">
      <h2 class="section">Motifs</h2>
      <span class="tag">Lichess pack</span>
    </div>
    {#if motifsLoading && motifs.length === 0}
      <p class="muted">Reading motif tags…</p>
    {:else if motifs.length === 0}
      <p class="muted">
        Solve Lichess positions from an installed pack to see accuracy by motif.
      </p>
    {:else}
      <ul class="rows">
        {#each motifs as row}
          <li>
            <span class="theme">{row.theme}</span>
            <span class="bar">
              <span style={`width:${Math.round((row.solved / row.attempts) * 100)}%`}></span>
            </span>
            <span class="muted">
              {Math.round((row.solved / row.attempts) * 100)}% · {row.solved}/{row.attempts}
            </span>
          </li>
        {/each}
      </ul>
    {/if}
  </div>

  <div class="card">
    <h2 class="section">Sessions</h2>
    {#if app.history.length === 0}
      <p class="muted">No finished sessions yet.</p>
    {:else}
      <ul class="rows">
        {#each app.history.slice(0, 12) as entry}
          <li>
            <span class="mono">{new Date(entry.at).toLocaleDateString()}</span>
            <span>{entry.label}</span>
            <span class="muted">{entry.solved}/{entry.total}</span>
            <span class="muted">{formatDuration(entry.ms)}</span>
          </li>
        {/each}
      </ul>
    {/if}
  </div>
</section>

<style>
  .metrics {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(120px, 1fr));
    gap: 10px;
  }

  .section {
    margin: 0 0 10px;
    font-size: 16px;
  }

  .heat {
    display: grid;
    grid-template-columns: repeat(14, 1fr);
    gap: 6px;
    max-width: 520px;
  }

  .cell {
    aspect-ratio: 1;
    border-radius: 4px;
    background: var(--panel-2);
    border: 1px solid var(--line);
  }

  .cell.active {
    background: color-mix(in srgb, var(--good) 60%, var(--panel-2));
    border-color: transparent;
  }

  .rows {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 6px;
    font-size: 14px;
  }

  .rows li {
    display: flex;
    align-items: center;
    gap: 10px;
  }

  .mono {
    font-variant-numeric: tabular-nums;
    min-width: 84px;
    color: var(--muted);
    overflow-wrap: anywhere;
  }

  .theme {
    min-width: 110px;
    font-size: 13px;
    text-transform: capitalize;
  }

  .bar {
    flex: 1;
    height: 8px;
    background: var(--panel-2);
    border-radius: 999px;
    overflow: hidden;
  }

  .bar span {
    display: block;
    height: 100%;
    background: var(--accent);
  }
</style>

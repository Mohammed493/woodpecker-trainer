<script lang="ts">
  import { onMount } from 'svelte';
  import { app } from '../stores.svelte';
  import { auth } from '../auth.svelte';
  import { backups } from '../backups.svelte';
  import { formatDuration, formatMs, median, percent, shuffle } from '../format';
  import type { Puzzle } from '../types';

  onMount(() => {
    auth.scheduleSync();
    // Keep at most one extra snapshot per hour while training.
    void backups.afterSession();
  });

  const summary = $derived(app.summary);
  const cycle = $derived(summary?.cycle);

  const solved = $derived(summary ? summary.results.filter((r) => r.outcome === 'solved') : []);
  const totalTime = $derived(summary ? summary.results.reduce((sum, r) => sum + r.ms, 0) : 0);
  /** Positions solved on the first attempt with no hints and no retry. */
  const firstTry = $derived.by(() => {
    if (!summary) return 0;
    const first = new Map<string, (typeof summary.results)[number]>();
    for (const result of summary.results) if (!first.has(result.puzzleId)) first.set(result.puzzleId, result);
    return [...first.values()].filter((r) => r.outcome === 'solved' && r.hints === 0 && r.retries === 0)
      .length;
  });
  /** Exactly one outcome per position: the last attempt decides. */
  const uniqueSolved = $derived.by(() => {
    if (!summary) return 0;
    const final = new Map<string, string>();
    for (const result of summary.results) final.set(result.puzzleId, result.outcome);
    return [...final.values()].filter((outcome) => outcome === 'solved').length;
  });
  const uniqueTotal = $derived.by(() => {
    if (!summary) return 0;
    return new Set(summary.results.map((r) => r.puzzleId)).size;
  });
  const deltaText = $derived.by(() => {
    if (!cycle) return '';
    const diff = cycle.ms - cycle.targetMs;
    const size = Math.abs(diff);
    const text = size >= 60_000 ? formatDuration(size) : `${Math.max(1, Math.round(size / 1000))}s`;
    if (diff === 0) return 'on target';
    return diff < 0 ? `${text} under target` : `${text} over target`;
  });

  function puzzleOf(id: string): Puzzle | undefined {
    return summary?.items.find((p) => p.id === id);
  }

  function again(): void {
    if (!summary) return;
    const missed = summary.results
      .filter((r) => r.outcome !== 'solved')
      .map((r) => puzzleOf(r.puzzleId))
      .filter((p): p is Puzzle => Boolean(p));
    if (missed.length > 0) {
      app.startSession(shuffle(missed), 'review', 'Mistakes');
    } else {
      app.startSession(shuffle(summary.items), summary.kind, `${summary.label} · repeat`);
    }
  }

  /** Next Woodpecker pass: same order, new target. */
  function nextCycle(): void {
    if (!summary) return;
    if (!cycle) {
      app.startSession(
        summary.items,
        summary.kind,
        summary.label,
        summary.kind === 'course' ? summary.items.length * 12_000 : undefined,
      );
      return;
    }
    app.startSession(summary.items, 'course', summary.label, cycle.nextTargetMs, {
      setKey: cycle.setKey,
      cycle: cycle.number + 1,
      course: cycle.course,
      chapter: cycle.chapter,
    });
  }
</script>

{#if !summary}
  <div class="empty">
    <div class="stack">
      <h1 class="screen-title">No session yet</h1>
      <button class="btn primary" onclick={() => (app.route = 'home')}>Start training</button>
    </div>
  </div>
{:else}
  <section class="stack">
    <header>
      <h1 class="screen-title">{cycle ? `Cycle ${cycle.number} complete` : 'Summary'}</h1>
      <p class="screen-sub">{summary.label}</p>
    </header>

    {#if cycle}
      <div class="cycle-banner" class:good={cycle.ms <= cycle.targetMs} class:bad={cycle.ms > cycle.targetMs}>
        <strong>
          {cycle.ms <= cycle.targetMs ? 'Target met' : 'Target missed'}
        </strong>
        <span>{formatDuration(cycle.ms)} of {formatDuration(cycle.targetMs)} · {deltaText}</span>
      </div>
    {/if}

    <div class="metrics">
      <div class="metric">
        <span class="value">{uniqueSolved} / {summary.items.length}</span>
        <span class="label">Solved</span>
      </div>
      <div class="metric">
        <span class="value">{percent(uniqueTotal ? firstTry / uniqueTotal : 0)}</span>
        <span class="label">First try</span>
      </div>
      <div class="metric">
        <span class="value">{formatMs(median(solved.map((r) => r.ms)))}</span>
        <span class="label">Median time</span>
      </div>
      <div class="metric">
        <span class="value">{formatDuration(totalTime)}</span>
        <span class="label">Total</span>
      </div>
      {#if cycle}
        <div class="metric">
          <span class="value">{formatDuration(cycle.targetMs)}</span>
          <span class="label">Target</span>
        </div>
        <div class="metric">
          <span class="value" class:good={cycle.ms <= cycle.targetMs} class:bad={cycle.ms > cycle.targetMs}>
            {cycle.ms <= cycle.targetMs ? '−' : '+'}{formatDuration(Math.abs(cycle.ms - cycle.targetMs))}
          </span>
          <span class="label">Vs target</span>
        </div>
      {/if}
    </div>

    <div class="card">
      <h2 class="section">Positions</h2>
      <ul class="rows">
        {#each summary.results as result, i}
          {@const puzzle = puzzleOf(result.puzzleId)}
          <li>
            <span class="idx">{i + 1}</span>
            <span class="name">
              {puzzle?.name ?? puzzle?.themes.slice(0, 2).join(' · ') ?? result.puzzleId}
              {#if puzzle?.rating}<span class="muted"> · {puzzle.rating}</span>{/if}
            </span>
            <span class="outcome" class:good={result.outcome === 'solved'} class:bad={result.outcome !== 'solved'}>
              {result.outcome === 'solved' ? 'solved' : 'missed'}
            </span>
            <span class="time">{formatMs(result.ms)}</span>
          </li>
        {/each}
      </ul>
    </div>

    <div class="row">
      <button class="btn primary" onclick={nextCycle}>
        {#if cycle}
          Start cycle {cycle.number + 1} · {formatDuration(cycle.nextTargetMs)}
        {:else}
          New cycle
        {/if}
      </button>
      <button class="btn" onclick={again}>
        {uniqueSolved === summary.items.length ? 'Repeat set' : 'Retry missed'}
      </button>
      <button class="btn ghost" onclick={() => (app.route = 'home')}>Home</button>
    </div>
  </section>
{/if}

<style>
  .metrics {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(140px, 1fr));
    gap: 10px;
  }

  .cycle-banner {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    gap: 12px;
    flex-wrap: wrap;
    padding: 12px 16px;
    border: 1px solid var(--line);
    border-radius: 10px;
    background: var(--panel);
    font-size: 14px;
  }

  .cycle-banner.good {
    border-color: color-mix(in srgb, var(--good) 45%, var(--line));
    background: color-mix(in srgb, var(--good) 10%, var(--panel));
  }

  .cycle-banner.bad {
    border-color: color-mix(in srgb, var(--bad) 45%, var(--line));
    background: color-mix(in srgb, var(--bad) 10%, var(--panel));
  }

  .section {
    margin: 0 0 8px;
    font-size: 16px;
  }

  .rows {
    list-style: none;
    padding: 0;
    margin: 0;
    display: flex;
    flex-direction: column;
  }

  .rows li {
    display: grid;
    grid-template-columns: 34px minmax(0, 1fr) auto auto;
    align-items: center;
    gap: 10px;
    padding: 9px 0;
    border-bottom: 1px solid var(--line);
    font-size: 14px;
  }

  .rows li:last-child {
    border-bottom: 0;
  }

  .idx {
    color: var(--muted);
    font-variant-numeric: tabular-nums;
  }

  .name {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .outcome {
    font-size: 12px;
    text-transform: uppercase;
    letter-spacing: 0.06em;
  }

  .good {
    color: var(--good);
  }

  .bad {
    color: var(--bad);
  }

  .time {
    font-variant-numeric: tabular-nums;
    color: var(--muted);
  }
</style>

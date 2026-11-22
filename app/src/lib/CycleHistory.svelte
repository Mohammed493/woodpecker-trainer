<script lang="ts">
  import { formatDuration } from './format';
  import type { CycleRecord } from './types';

  interface Props {
    history: CycleRecord[];
  }

  let { history }: Props = $props();

  /** Tallest bar in the chart: the slowest pass or the highest target. */
  const ceiling = $derived(Math.max(1, ...history.map((cycle) => Math.max(cycle.ms, cycle.targetMs))));
  const best = $derived(history.length > 0 ? Math.min(...history.map((cycle) => cycle.ms)) : 0);

  function barHeight(cycle: CycleRecord): number {
    return Math.max(6, Math.round((cycle.ms / ceiling) * 100));
  }

  function delta(cycle: CycleRecord): string {
    const diff = cycle.ms - cycle.targetMs;
    const size = Math.abs(diff);
    const text = size >= 60_000 ? formatDuration(size) : `${Math.max(1, Math.round(size / 1000))}s`;
    if (diff === 0) return 'on target';
    return diff < 0 ? `${text} under` : `${text} over`;
  }

  function shortDate(at: number): string {
    return new Date(at).toLocaleDateString(undefined, { month: 'short', day: 'numeric' });
  }
</script>

<div class="history">
  <div class="head">
    <span class="muted small">
      {history.length} cycle{history.length === 1 ? '' : 's'} · best {formatDuration(best)}
    </span>
    <span class="muted small">
      {history.filter((cycle) => cycle.ms <= cycle.targetMs).length} on target
    </span>
  </div>

  <div class="bars" role="img" aria-label="Cycle times compared with their targets">
    {#each history as cycle (cycle.number)}
      <div class="bar-slot" title={`Cycle ${cycle.number}: ${formatDuration(cycle.ms)} of ${formatDuration(cycle.targetMs)}`}>
        <span class="bar" class:met={cycle.ms <= cycle.targetMs} style={`height:${barHeight(cycle)}%`}></span>
        <span class="bar-label">{cycle.number}</span>
      </div>
    {/each}
  </div>

  <table>
    <thead>
      <tr>
        <th>Cycle</th>
        <th>Date</th>
        <th>Solved</th>
        <th>Time</th>
        <th>Target</th>
        <th>Result</th>
      </tr>
    </thead>
    <tbody>
      {#each history as cycle (cycle.number)}
        <tr>
          <td>{cycle.number}</td>
          <td>{shortDate(cycle.finishedAt)}</td>
          <td>{cycle.solved}/{cycle.items}</td>
          <td class="num">{formatDuration(cycle.ms)}</td>
          <td class="num muted">{formatDuration(cycle.targetMs)}</td>
          <td class:good={cycle.ms <= cycle.targetMs} class:bad={cycle.ms > cycle.targetMs}>
            {delta(cycle)}
          </td>
        </tr>
      {/each}
    </tbody>
  </table>
</div>

<style>
  .history {
    margin: 0 0 4px;
    padding: 12px 16px 14px;
    background: var(--bg-2);
    border: 1px solid var(--line);
    border-radius: var(--radius);
  }

  .head {
    display: flex;
    justify-content: space-between;
    gap: 12px;
    margin-bottom: 10px;
  }

  .small {
    font-size: 12px;
  }

  .bars {
    display: flex;
    align-items: flex-end;
    gap: 6px;
    height: 64px;
    margin-bottom: 12px;
    padding: 0 2px;
    border-bottom: 1px solid var(--line);
  }

  .bar-slot {
    flex: 1;
    max-width: 34px;
    height: 100%;
    display: flex;
    flex-direction: column;
    justify-content: flex-end;
    align-items: center;
    gap: 4px;
  }

  .bar {
    width: 100%;
    border-radius: 3px 3px 0 0;
    background: color-mix(in srgb, var(--bad) 60%, transparent);
  }

  .bar.met {
    background: color-mix(in srgb, var(--good) 65%, transparent);
  }

  .bar-label {
    font-size: 10px;
    color: var(--muted);
    font-variant-numeric: tabular-nums;
  }

  table {
    width: 100%;
    border-collapse: collapse;
    font-size: 13px;
  }

  th {
    text-align: left;
    font-weight: 500;
    color: var(--muted);
    font-size: 11px;
    text-transform: uppercase;
    letter-spacing: 0.06em;
    padding: 0 8px 6px 0;
  }

  td {
    padding: 6px 8px 6px 0;
    border-top: 1px solid var(--line);
  }

  .num {
    font-variant-numeric: tabular-nums;
  }

  .good {
    color: var(--good);
  }

  .bad {
    color: var(--bad);
  }
</style>

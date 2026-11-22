<script lang="ts">
  import { onMount } from 'svelte';
  import { Chessground } from 'chessground';
  import type { Api } from 'chessground/api';
  import type { Dests, Key } from 'chessground/types';
  import type { DrawShape } from 'chessground/draw';
  import 'chessground/assets/chessground.base.css';
  import 'chessground/assets/chessground.brown.css';
  import 'chessground/assets/chessground.cburnett.css';

  interface Props {
    fen: string;
    orientation?: 'white' | 'black';
    dests?: Map<string, string[]>;
    lastMove?: [string, string] | null;
    check?: 'white' | 'black' | null;
    /** Colour allowed to move; null makes the board read-only. */
    color?: 'white' | 'black' | null;
    animationMs?: number;
    coordinates?: boolean;
    refresh?: number;
    shapes?: { orig: string; brush?: string }[];
    onmove?: (from: string, to: string) => void;
  }

  let {
    fen,
    orientation = 'white',
    dests = new Map<string, string[]>(),
    lastMove = null,
    check = null,
    color = null,
    animationMs = 180,
    coordinates = true,
    refresh = 0,
    shapes = [],
    onmove,
  }: Props = $props();

  const turnColor = $derived(fen.split(' ')[1] === 'b' ? 'black' : 'white');

  let host: HTMLDivElement;
  let api: Api | null = null;

  onMount(() => {
    api = Chessground(host, {
      fen,
      orientation,
      turnColor,
      coordinates,
      animation: { enabled: animationMs > 0, duration: animationMs },
      highlight: { lastMove: true, check: true },
      drawable: { enabled: false, autoShapes: shapes as DrawShape[] },
      premovable: { enabled: false },
      draggable: { enabled: true, showGhost: true, distance: 2 },
      selectable: { enabled: true },
      blockTouchScroll: true,
      // Every move is checked against the solution, so synthesised events are harmless
      // and this keeps the board working in embedded webviews and automated tests.
      trustAllEvents: true,
      movable: {
        free: false,
        showDests: true,
        color: color ?? undefined,
        dests: dests as Dests,
        events: { after: (from, to) => onmove?.(from, to) },
      },
    });

    return () => {
      api?.destroy();
      api = null;
    };
  });

  // Keep chessground in sync with the puzzle state. `refresh` lets the parent force a
  // redraw after an illegal move (the dragged piece must snap back to its square).
  $effect(() => {
    const redraw = refresh;
    void redraw;
    api?.set({
      fen,
      orientation,
      turnColor,
      lastMove: (lastMove ?? undefined) as Key[] | undefined,
      check: check ?? false,
      coordinates,
      animation: { enabled: animationMs > 0, duration: animationMs },
      movable: {
        color: color ?? undefined,
        dests: color ? (dests as Dests) : new Map(),
      },
      drawable: { autoShapes: shapes as DrawShape[] },
    });
  });
</script>

<div class="cg-host" bind:this={host} role="application" aria-label="Chess board"></div>

<style>
  .cg-host {
    width: 100%;
    aspect-ratio: 1 / 1;
    border-radius: 10px;
    overflow: hidden;
    box-shadow: 0 10px 30px rgb(0 0 0 / 35%);
    touch-action: none;
  }
</style>

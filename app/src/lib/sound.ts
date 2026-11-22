let context: AudioContext | null = null;

function audio(): AudioContext | null {
  if (typeof window === 'undefined') return null;
  if (!context) {
    const Ctor = window.AudioContext ?? (window as unknown as { webkitAudioContext?: typeof AudioContext }).webkitAudioContext;
    if (!Ctor) return null;
    context = new Ctor();
  }
  return context;
}

function blip(freq: number, duration: number, gainValue: number, type: OscillatorType = 'sine', delay = 0): void {
  const ctx = audio();
  if (!ctx) return;
  const start = ctx.currentTime + delay;
  const osc = ctx.createOscillator();
  const gain = ctx.createGain();
  osc.type = type;
  osc.frequency.setValueAtTime(freq, start);
  gain.gain.setValueAtTime(0, start);
  gain.gain.linearRampToValueAtTime(gainValue, start + 0.01);
  gain.gain.exponentialRampToValueAtTime(0.0001, start + duration);
  osc.connect(gain).connect(ctx.destination);
  osc.start(start);
  osc.stop(start + duration + 0.02);
}

export type SoundName = 'move' | 'capture' | 'correct' | 'wrong' | 'solved' | 'tick';

export function playSound(name: SoundName, enabled: boolean): void {
  if (!enabled) return;
  switch (name) {
    case 'move':
      blip(320, 0.06, 0.05, 'triangle');
      break;
    case 'capture':
      blip(180, 0.09, 0.07, 'square');
      break;
    case 'correct':
      blip(660, 0.08, 0.05, 'sine');
      blip(880, 0.09, 0.04, 'sine', 0.06);
      break;
    case 'wrong':
      blip(140, 0.18, 0.06, 'sawtooth');
      break;
    case 'solved':
      blip(660, 0.09, 0.05);
      blip(880, 0.09, 0.05, 'sine', 0.08);
      blip(1320, 0.16, 0.04, 'sine', 0.16);
      break;
    case 'tick':
      blip(1200, 0.03, 0.02, 'square');
      break;
  }
}

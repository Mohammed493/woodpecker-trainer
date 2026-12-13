/**
 * The motif of the day: a deterministic rotation so every install, and every
 * device, works on the same tactical idea on the same date. Positions are then
 * sampled from the installed pack for that motif, so the daily set still fits
 * the player's data and rating band.
 */
const DAILY_MOTIFS = [
  'pin',
  'fork',
  'skewer',
  'discoveredAttack',
  'doubleCheck',
  'backRankMate',
  'hangingPiece',
  'trappedPiece',
  'deflection',
  'attraction',
  'clearance',
  'overloadedPiece',
  'xRayAttack',
  'interference',
  'smotheredMate',
  'promotion',
  'enPassant',
  'advancedPawn',
  'quietMove',
  'sacrifice',
  'mateIn2',
  'mateIn3',
];

/** Motifs that are always offered as distractors in the name-the-motif quiz. */
export const COMMON_MOTIFS = [
  'fork',
  'pin',
  'skewer',
  'discoveredAttack',
  'doubleCheck',
  'backRankMate',
  'hangingPiece',
  'trappedPiece',
  'deflection',
  'attraction',
  'overloadedPiece',
  'xRayAttack',
  'promotion',
  'sacrifice',
  'clearance',
  'interference',
  'smotheredMate',
  'advancedPawn',
];

const EPOCH = Date.UTC(2026, 0, 1);

/** Today's motif, stable for the whole local calendar day. */
export function dailyMotif(date = new Date()): string {
  const day = Date.UTC(date.getFullYear(), date.getMonth(), date.getDate());
  const index = Math.floor((day - EPOCH) / 86_400_000);
  return DAILY_MOTIFS[((index % DAILY_MOTIFS.length) + DAILY_MOTIFS.length) % DAILY_MOTIFS.length];
}

/** Label shared by every daily session, used to tell whether today is done. */
export const DAILY_PREFIX = 'Daily pattern';

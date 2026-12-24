/* Calcul des déplacements dans les jaquettes et les listes */
import { state } from './state.js';

/** Au bout d'une liste, un nouvel appui fait le tour. Une direction maintenue s'arrête : la liste ne défile pas sans fin */
export function loopStep(index: number, delta: number, count: number, held = state.held) {
  const next = index + delta;
  if (next >= 0 && next < count) return next;
  return held ? index : (next + count) % count;
}

// Lignes de longueurs différentes : on garde la même place dans la largeur. Null : sortie par le haut.
export function nextInRows(direction: string, { row, col }: { row: number; col: number }, lengths: number[]) {
  if (direction === 'left' || direction === 'right') {
    const next = col + (direction === 'right' ? 1 : -1);
    return { row, col: Math.max(0, Math.min(lengths[row] - 1, next)) };
  }
  const to = row + (direction === 'down' ? 1 : -1);
  if (to < 0) return null;
  if (to >= lengths.length || !lengths[to]) return { row, col };
  const share = lengths[row] > 1 ? col / (lengths[row] - 1) : 0;
  return { row: to, col: Math.round(share * (lengths[to] - 1)) };
}

// Prochaine carte dans la direction demandée. Gauche/droite bouclent ; haut/bas s'arrêtent aux bords.
export function nextCardIndex(direction: string, index: number, count: number, columns: number) {
  if (direction === 'right') return (index + 1) % count;
  if (direction === 'left') return (index - 1 + count) % count;
  if (direction === 'up') return index - columns >= 0 ? index - columns : index;
  if (index + columns < count) return index + columns;
  // Dernière ligne incomplète : on y descend quand même, sur sa dernière carte
  const onLastRow = Math.floor(index / columns) === Math.floor((count - 1) / columns);
  return onLastRow ? index : count - 1;
}

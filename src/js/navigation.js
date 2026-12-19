/* Calcul des déplacements dans les jaquettes */

// Prochaine carte dans la direction demandée. Gauche/droite bouclent ; haut/bas s'arrêtent aux bords.
export function nextCardIndex(direction, index, count, columns) {
  if (direction === 'right') return (index + 1) % count;
  if (direction === 'left') return (index - 1 + count) % count;
  if (direction === 'up') return index - columns >= 0 ? index - columns : index;
  if (index + columns < count) return index + columns;
  // Dernière ligne incomplète : on y descend quand même, sur sa dernière carte
  const onLastRow = Math.floor(index / columns) === Math.floor((count - 1) / columns);
  return onLastRow ? index : count - 1;
}

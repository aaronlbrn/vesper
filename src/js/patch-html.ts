/* Redessine en place : seul ce qui a changé bouge. Une réponse tardive ne recharge ni image, ni saisie, ni défilement */

// Deux éléments qui diffèrent là ne sont pas la même chose à l'écran
const IDENTITY = ['id', 'data-hub-action', 'data-shot-idx', 'data-clip-id', 'data-dock-id', 'data-edit'];

function identity(node: Node, keptClass: string) {
  if (!(node instanceof window.Element)) return String(node.nodeType);
  return [node.nodeName, [...node.classList].find((c) => c !== keptClass) ?? '', ...IDENTITY.map((name) => node.getAttribute(name) ?? '')].join('|');
}

/** Un bouton de manette est dessiné après coup, voir glyphs.ts : le même est déjà prêt */
const isSameGlyph = (old: Element, next: Element) =>
  old.hasAttribute('data-pad-btn') && ['data-pad-btn', 'data-pad-theme'].every((name) => old.getAttribute(name) === next.getAttribute(name));

function patchAttributes(old: Element, next: Element, keptClass: string) {
  const keeps = keptClass && old.classList.contains(keptClass);
  for (const { name } of [...old.attributes]) if (!next.hasAttribute(name) && !(keeps && name === 'class')) old.removeAttribute(name);
  for (const { name, value } of [...next.attributes]) {
    const wanted = name === 'class' && keeps && !next.classList.contains(keptClass) ? `${value} ${keptClass}` : value;
    if (old.getAttribute(name) !== wanted) old.setAttribute(name, wanted);
  }
}

function patchChildren(old: Element, next: Element, keptClass: string) {
  let at = old.firstChild;
  for (const wanted of [...next.childNodes]) {
    const name = identity(wanted, keptClass);
    let same: ChildNode | null = at;
    while (same && identity(same, keptClass) !== name) same = same.nextSibling;
    if (!same) {
      old.insertBefore(wanted, at);
      continue;
    }
    // Ce qui était entre les deux n'existe plus
    while (at !== same) {
      const gone = at!;
      at = gone.nextSibling;
      gone.remove();
    }
    at = same.nextSibling;
    if (!(same instanceof window.Element)) {
      if (same.nodeValue !== wanted.nodeValue) same.nodeValue = wanted.nodeValue;
      continue;
    }
    const element = wanted as Element;
    if (isSameGlyph(same, element)) continue;
    patchAttributes(same, element, keptClass);
    patchChildren(same, element, keptClass);
  }
  while (at) {
    const gone = at;
    at = gone.nextSibling;
    gone.remove();
  }
}

/** `keptClass` : une classe posée par le code et non par `html`, comme celle du choix */
export function patchHtml(el: Element, html: string, keptClass = '') {
  const next = document.createElement('template');
  next.innerHTML = html;
  patchChildren(el, next.content as unknown as Element, keptClass);
}

/* Notifications style PlayStation 5 (partagées entre le menu principal et l’overlay en jeu) */

const NOTIF_ICONS = {
  info: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><circle cx="12" cy="12" r="9"/><path d="M12 11v5M12 8h.01"/></svg>',
  success: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="m5 12.5 4.5 4.5L19 7.5"/></svg>',
  warning: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M12 3.8 21 19.5H3L12 3.8z"/><path d="M12 10v4M12 17h.01"/></svg>',
  error: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.1" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><circle cx="12" cy="12" r="9"/><path d="m9 9 6 6m0-6-6 6"/></svg>',
  clip: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><rect x="3" y="6" width="14" height="12" rx="2.2"/><path d="m17 10 4-2.5v9L17 14"/></svg>',
  battery: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><rect x="2.5" y="7" width="16.5" height="10" rx="2"/><path d="M21.5 10.5v3"/><path d="M6.5 10v4" stroke-width="2.4"/></svg>',
  music: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M9 18V5l11-2v13"/><circle cx="6" cy="18" r="3"/><circle cx="17" cy="16" r="3"/></svg>',
  audio: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M4 9.5h3.5l4.5-4v13l-4.5-4H4z"/><path d="M16 9a4 4 0 0 1 0 6M18.5 6.5a7.5 7.5 0 0 1 0 11"/></svg>',
  update: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M12 4v11m0 0-4-4m4 4 4-4M4 19h16"/></svg>',
  pad: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.85" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M6.5 7.5h11a4 4 0 0 1 3.9 4.8l-.9 4.2a2.5 2.5 0 0 1-4.3 1.1L14.5 16h-5l-1.7 1.6a2.5 2.5 0 0 1-4.3-1.1l-.9-4.2A4 4 0 0 1 6.5 7.5z"/><path d="M8.5 10.5v3M7 12h3M15.5 11.2h.01M17.2 12.8h.01"/></svg>',
  tv: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><rect x="2.5" y="4.5" width="19" height="12.5" rx="2"/><path d="M8.5 20h7"/></svg>',
  trophy: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M7 4h10v5a5 5 0 0 1-10 0V4z"/><path d="M7 6H4v2a3 3 0 0 0 3 3M17 6h3v2a3 3 0 0 1-3 3M12 14v5M8.5 20h7"/></svg>'
};

const MAX_VISIBLE = 3;

function escapeText(value) {
  return String(value == null ? '' : value)
    .replaceAll('&', '&amp;')
    .replaceAll('<', '&lt;')
    .replaceAll('>', '&gt;')
    .replaceAll('"', '&quot;')
    .replaceAll("'", '&#39;');
}

export function inferKindFromMessage(message, isError) {
  if (isError) return 'error';
  const low = String(message || '').toLowerCase();
  if (low.includes('batterie')) return 'battery';
  if (low.includes('clip') || low.includes('capture')) return 'clip';
  if (low.includes('son ') || low.includes('volume') || low.includes('hdmi')) return 'audio';
  if (low.includes('spotify') || low.includes('lecture de ')) return 'music';
  if (low.includes('manette') || low.includes('stick gauche')) return 'pad';
  if (low.includes('télé') || low.includes('bureau')) return 'tv';
  if (low.includes('à jour') || low.includes('installé')) return 'update';
  if (low.includes('enregistré') || low.includes('connecté') || low.includes('configurée') || low.includes('restauré')) return 'success';
  return 'info';
}

export function pushNotification(stackEl, notif) {
  if (!stackEl || !notif || !notif.title) return null;
  const kind = NOTIF_ICONS[notif.kind] ? notif.kind : 'info';
  const duration = Math.min(10000, Math.max(2000, Number(notif.duration_ms) || 4500));

  while (stackEl.children.length >= MAX_VISIBLE) {
    stackEl.firstElementChild.remove();
  }

  const card = document.createElement('div');
  card.className = `ps-notif ps-notif-${kind}`;
  const media = notif.thumb
    ? `<span class="ps-notif-thumb"><img src="${escapeText(notif.thumb)}" alt="" /></span>`
    : `<span class="ps-notif-icon">${NOTIF_ICONS[kind]}</span>`;
  const body = notif.body ? `<span class="ps-notif-body">${escapeText(notif.body)}</span>` : '';
  const glyph = notif.actionGlyph
    ? `<span class="pad-glyph" data-pad-btn="${escapeText(notif.actionGlyph)}"></span>`
    : '';
  const action =
    notif.actionLabel && typeof notif.onAction === 'function'
      ? `<button type="button" class="ps-notif-action">${glyph}${escapeText(notif.actionLabel)}</button>`
      : '';
  card.innerHTML = `${media}<div class="ps-notif-copy"><strong class="ps-notif-title">${escapeText(notif.title)}</strong>${body}</div>${action}`;

  if (action) {
    card.classList.add('has-action');
    const actBtn = card.querySelector('.ps-notif-action');
    if (actBtn) {
      actBtn.addEventListener('click', (e) => {
        e.stopPropagation();
        card.remove();
        notif.onAction();
      });
    }
  }

  // Si la miniature ne charge pas, basculer proprement sur l'icône
  const img = card.querySelector('img');
  if (img) {
    img.addEventListener('error', () => {
      const wrap = card.querySelector('.ps-notif-thumb');
      if (wrap) {
        wrap.className = 'ps-notif-icon';
        wrap.innerHTML = NOTIF_ICONS[kind];
      }
    });
  }

  stackEl.appendChild(card);
  // Déclenche la transition d'entrée au frame suivant (compatible jsdom)
  if (typeof requestAnimationFrame === 'function') {
    requestAnimationFrame(() => card.classList.add('show'));
  } else {
    card.classList.add('show');
  }

  const timer = setTimeout(() => {
    card.classList.remove('show');
    card.classList.add('leave');
    setTimeout(() => card.remove(), 340);
  }, duration);
  if (timer && typeof timer.unref === 'function') timer.unref();

  return card;
}

/* Clavier à l'écran autonome AZERTY (manette et souris) */
(function () {
  'use strict';

  const TOTAL_COLS = 40;

  // Libellés accessibles pour les symboles non alphabétiques
  const SYMBOL_ARIA = {
    '-': 'Tiret',
    '_': 'Tiret bas',
    '\'': 'Apostrophe',
    '.': 'Point',
    ',': 'Virgule',
    ':': 'Deux-points',
    ';': 'Point-virgule',
    '!': 'Point d\u2019exclamation',
    '?': 'Point d\u2019interrogation',
    '@': 'Arobase',
    '&': 'Esperluette',
    '/': 'Barre oblique',
    '\\': 'Barre oblique invers\u00e9e',
    '(': 'Parenth\u00e8se ouvrante',
    ')': 'Parenth\u00e8se fermante',
    '+': 'Plus',
    '=': '\u00c9gal',
    '*': 'Ast\u00e9risque',
    '#': 'Di\u00e8se',
    '%': 'Pourcent',
    '"': 'Guillemet',
    '$': 'Dollar',
    '[': 'Crochet ouvrant',
    ']': 'Crochet fermant',
    '~': 'Tilde',
    '^': 'Accent circonflexe'
  };

  function charRow(chars) {
    return chars.map((ch) => ({
      type: 'char',
      value: ch,
      span: 4,
      ariaLabel: SYMBOL_ARIA[ch] || null
    }));
  }

  const ACTION_ROW = [
    { type: 'shift', label: 'Maj', ariaLabel: 'Majuscules', span: 6, cls: 'vk-key-maj' },
    {
      type: 'page',
      label: '\u00e9 #',
      altLabel: 'ABC',
      ariaLabel: 'Accents et symboles',
      altAriaLabel: 'Lettres',
      span: 6,
      cls: 'vk-key-mode'
    },
    { type: 'space', label: 'Espace', ariaLabel: 'Espace', span: 14, cls: 'vk-key-space' },
    { type: 'backspace', label: 'Effacer', ariaLabel: 'Effacer', span: 7, cls: 'vk-key-back' },
    { type: 'confirm', label: 'Valider', ariaLabel: 'Valider', span: 7, cls: 'vk-key-confirm' }
  ];

  // Calcule la position horizontale (en colonnes de grille) de chaque touche pour la navigation verticale
  function withGeometry(rows) {
    return rows.map((row) => {
      const totalSpan = row.reduce((sum, key) => sum + key.span, 0);
      let pos = (TOTAL_COLS - totalSpan) / 2;
      return row.map((key) => {
        const start = pos;
        const end = pos + key.span;
        pos = end;
        return Object.assign({}, key, { start, end, center: (start + end) / 2 });
      });
    });
  }

  const PAGES = {
    letters: withGeometry([
      charRow(['1', '2', '3', '4', '5', '6', '7', '8', '9', '0']),
      charRow(['a', 'z', 'e', 'r', 't', 'y', 'u', 'i', 'o', 'p']),
      charRow(['q', 's', 'd', 'f', 'g', 'h', 'j', 'k', 'l', 'm']),
      charRow(['w', 'x', 'c', 'v', 'b', 'n']),
      ACTION_ROW
    ]),
    symbols: withGeometry([
      charRow(['\u00e9', '\u00e8', '\u00ea', '\u00eb', '\u00e0', '\u00e2', '\u00e7', '\u00f9', '\u00f4', '\u00ee']),
      charRow(['-', '_', '\'', '.', ',', ':', ';', '!', '?', '@']),
      charRow(['&', '/', '\\', '(', ')', '+', '=', '*', '#', '%']),
      charRow(['"', '$', '[', ']', '~', '^']),
      ACTION_ROW
    ])
  };

  const state = {
    open: false,
    value: '',
    maxLength: null,
    secret: false,
    page: 'letters',
    uppercase: false,
    row: 1,
    col: 0,
    anchorX: PAGES.letters[1][0].center,
    onInput: null,
    onConfirm: null,
    onClose: null
  };

  let rootEl = null;
  let keysEl = null;
  let rbLabelEl = null;
  let keyButtons = [];

  function currentRows() {
    return PAGES[state.page];
  }

  function charForKey(key) {
    return state.uppercase ? key.value.toUpperCase() : key.value;
  }

  function createHint(btnName, label, isButton) {
    const el = document.createElement(isButton ? 'button' : 'span');
    el.className = isButton ? 'vk-hint vk-hint-btn' : 'vk-hint';
    if (isButton) {
      el.type = 'button';
      el.setAttribute('tabindex', '-1');
      el.setAttribute('data-vk-action', btnName);
      el.setAttribute('aria-label', 'Fermer le clavier');
    }

    const glyph = document.createElement('span');
    glyph.className = 'pad-glyph';
    glyph.setAttribute('data-pad-btn', btnName);

    const text = document.createElement('span');
    text.textContent = label;

    el.appendChild(glyph);
    el.appendChild(text);
    return { el, text };
  }

  function ensureDom() {
    if (rootEl) return;

    rootEl = document.createElement('div');
    rootEl.id = 'vesperKeyboard';
    rootEl.className = 'vesper-keyboard';
    rootEl.setAttribute('role', 'dialog');
    rootEl.setAttribute('aria-modal', 'false');
    rootEl.setAttribute('aria-label', 'Clavier \u00e0 l\u2019\u00e9cran');
    rootEl.setAttribute('aria-hidden', 'true');

    const inner = document.createElement('div');
    inner.className = 'vk-inner';

    keysEl = document.createElement('div');
    keysEl.className = 'vk-keys';

    const foot = document.createElement('footer');
    foot.className = 'vk-foot';

    const lbHint = createHint('lb', 'Maj', false);
    const rbHint = createHint('rb', 'Symboles', false);
    const westHint = createHint('west', 'Effacer', false);
    const northHint = createHint('north', 'Espace', false);
    const menuHint = createHint('menu', 'Valider', false);
    const cancelHint = createHint('cancel', 'Fermer', true);

    rbLabelEl = rbHint.text;

    foot.appendChild(lbHint.el);
    foot.appendChild(rbHint.el);
    foot.appendChild(westHint.el);
    foot.appendChild(northHint.el);
    foot.appendChild(menuHint.el);
    foot.appendChild(cancelHint.el);

    inner.appendChild(keysEl);
    inner.appendChild(foot);
    rootEl.appendChild(inner);

    // Empêche le clic souris de retirer le focus au champ de saisie actif
    rootEl.addEventListener('mousedown', (e) => {
      e.preventDefault();
    });

    keysEl.addEventListener('click', (e) => {
      if (!state.open) return;
      const target = e.target;
      const btn = target && target.closest ? target.closest('button[data-vk-row]') : null;
      if (!btn) return;
      const r = Number(btn.getAttribute('data-vk-row'));
      const c = Number(btn.getAttribute('data-vk-col'));
      const rows = currentRows();
      if (!rows[r] || !rows[r][c]) return;
      state.row = r;
      state.col = c;
      state.anchorX = rows[r][c].center;
      updateFocus();
      activateCurrent();
    });

    foot.addEventListener('click', (e) => {
      if (!state.open) return;
      const target = e.target;
      const btn = target && target.closest ? target.closest('button[data-vk-action="cancel"]') : null;
      if (btn) cancel();
    });

    document.body.appendChild(rootEl);
  }

  function renderKeys() {
    if (!keysEl) return;

    while (keysEl.firstChild) {
      keysEl.removeChild(keysEl.firstChild);
    }
    keyButtons = [];

    const rows = currentRows();
    rows.forEach((row, rIdx) => {
      const rowEl = document.createElement('div');
      rowEl.className = row.length === 6 ? 'vk-row vk-row-6' : 'vk-row';
      const btnRow = [];

      row.forEach((key, cIdx) => {
        const btn = document.createElement('button');
        btn.type = 'button';
        btn.setAttribute('tabindex', '-1');
        btn.setAttribute('data-vk-row', String(rIdx));
        btn.setAttribute('data-vk-col', String(cIdx));

        const classes = ['vk-key'];
        if (key.type !== 'char') classes.push('vk-key-action');
        if (key.cls) classes.push(key.cls);

        if (key.type === 'char') {
          btn.textContent = charForKey(key);
          if (key.ariaLabel) btn.setAttribute('aria-label', key.ariaLabel);
        } else if (key.type === 'shift') {
          btn.textContent = key.label;
          btn.setAttribute('aria-label', key.ariaLabel);
          btn.setAttribute('aria-pressed', state.uppercase ? 'true' : 'false');
          if (state.uppercase) classes.push('is-active');
        } else if (key.type === 'page') {
          const onSymbols = state.page === 'symbols';
          btn.textContent = onSymbols ? key.altLabel : key.label;
          btn.setAttribute('aria-label', onSymbols ? key.altAriaLabel : key.ariaLabel);
          btn.setAttribute('aria-pressed', onSymbols ? 'true' : 'false');
          if (onSymbols) classes.push('is-active');
        } else {
          btn.textContent = key.label;
          btn.setAttribute('aria-label', key.ariaLabel);
        }

        if (rIdx === state.row && cIdx === state.col) {
          classes.push('focused-row');
        }

        btn.className = classes.join(' ');
        rowEl.appendChild(btn);
        btnRow.push(btn);
      });

      keysEl.appendChild(rowEl);
      keyButtons.push(btnRow);
    });

    if (rbLabelEl) {
      rbLabelEl.textContent = state.page === 'symbols' ? 'Lettres' : 'Symboles';
    }
  }

  function updateFocus() {
    for (let r = 0; r < keyButtons.length; r += 1) {
      const row = keyButtons[r];
      for (let c = 0; c < row.length; c += 1) {
        row[c].classList.toggle('focused-row', r === state.row && c === state.col);
      }
    }
  }

  function distanceToKey(key, x) {
    if (x < key.start) return key.start - x;
    if (x > key.end) return x - key.end;
    return 0;
  }

  function closestColInRow(row, x) {
    let bestCol = 0;
    let bestDist = Infinity;
    let bestCenterDist = Infinity;

    for (let i = 0; i < row.length; i += 1) {
      const key = row[i];
      const dist = distanceToKey(key, x);
      const centerDist = Math.abs(key.center - x);
      if (dist < bestDist || (dist === bestDist && centerDist < bestCenterDist)) {
        bestDist = dist;
        bestCenterDist = centerDist;
        bestCol = i;
      }
    }
    return bestCol;
  }

  function moveHorizontal(delta) {
    const row = currentRows()[state.row];
    const len = row.length;
    state.col = (state.col + delta + len) % len;
    state.anchorX = row[state.col].center;
    updateFocus();
  }

  function moveVertical(delta) {
    const rows = currentRows();
    const nextRow = Math.max(0, Math.min(rows.length - 1, state.row + delta));
    if (nextRow === state.row) return;
    state.row = nextRow;
    state.col = closestColInRow(rows[nextRow], state.anchorX);
    updateFocus();
  }

  function insertChar(ch) {
    if (state.maxLength !== null && state.value.length >= state.maxLength) return;
    state.value += ch;
    if (state.onInput) state.onInput(state.value);
  }

  function deleteChar() {
    if (state.value.length === 0) return;
    state.value = state.value.slice(0, -1);
    if (state.onInput) state.onInput(state.value);
  }

  function toggleUppercase() {
    state.uppercase = !state.uppercase;
    renderKeys();
  }

  function togglePage() {
    state.page = state.page === 'letters' ? 'symbols' : 'letters';
    const row = currentRows()[state.row];
    if (state.col >= row.length) {
      state.col = closestColInRow(row, state.anchorX);
    }
    renderKeys();
  }

  function confirm() {
    const val = state.value;
    const cb = state.onConfirm;
    close();
    if (cb) cb(val);
  }

  function cancel() {
    const cb = state.onClose;
    close();
    if (cb) cb();
  }

  function activateCurrent() {
    const key = currentRows()[state.row][state.col];
    if (!key) return;
    if (key.type === 'char') {
      insertChar(charForKey(key));
    } else if (key.type === 'space') {
      insertChar(' ');
    } else if (key.type === 'backspace') {
      deleteChar();
    } else if (key.type === 'shift') {
      toggleUppercase();
    } else if (key.type === 'page') {
      togglePage();
    } else if (key.type === 'confirm') {
      confirm();
    }
  }

  function parseMaxLength(raw) {
    if (raw == null || raw === '') return null;
    const n = Number(raw);
    return Number.isFinite(n) && n > 0 ? Math.floor(n) : null;
  }

  function open(options) {
    const opts = options || {};
    ensureDom();

    state.open = true;
    state.value = opts.value != null ? String(opts.value) : '';
    state.maxLength = parseMaxLength(opts.maxLength);
    state.secret = Boolean(opts.secret);
    state.onInput = typeof opts.onInput === 'function' ? opts.onInput : null;
    state.onConfirm = typeof opts.onConfirm === 'function' ? opts.onConfirm : null;
    state.onClose = typeof opts.onClose === 'function' ? opts.onClose : null;
    state.page = 'letters';
    state.uppercase = false;
    state.row = 1;
    state.col = 0;
    state.anchorX = PAGES.letters[1][0].center;

    renderKeys();
    rootEl.setAttribute('aria-hidden', 'false');
    rootEl.classList.add('open');
  }

  function close() {
    state.open = false;
    state.value = '';
    state.maxLength = null;
    state.secret = false;
    state.onInput = null;
    state.onConfirm = null;
    state.onClose = null;

    if (rootEl) {
      rootEl.classList.remove('open');
      rootEl.setAttribute('aria-hidden', 'true');
    }
  }

  function isOpen() {
    return state.open;
  }

  function handle(action) {
    if (!state.open) return false;
    switch (action) {
      case 'up':
        moveVertical(-1);
        return true;
      case 'down':
        moveVertical(1);
        return true;
      case 'left':
        moveHorizontal(-1);
        return true;
      case 'right':
        moveHorizontal(1);
        return true;
      case 'confirm':
        activateCurrent();
        return true;
      case 'cancel':
        cancel();
        return true;
      case 'west':
        deleteChar();
        return true;
      case 'north':
        insertChar(' ');
        return true;
      case 'lb':
        toggleUppercase();
        return true;
      case 'rb':
        togglePage();
        return true;
      case 'menu':
        confirm();
        return true;
      default:
        return false;
    }
  }

  window.VesperKeyboard = {
    open,
    close,
    isOpen,
    handle
  };
})();

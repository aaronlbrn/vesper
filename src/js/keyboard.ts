/* Clavier à l'écran autonome AZERTY (manette et souris) */
(function () {
  'use strict';

  const TOTAL_COLS = 40;

  // Noms des symboles pour les lecteurs d'écran, en français. Ailleurs, ils lisent le symbole dans leur langue
  const SYMBOL_ARIA: Record<string, string> = {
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

  type KeyboardOptions = import('./types.js').KeyboardOptions;
  type KeyboardRecent = import('./types.js').KeyboardRecent;

  interface KeySpec {
    type: string;
    span: number;
    value?: string;
    label?: string;
    altLabel?: string;
    ariaLabel?: string | null;
    altAriaLabel?: string;
    cls?: string;
  }

  interface PlacedKey extends KeySpec {
    start: number;
    end: number;
    center: number;
  }

  type KeyboardLabels = Record<'dialog' | 'shift' | 'shiftAria' | 'symbols' | 'letters' | 'space' | 'back' | 'confirm' | 'close' | 'closeAria', string>;

  function charRow(chars: string[]): KeySpec[] {
    return chars.map((ch) => ({
      type: 'char',
      value: ch,
      span: 4,
      ariaLabel: SYMBOL_ARIA[ch] || null
    }));
  }

  const LOCALE_LABELS: Record<string, KeyboardLabels> = {
    fr: { dialog: 'Clavier à l’écran', shift: 'Maj', shiftAria: 'Majuscules', symbols: 'Symboles', letters: 'Lettres', space: 'Espace', back: 'Effacer', confirm: 'Valider', close: 'Fermer', closeAria: 'Fermer le clavier' },
    en: { dialog: 'On-screen keyboard', shift: 'Shift', shiftAria: 'Shift', symbols: 'Symbols', letters: 'Letters', space: 'Space', back: 'Delete', confirm: 'Done', close: 'Close', closeAria: 'Close keyboard' },
    es: { dialog: 'Teclado en pantalla', shift: 'Mayús', shiftAria: 'Mayúsculas', symbols: 'Símbolos', letters: 'Letras', space: 'Espacio', back: 'Borrar', confirm: 'Aceptar', close: 'Cerrar', closeAria: 'Cerrar teclado' },
    de: { dialog: 'Bildschirmtastatur', shift: 'Umsch', shiftAria: 'Großbuchstaben', symbols: 'Symbole', letters: 'Buchstaben', space: 'Leer', back: 'Löschen', confirm: 'Fertig', close: 'Schließen', closeAria: 'Tastatur schließen' },
    it: { dialog: 'Tastiera su schermo', shift: 'Maiusc', shiftAria: 'Maiuscole', symbols: 'Simboli', letters: 'Lettere', space: 'Spazio', back: 'Cancella', confirm: 'Conferma', close: 'Chiudi', closeAria: 'Chiudi tastiera' },
    pt: { dialog: 'Teclado na tela', shift: 'Shift', shiftAria: 'Maiúsculas', symbols: 'Símbolos', letters: 'Letras', space: 'Espaço', back: 'Apagar', confirm: 'Confirmar', close: 'Fechar', closeAria: 'Fechar teclado' },
    ru: { dialog: 'Экранная клавиатура', shift: 'Shift', shiftAria: 'Заглавные', symbols: 'Символы', letters: 'Буквы', space: 'Пробел', back: 'Удалить', confirm: 'Готово', close: 'Закрыть', closeAria: 'Закрыть клавиатуру' },
    ja: { dialog: 'オンスクリーンキーボード', shift: 'Shift', shiftAria: '大文字', symbols: '記号', letters: '文字', space: 'スペース', back: '削除', confirm: '決定', close: '閉じる', closeAria: 'キーボードを閉じる' },
    zh: { dialog: '屏幕键盘', shift: '大写', shiftAria: '切换大小写', symbols: '符号', letters: '字母', space: '空格', back: '删除', confirm: '确定', close: '关闭', closeAria: '关闭键盘' }
  };

  function currentLang() {
    const raw = (typeof document !== 'undefined' && document.documentElement && document.documentElement.lang) || 'fr';
    const base = raw.toLowerCase().split(/[-_]/)[0];
    return LOCALE_LABELS[base] ? base : 'fr';
  }

  function labels() {
    return LOCALE_LABELS[currentLang()] || LOCALE_LABELS.fr;
  }

  function layoutForLang(lang: string) {
    if (lang === 'fr') return 'azerty';
    if (lang === 'de') return 'qwertz';
    if (lang === 'ru') return 'cyrillic';
    return 'qwerty';
  }

  const ACTION_ROW: KeySpec[] = [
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
  function withGeometry(rows: KeySpec[][]) {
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

  const ADDRESS_ROW = withGeometry([
    ['https://', '.com', '.fr', '.tv', '.org'].map((value) => ({
      type: 'snippet',
      value,
      label: value,
      span: 8,
      cls: 'vk-key-snippet'
    }))
  ])[0];

  const NUMBER_ROW = ['1', '2', '3', '4', '5', '6', '7', '8', '9', '0'];
  const COMMON_SYM_ROWS = [
    ['-', '_', '\'', '.', ',', ':', ';', '!', '?', '@'],
    ['&', '/', '\\', '(', ')', '+', '=', '*', '#', '%'],
    ['"', '$', '[', ']', '~', '^']
  ];
  const SEARCH_SYM_ROW = withGeometry([charRow(['-', '\'', '.', ',', ':', '!', '?', '&', '+', '/'])])[0];

  const LAYOUTS: Record<string, { letters: PlacedKey[][]; symbols: PlacedKey[][] }> = {
    azerty: {
      letters: withGeometry([
        charRow(NUMBER_ROW),
        charRow(['a', 'z', 'e', 'r', 't', 'y', 'u', 'i', 'o', 'p']),
        charRow(['q', 's', 'd', 'f', 'g', 'h', 'j', 'k', 'l', 'm']),
        charRow(['w', 'x', 'c', 'v', 'b', 'n']),
        ACTION_ROW
      ]),
      symbols: withGeometry([
        charRow(['\u00e9', '\u00e8', '\u00ea', '\u00eb', '\u00e0', '\u00e2', '\u00e7', '\u00f9', '\u00f4', '\u00ee']),
        charRow(COMMON_SYM_ROWS[0]),
        charRow(COMMON_SYM_ROWS[1]),
        charRow(COMMON_SYM_ROWS[2]),
        ACTION_ROW
      ])
    },
    qwerty: {
      letters: withGeometry([
        charRow(NUMBER_ROW),
        charRow(['q', 'w', 'e', 'r', 't', 'y', 'u', 'i', 'o', 'p']),
        charRow(['a', 's', 'd', 'f', 'g', 'h', 'j', 'k', 'l']),
        charRow(['z', 'x', 'c', 'v', 'b', 'n', 'm']),
        ACTION_ROW
      ]),
      symbols: withGeometry([
        charRow(['\u00e1', '\u00e9', '\u00ed', '\u00f3', '\u00fa', '\u00f1', '\u00e7', '\u00fc', '\u00e0', '\u00e8']),
        charRow(COMMON_SYM_ROWS[0]),
        charRow(COMMON_SYM_ROWS[1]),
        charRow(COMMON_SYM_ROWS[2]),
        ACTION_ROW
      ])
    },
    qwertz: {
      letters: withGeometry([
        charRow(NUMBER_ROW),
        charRow(['q', 'w', 'e', 'r', 't', 'z', 'u', 'i', 'o', 'p']),
        charRow(['a', 's', 'd', 'f', 'g', 'h', 'j', 'k', 'l']),
        charRow(['y', 'x', 'c', 'v', 'b', 'n', 'm']),
        ACTION_ROW
      ]),
      symbols: withGeometry([
        charRow(['\u00e4', '\u00f6', '\u00fc', '\u00df', '\u00e9', '\u00e8', '\u00e0', '\u00e7', '\u00f1', '\u20ac']),
        charRow(COMMON_SYM_ROWS[0]),
        charRow(COMMON_SYM_ROWS[1]),
        charRow(COMMON_SYM_ROWS[2]),
        ACTION_ROW
      ])
    },
    cyrillic: {
      letters: withGeometry([
        charRow(NUMBER_ROW),
        charRow(['\u0439', '\u0446', '\u0443', '\u043a', '\u0435', '\u043d', '\u0433', '\u0448', '\u0449', '\u0437']),
        charRow(['\u0444', '\u044b', '\u0432', '\u0430', '\u043f', '\u0440', '\u043e', '\u043b', '\u0434', '\u0436']),
        charRow(['\u044f', '\u0447', '\u0441', '\u043c', '\u0438', '\u0442', '\u044c', '\u0431', '\u044e', '\u0451']),
        ACTION_ROW
      ]),
      symbols: withGeometry([
        charRow(['\u0445', '\u044a', '\u044d', 'a', 'e', 'o', 'p', 'c', 'x', 'y']),
        charRow(COMMON_SYM_ROWS[0]),
        charRow(COMMON_SYM_ROWS[1]),
        charRow(COMMON_SYM_ROWS[2]),
        ACTION_ROW
      ])
    }
  };

  const state = {
    open: false,
    value: '',
    cursor: 0,
    maxLength: null as number | null,
    secret: false,
    address: false,
    space: ' ', // un point dans une adresse, qui n'a jamais d'espace
    search: false, // clavier bas, pour chercher un jeu en voyant les jaquettes
    recent: null as KeyboardRecent | null, // { label, clear, items, onClear } : les dernières recherches, au-dessus tant que rien n'est tapé
    layout: 'azerty',
    page: 'letters' as 'letters' | 'symbols',
    uppercase: false,
    row: 1,
    col: 0,
    anchorX: LAYOUTS.azerty.letters[1][0].center,
    onKey: null as KeyboardOptions['onKey'], // chaque touche part tout de suite, sans texte gardé ici (app-keyboard.ts)
    onInput: null as KeyboardOptions['onInput'],
    onCursor: null as KeyboardOptions['onCursor'],
    onConfirm: null as KeyboardOptions['onConfirm'],
    onClose: null as KeyboardOptions['onClose']
  };

  let rootEl: HTMLElement | null = null;
  let keysEl: HTMLElement | null = null;
  let shiftLabelEl: HTMLElement | null = null;
  let pageLabelEl: HTMLElement | null = null;
  let westLabelEl: HTMLElement | null = null;
  let northLabelEl: HTMLElement | null = null;
  let menuLabelEl: HTMLElement | null = null;
  let cancelLabelEl: HTMLElement | null = null;
  let cancelBtnEl: HTMLElement | null = null;
  let keyButtons: HTMLButtonElement[][] = [];

  // Une recherche se passe des chiffres sur la première page : quatre rangées au lieu de cinq
  function searchRows({ letters, symbols }: { letters: PlacedKey[][]; symbols: PlacedKey[][] }) {
    return state.page === 'letters' ? letters.slice(1) : [letters[0], symbols[0], SEARCH_SYM_ROW, symbols[symbols.length - 1]];
  }

  const place = (key: KeySpec, start: number): PlacedKey => Object.assign(key, { start, end: start + key.span, center: start + key.span / 2 });

  // Cinq colonnes pour le titre, puis les recherches ; « Effacer » toujours au bout
  function recentRow(items: string[]): PlacedKey[] {
    return [
      ...items.slice(0, 5).map((value, i) => place({ type: 'recent', value, span: 6 }, 5 + 6 * i)),
      place({ type: 'forget', span: 5 }, 35)
    ];
  }

  function currentRows() {
    const pages = LAYOUTS[state.layout] || LAYOUTS.azerty;
    const base = state.search ? searchRows(pages) : pages[state.page];
    if (state.recent) return [recentRow(state.recent.items), ...base];
    return state.address ? [ADDRESS_ROW, ...base] : base;
  }

  function charForKey(key: KeySpec) {
    return state.uppercase ? key.value!.toUpperCase() : key.value;
  }

  function createHint(btnName: string, label: string, isButton: boolean) {
    const el = document.createElement(isButton ? 'button' : 'span');
    el.className = isButton ? 'vk-hint vk-hint-btn' : 'vk-hint';
    el.setAttribute('data-press', btnName); // touch.ts
    if (isButton) {
      (el as HTMLButtonElement).type = 'button';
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

    const shiftHint = createHint('lt', 'Maj', false);
    const pageHint = createHint('rt', 'Symboles', false);
    const westHint = createHint('west', 'Effacer', false);
    const northHint = createHint('north', 'Espace', false);
    const menuHint = createHint('menu', 'Valider', false);
    const cancelHint = createHint('cancel', 'Fermer', true);

    shiftLabelEl = shiftHint.text;
    pageLabelEl = pageHint.text;
    westLabelEl = westHint.text;
    northLabelEl = northHint.text;
    menuLabelEl = menuHint.text;
    cancelLabelEl = cancelHint.text;
    cancelBtnEl = cancelHint.el;

    foot.appendChild(shiftHint.el);
    foot.appendChild(pageHint.el);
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
      const btn = target && (target as HTMLElement).closest ? (target as HTMLElement).closest<HTMLButtonElement>('button[data-vk-row]') : null;
      if (!btn) return;
      const r = Number(btn.getAttribute('data-vk-row'));
      const c = Number(btn.getAttribute('data-vk-col'));
      const rows = currentRows();
      if (!rows[r] || !rows[r][c]) return;
      state.row = r;
      state.col = c;
      state.anchorX = rows[r][c].center;
      updateFocus();
      const sound = activateCurrent();
      if (sound && window.VesperSounds && !document.documentElement.classList.contains('night')) {
        let muted = false;
        try {
          muted = Boolean(localStorage.getItem('vesper.muted'));
        } catch (_) {}
        if (!muted) window.VesperSounds.play(sound);
      }
    });

    foot.addEventListener('click', (e) => {
      if (!state.open) return;
      const target = e.target;
      const btn = target && (target as HTMLElement).closest ? (target as HTMLElement).closest<HTMLButtonElement>('button[data-vk-action="cancel"]') : null;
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
      const recent = Boolean(state.recent && rIdx === 0);
      const rowEl = document.createElement('div');
      rowEl.className = row.length === 6 && !recent ? 'vk-row vk-row-6' : 'vk-row';
      if (recent) rowEl.appendChild(recentTitle());
      const btnRow: HTMLButtonElement[] = [];

      row.forEach((key, cIdx) => {
        const btn = document.createElement('button');
        btn.type = 'button';
        btn.setAttribute('tabindex', '-1');
        btn.setAttribute('data-vk-row', String(rIdx));
        btn.setAttribute('data-vk-col', String(cIdx));

        const classes = ['vk-key'];
        if (key.type !== 'char' && key.type !== 'snippet') classes.push('vk-key-action');
        if (key.cls) classes.push(key.cls);

        const l = labels();
        if (key.type === 'char') {
          btn.textContent = charForKey(key)!;
          if (key.ariaLabel && currentLang() === 'fr') btn.setAttribute('aria-label', key.ariaLabel);
        } else if (key.type === 'snippet') {
          btn.textContent = key.label!;
          btn.setAttribute('aria-label', key.label!);
        } else if (key.type === 'shift') {
          btn.textContent = l.shift;
          btn.setAttribute('aria-label', l.shiftAria);
          btn.setAttribute('aria-pressed', state.uppercase ? 'true' : 'false');
          if (state.uppercase) classes.push('is-active');
        } else if (key.type === 'page') {
          const onSymbols = state.page === 'symbols';
          btn.textContent = (onSymbols ? key.altLabel : symbolsLabel(key.label!))!;
          btn.setAttribute('aria-label', onSymbols ? l.letters : l.symbols);
          btn.setAttribute('aria-pressed', onSymbols ? 'true' : 'false');
          if (onSymbols) classes.push('is-active');
        } else if (key.type === 'space') {
          btn.textContent = spaceLabel(l);
          btn.setAttribute('aria-label', spaceLabel(l));
        } else if (key.type === 'backspace') {
          btn.textContent = l.back;
          btn.setAttribute('aria-label', l.back);
        } else if (key.type === 'confirm') {
          btn.textContent = l.confirm;
          btn.setAttribute('aria-label', l.confirm);
        } else if (key.type === 'recent' || key.type === 'forget') {
          const text = document.createElement('span');
          text.textContent = key.type === 'recent' ? key.value! : state.recent!.clear;
          btn.appendChild(text);
          btn.style.gridColumn = `${key.start + 1} / span ${key.span}`;
          classes.push(`vk-key-${key.type}`);
        } else {
          btn.textContent = key.label!;
          btn.setAttribute('aria-label', key.ariaLabel!);
        }

        if (rIdx === state.row && cIdx === state.col) {
          classes.push('focused-row');
        }

        btn.className = classes.join(' ');
        rowEl.appendChild(btn);
        btnRow.push(btn);
      });

      // Une rangée plus courte est au milieu, là où la croix la croit déjà
      if (!recent && !state.onKey && row[0].start) btnRow[0].style.gridColumn = `${row[0].start + 1} / span ${row[0].span}`;
      if (recent) {
        const band = document.createElement('div');
        band.className = 'vk-recent';
        band.appendChild(rowEl);
        keysEl!.appendChild(band);
      } else keysEl!.appendChild(rowEl);
      keyButtons.push(btnRow);
    });

    const l = labels();
    if (rootEl) rootEl.setAttribute('aria-label', l.dialog);
    if (shiftLabelEl) shiftLabelEl.textContent = l.shift;
    if (pageLabelEl) pageLabelEl.textContent = state.page === 'symbols' ? l.letters : symbolsLabel(l.symbols);
    if (westLabelEl) westLabelEl.textContent = l.back;
    if (northLabelEl) northLabelEl.textContent = spaceLabel(l);
    if (menuLabelEl) menuLabelEl.textContent = l.confirm;
    if (cancelLabelEl) cancelLabelEl.textContent = l.close;
    if (cancelBtnEl) cancelBtnEl.setAttribute('aria-label', l.closeAria);
  }

  function recentTitle() {
    const el = document.createElement('span');
    el.className = 'vk-recent-title';
    el.textContent = state.recent!.label;
    return el;
  }

  // Pour chercher, la seconde page porte aussi les chiffres : « 123 é », « 123 ä »
  function symbolsLabel(label: string) {
    return state.search ? `123 ${LAYOUTS[state.layout].symbols[0][0].value}` : label;
  }

  const firstLetters = () => (state.address || state.recent ? 1 : 0) + (state.search ? 0 : 1);

  /** Rien n'est tapé : les dernières recherches se montrent. Sinon, elles s'effacent et la croix ne s'y arrête plus */
  function syncTyped() {
    if (!rootEl) return;
    rootEl.classList.toggle('typed', Boolean(state.value));
    if (!state.value || !state.recent || state.row > 0) return;
    state.row = 1;
    state.col = closestColInRow(currentRows()[1], state.anchorX);
    updateFocus();
  }

  function updateFocus() {
    for (let r = 0; r < keyButtons.length; r += 1) {
      const row = keyButtons[r];
      for (let c = 0; c < row.length; c += 1) {
        row[c].classList.toggle('focused-row', r === state.row && c === state.col);
      }
    }
  }

  function distanceToKey(key: PlacedKey, x: number) {
    if (x < key.start) return key.start - x;
    if (x > key.end) return x - key.end;
    return 0;
  }

  function closestColInRow(row: PlacedKey[], x: number) {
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

  function moveHorizontal(delta: number) {
    const row = currentRows()[state.row];
    const len = row.length;
    state.col = (state.col + delta + len) % len;
    state.anchorX = row[state.col].center;
    updateFocus();
  }

  function moveVertical(delta: number) {
    const rows = currentRows();
    const top = state.recent && state.value ? 1 : 0;
    const nextRow = Math.max(top, Math.min(rows.length - 1, state.row + delta));
    if (nextRow === state.row) return;
    state.row = nextRow;
    state.col = closestColInRow(rows[nextRow], state.anchorX);
    updateFocus();
  }

  function insertChar(ch: string | undefined) {
    if (state.onKey) {
      state.onKey({ text: ch! });
      return;
    }
    const pos = Math.max(0, Math.min(state.value.length, state.cursor));
    let chunk = String(ch);
    if (state.maxLength !== null) {
      const room = state.maxLength - state.value.length;
      if (room <= 0) return;
      if (chunk.length > room) chunk = chunk.slice(0, room);
    }
    state.value = state.value.slice(0, pos) + chunk + state.value.slice(pos);
    state.cursor = pos + chunk.length;
    syncTyped();
    if (state.onInput) state.onInput(state.value, state.cursor);
  }

  function deleteChar() {
    if (state.onKey) {
      state.onKey({ key: 'backspace' });
      return;
    }
    const pos = Math.max(0, Math.min(state.value.length, state.cursor));
    if (pos === 0) return;
    state.value = state.value.slice(0, pos - 1) + state.value.slice(pos);
    state.cursor = pos - 1;
    syncTyped();
    if (state.onInput) state.onInput(state.value, state.cursor);
  }

  function moveCaret(delta: number) {
    if (state.onKey) {
      state.onKey({ key: delta < 0 ? 'left' : 'right' });
      return;
    }
    const next = Math.max(0, Math.min(state.value.length, state.cursor + delta));
    if (next === state.cursor) return;
    state.cursor = next;
    if (state.onCursor) state.onCursor(state.cursor);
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

  function spaceLabel(l: KeyboardLabels) {
    return state.space === '.' ? '.' : l.space;
  }

  function flashKey(el: HTMLElement | null | undefined) {
    if (!el) return;
    el.classList.remove('vk-pressed');
    void el.offsetWidth;
    el.classList.add('vk-pressed');
    const timer = setTimeout(() => el.classList.remove('vk-pressed'), 120);
    if (timer && typeof timer.unref === 'function') timer.unref();
  }

  function keyButtonOfType(type: string) {
    const rows = currentRows();
    for (let r = 0; r < rows.length; r += 1) {
      for (let c = 0; c < rows[r].length; c += 1) {
        if (rows[r][c].type === type && keyButtons[r] && keyButtons[r][c]) return keyButtons[r][c];
      }
    }
    return null;
  }

  function setSound(name: string) {
    if (window.VesperKeyboard) window.VesperKeyboard.lastSound = name;
    return name;
  }

  function activateCurrent() {
    const key = currentRows()[state.row][state.col];
    if (!key) return null;
    const btn = keyButtons[state.row] && keyButtons[state.row][state.col];
    flashKey(btn);
    if (key.type === 'char') {
      insertChar(charForKey(key));
      return setSound('key');
    } else if (key.type === 'snippet') {
      insertChar(key.value);
      return setSound('key');
    } else if (key.type === 'space') {
      insertChar(state.space);
      return setSound('key');
    } else if (key.type === 'backspace') {
      deleteChar();
      return setSound('backspace');
    } else if (key.type === 'shift') {
      toggleUppercase();
      return setSound('tab');
    } else if (key.type === 'page') {
      togglePage();
      return setSound('tab');
    } else if (key.type === 'confirm') {
      confirm();
      return setSound('confirm');
    } else if (key.type === 'recent') {
      state.value = key.value!;
      if (state.onInput) state.onInput(state.value, state.value.length);
      confirm();
      return setSound('confirm');
    } else if (key.type === 'forget') {
      forgetRecent();
      return setSound('backspace');
    }
    return null;
  }

  function forgetRecent() {
    const { onClear } = state.recent!;
    state.recent = null;
    state.row = firstLetters();
    state.col = closestColInRow(currentRows()[state.row], state.anchorX);
    renderKeys();
    if (onClear) onClear();
  }

  function parseMaxLength(raw: unknown) {
    if (raw == null || raw === '') return null;
    const n = Number(raw);
    return Number.isFinite(n) && n > 0 ? Math.floor(n) : null;
  }

  function open(options?: KeyboardOptions) {
    const opts = options || {};
    ensureDom();

    state.open = true;
    state.value = opts.value != null ? String(opts.value) : '';
    state.cursor = state.value.length;
    state.maxLength = parseMaxLength(opts.maxLength);
    state.secret = Boolean(opts.secret);
    state.address = Boolean(opts.address);
    state.space = opts.address ? '.' : ' ';
    state.search = Boolean(opts.search);
    state.recent = opts.recent && opts.recent.items.length ? opts.recent : null;
    state.onKey = typeof opts.onKey === 'function' ? opts.onKey : null;
    state.onInput = typeof opts.onInput === 'function' ? opts.onInput : null;
    state.onCursor = typeof opts.onCursor === 'function' ? opts.onCursor : null;
    state.onConfirm = typeof opts.onConfirm === 'function' ? opts.onConfirm : null;
    state.onClose = typeof opts.onClose === 'function' ? opts.onClose : null;
    state.layout = layoutForLang(currentLang());
    state.page = 'letters';
    state.uppercase = false;
    state.row = firstLetters();
    state.col = 0;
    state.anchorX = currentRows()[state.row][0].center;

    renderKeys();
    rootEl!.classList.toggle('vk-search', state.search);
    syncTyped();
    rootEl!.setAttribute('aria-hidden', 'false');
    rootEl!.classList.add('open');
  }

  function close() {
    state.open = false;
    state.value = '';
    state.cursor = 0;
    state.maxLength = null;
    state.secret = false;
    state.address = false;
    state.search = false;
    state.recent = null;
    state.onKey = null;
    state.onInput = null;
    state.onCursor = null;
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

  function handle(action: string) {
    if (!state.open) return false;
    switch (action) {
      case 'up':
        moveVertical(-1);
        setSound('move');
        return true;
      case 'down':
        moveVertical(1);
        setSound('move');
        return true;
      case 'left':
        moveHorizontal(-1);
        setSound('move');
        return true;
      case 'right':
        moveHorizontal(1);
        setSound('move');
        return true;
      case 'confirm':
        activateCurrent();
        return true;
      case 'cancel':
        cancel();
        setSound('back');
        return true;
      case 'west':
        flashKey(keyButtonOfType('backspace'));
        deleteChar();
        setSound('backspace');
        return true;
      case 'north':
        flashKey(keyButtonOfType('space'));
        insertChar(state.space);
        setSound('key');
        return true;
      case 'lt':
        toggleUppercase();
        flashKey(keyButtonOfType('shift'));
        setSound('tab');
        return true;
      case 'rt':
        togglePage();
        flashKey(keyButtonOfType('page'));
        setSound('tab');
        return true;
      case 'lb':
        moveCaret(-1);
        setSound('move');
        return true;
      case 'rb':
        moveCaret(1);
        setSound('move');
        return true;
      case 'menu':
        confirm();
        setSound('confirm');
        return true;
      default:
        return false;
    }
  }

  window.VesperKeyboard = {
    open,
    close,
    isOpen,
    handle,
    lastSound: null
  };
})();

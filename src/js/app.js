/* Vesper — Interface Mode Télé (Tauri v2 + Manette Native Rust + Boutiques Steam/Epic/Xbox/GOG) */
(function () {
  'use strict';

  /* Aperçu de secours uniquement si ouvert hors Tauri dans un simple navigateur */
  const BROWSER_DEMO_GAMES = [
    { id: 'steam:1245620', store_id: 'steam', store_name: 'Steam', title: 'Elden Ring', cover_data_url: 'assets/game_elden.jpg', last_played_unix: 1734301200 },
    { id: 'gog:1423049311', store_id: 'gog', store_name: 'GOG', title: 'Cyberpunk 2077', cover_data_url: 'assets/game_cyber.jpg', last_played_unix: 1734200000 },
    { id: 'epic:alanwake2', store_id: 'epic', store_name: 'Epic Games', title: 'Alan Wake 2', cover_data_url: 'assets/game_alan.jpg', last_played_unix: 1734100000 },
    { id: 'steam:1145350', store_id: 'steam', store_name: 'Steam', title: 'Hades II', cover_data_url: 'assets/game_hades.jpg', last_played_unix: 1734050000 },
    { id: 'xbox:ForzaHorizon5', store_id: 'xbox', store_name: 'Xbox', title: 'Forza Horizon 5', cover_data_url: 'assets/game_rocket.jpg', last_played_unix: 1733950000 },
    { id: 'steam:1086940', store_id: 'steam', store_name: 'Steam', title: 'Baldur’s Gate 3', cover_data_url: 'assets/game_bg3.jpg', last_played_unix: 1733850000 }
  ];

  const BUTTON_STYLE_MODES = [
    'xbox',
    'xbox_color',
    'playstation',
    'playstation_color',
    'auto',
    'auto_color'
  ];

  const BUTTON_STYLE_LABELS = {
    xbox: 'Xbox (Blanc)',
    xbox_color: 'Xbox (Couleur)',
    playstation: 'PlayStation (Blanc)',
    playstation_color: 'PlayStation (Couleur)',
    auto: 'Auto selon manette (Blanc)',
    auto_color: 'Auto selon manette (Couleur)'
  };

  const STORE_FILTERS = ['recent', 'all', 'steam', 'epic', 'xbox', 'gog'];
  const STANDARD_RESOLUTIONS = ['native', '3840x2160', '2560x1440', '1920x1080'];
  const DPI_OPTIONS = [0, 100, 125, 150, 175, 200, 225];

  const hasTauri = Boolean(window.__TAURI__ && window.__TAURI__.core);

  const state = {
    games: [],
    stores: [],
    playniteInstalled: false,
    playnitePath: null,
    hardware: {
      displays: [
        {
          id: 'primary',
          name: 'Télé Salon',
          label: 'Télé Salon HDMI 2.1',
          is_primary: true,
          current_width: 3840,
          current_height: 2160,
          current_hz: 120,
          resolutions: ['3840x2160', '2560x1440', '1920x1080'],
          refresh_rates: [120, 60, 30]
        }
      ],
      audio_outputs: [
        { id: 'default_hdmi', name: 'TV / Ampli HDMI', is_default: true },
        { id: 'headset', name: 'Casque sans-fil', is_default: false }
      ],
      xinput_controllers: 0
    },
    globalProfile: {
      button_style: 'xbox',
      target_display: 'primary',
      target_display_name: null,
      multi_monitor_mode: 'tv_only',
      resolution: '3840x2160',
      refresh_hz: 120,
      hdr_mode: 'on',
      dpi_scale: 150,
      audio_device_id: 'tv_auto',
      mute_notifications: true,
      after_game_close: 'vesper_tv',
      custom_playnite_path: null,
      steamgriddb_api_key: null,
      setup_completed: false,
      guide_wake_enabled: true,
      start_with_windows: false
    },
    setupOpen: false,
    setupStep: 0, // 0: Écran, 1: Résolution, 2: Hz, 3: HDR, 4: Prêt
    setupFocusIndex: 0,
    tvStatus: {
      tv_mode_active: false,
      pending_crash_recovery: false,
      active_game_title: null,
      last_actions: []
    },
    sgdbPickerChoices: null,
    sgdbPickerLoading: false,
    gameOverrides: {},
    detectedPadBrand: null, // 'xbox' | 'playstation' | null
    activeFilter: 'recent',
    selectedIndex: 0,
    bgSlotA: true,
    drawerMode: null, // 'global' | 'game' | null
    drawerRowIndex: 0,
    toastTimer: null,
    lastInputStamp: 0
  };

  async function invokeBackend(cmd, args) {
    if (!hasTauri) return null;
    return window.__TAURI__.core.invoke(cmd, args);
  }

  function showToast(msg, isError) {
    const el = document.getElementById('toast');
    el.textContent = msg;
    el.classList.toggle('error', Boolean(isError));
    el.classList.add('visible');
    if (state.toastTimer) clearTimeout(state.toastTimer);
    state.toastTimer = setTimeout(() => el.classList.remove('visible'), 3000);
  }

  function updateClock() {
    const now = new Date();
    document.getElementById('clock').textContent =
      `${String(now.getHours()).padStart(2, '0')}:${String(now.getMinutes()).padStart(2, '0')}`;
  }

  function refreshGlyphs() {
    window.VesperGlyphs.applyAll(state.globalProfile.button_style, state.detectedPadBrand);
  }

  function getVisibleItems() {
    let list = state.games;
    if (state.activeFilter === 'recent') {
      list = state.games.slice(0, 6);
    } else if (state.activeFilter !== 'all') {
      list = state.games.filter((g) => g.store_id === state.activeFilter);
    }

    const items = list.map((g) => ({
      kind: 'game',
      game: g,
      cover: g.cover_data_url || g.hero_data_url || null,
      hero: g.hero_data_url || g.cover_data_url || null
    }));

    if (state.activeFilter === 'recent') {
      const firstWithHero = items.find((it) => Boolean(it.hero));
      items.push({
        kind: 'playnite',
        title: 'Ouvrir Playnite',
        cover: firstWithHero ? firstWithHero.cover : null,
        hero: firstWithHero ? firstWithHero.hero : null
      });
    }
    return items;
  }

  function formatRes(res) {
    if (!res || res === 'native') return 'Résolution native';
    return res.replace('x', '×');
  }

  function formatHz(hz) {
    if (!hz || hz === 0) return 'Hz natifs';
    return `${hz} Hz`;
  }

  function formatHdr(hdr) {
    if (hdr === 'on') return 'HDR Oui';
    if (hdr === 'off') return 'HDR Non (SDR)';
    return 'HDR Inchangé';
  }

  function findAudioName(id) {
    if (!id || id === 'keep') return 'Son actuel conservé';
    if (id === 'tv_auto') return 'Son de la télé (automatique)';
    const found = state.hardware.audio_outputs.find((a) => a.id === id);
    return found ? found.name : 'Sortie audio personnalisée';
  }

  function findDisplay(id) {
    const found = state.hardware.displays.find((d) => d.id === id);
    if (found) return found;
    if (id && id !== 'primary') {
      // Ne jamais afficher un autre écran à la place d'une télé débranchée
      return {
        id,
        label: `${state.globalProfile.target_display_name || 'Télé'} (non détectée)`,
        is_missing: true,
        resolutions: [],
        refresh_rates: []
      };
    }
    return state.hardware.displays.find((d) => d.is_primary) || state.hardware.displays[0];
  }

  function availableResolutions() {
    const disp = findDisplay(state.globalProfile.target_display);
    const set = new Set(['native']);
    if (disp && Array.isArray(disp.resolutions)) {
      disp.resolutions.forEach((r) => set.add(r));
    }
    STANDARD_RESOLUTIONS.forEach((r) => set.add(r));
    return Array.from(set);
  }

  function availableRefreshRates() {
    const disp = findDisplay(state.globalProfile.target_display);
    const set = new Set([0]);
    if (disp && Array.isArray(disp.refresh_rates)) {
      disp.refresh_rates.forEach((hz) => set.add(hz));
    }
    [144, 120, 60, 30].forEach((hz) => set.add(hz));
    const arr = Array.from(set).filter((v) => v > 0).sort((a, b) => b - a);
    return [0, ...arr];
  }

  function effectivePresetForGame(gameId) {
    const gp = state.globalProfile;
    const ov = state.gameOverrides[gameId] || {};
    const res = ov.resolution || gp.resolution;
    const hz = ov.refresh_hz != null ? ov.refresh_hz : gp.refresh_hz;
    const hdr = ov.hdr_mode || gp.hdr_mode;
    const audio = ov.audio_device_id || gp.audio_device_id;
    const hasCustom =
      ov.resolution != null ||
      ov.refresh_hz != null ||
      ov.hdr_mode != null ||
      ov.audio_device_id != null ||
      ov.vrr_fullscreen_hint != null;

    return {
      text: `${formatRes(res)} · ${formatHz(hz)} · ${formatHdr(hdr)} · ${findAudioName(audio)}`,
      shortHz: hz === 0 ? 'Auto Hz' : `${hz} Hz`,
      hasCustom
    };
  }

  function swapBackdrop(src) {
    const a = document.getElementById('bgA');
    const b = document.getElementById('bgB');
    if (!src) {
      a.classList.remove('active');
      b.classList.remove('active');
      return;
    }
    const next = state.bgSlotA ? b : a;
    const prev = state.bgSlotA ? a : b;
    if (prev.getAttribute('src') === src && prev.classList.contains('active')) return;
    next.setAttribute('src', src);
    next.classList.add('active');
    prev.classList.remove('active');
    state.bgSlotA = !state.bgSlotA;
  }

  function renderHeaderAndStoreCounts() {
    const gp = state.globalProfile;
    const disp = findDisplay(gp.target_display);
    const dispName = disp ? disp.label.split(' — ')[0] : 'Télé';
    document.getElementById('topTvSummary').innerHTML =
      `${dispName} · <span class="mono">${formatRes(gp.resolution)} · ${formatHz(gp.refresh_hz)}</span>`;
    document.getElementById('topTvAudio').textContent =
      `· ${formatHdr(gp.hdr_mode)} · ${findAudioName(gp.audio_device_id)}`;

    document.querySelectorAll('#storeTabs .store-tab').forEach((btn) => {
      const f = btn.getAttribute('data-filter');
      btn.classList.toggle('active', f === state.activeFilter);
      if (f === 'all') {
        btn.textContent = `Tous (${state.games.length})`;
      } else if (f !== 'recent') {
        const st = state.stores.find((s) => s.id === f);
        if (st) btn.textContent = `${st.name} (${st.count})`;
      }
    });

    const summaryParts = state.stores.map((s) => `${s.name}: ${s.count}`);
    document.getElementById('footerStoreCounts').textContent = summaryParts.length
      ? summaryParts.join(' · ')
      : `${state.games.length} jeux installés`;

    const switchBtn = document.getElementById('btnToggleTvMode');
    if (switchBtn) {
      const isTv = Boolean(state.tvStatus && state.tvStatus.tv_mode_active);
      switchBtn.textContent = isTv ? 'Rendre au Bureau' : 'Passer sur la Télé';
      switchBtn.classList.toggle('active-tv', isTv);
    }

    const recBanner = document.getElementById('recoveryBanner');
    if (recBanner) {
      recBanner.classList.toggle('visible', Boolean(state.tvStatus && state.tvStatus.pending_crash_recovery));
    }
  }

  function renderStage() {
    renderHeaderAndStoreCounts();
    const items = getVisibleItems();

    if (state.selectedIndex >= items.length) {
      state.selectedIndex = Math.max(0, items.length - 1);
    }

    const rail = document.getElementById('gameRail');
    rail.classList.toggle('fit-seven', state.activeFilter === 'recent' && items.length <= 7);

    if (items.length === 0) {
      swapBackdrop(null);
      document.getElementById('heroTitle').textContent = 'Aucun jeu détecté dans ce filtre';
      document.getElementById('heroStore').textContent = 'Boutique vide';
      document.getElementById('heroPreset').textContent = 'Changez de boutique (LB / RB) ou cliquez sur Actualiser';
      document.getElementById('heroOverrideTag').style.display = 'none';
      document.getElementById('heroNote').textContent =
        'Vesper détecte automatiquement les jeux installés via Steam, Epic Games, l’application Xbox et GOG.';
      document.getElementById('btnPlay').style.display = 'none';
      document.getElementById('btnGameTvSettings').style.display = 'none';
      document.getElementById('railPos').textContent = '0 / 0';
      rail.innerHTML = `
        <div class="empty-box" style="grid-column: 1 / -1;">
          <span>Aucun jeu installé trouvé pour cette boutique sur ce PC.</span>
          <button type="button" class="btn-secondary" style="height: 2.5rem;" id="btnEmptyShowAll">Voir les jeux récents</button>
        </div>
      `;
      const btnAll = document.getElementById('btnEmptyShowAll');
      if (btnAll) {
        btnAll.onclick = () => {
          state.activeFilter = 'recent';
          state.selectedIndex = 0;
          renderStage();
        };
      }
      refreshGlyphs();
      return;
    }

    document.getElementById('btnPlay').style.display = 'inline-flex';
    const current = items[state.selectedIndex];
    swapBackdrop(current.hero || current.cover);
    document.getElementById('railPos').textContent = `${state.selectedIndex + 1} / ${items.length}`;

    if (current.kind === 'playnite') {
      document.getElementById('heroTitle').textContent = 'Ouvrir Playnite Fullscreen';
      document.getElementById('heroStore').textContent = state.playniteInstalled
        ? 'Playnite détecté sur ce PC'
        : 'Passerelle Playnite';
      document.getElementById('heroPreset').textContent =
        `${formatRes(state.globalProfile.resolution)} · ${formatHz(state.globalProfile.refresh_hz)} · ${formatHdr(state.globalProfile.hdr_mode)}`;
      document.getElementById('heroOverrideTag').style.display = 'none';
      document.getElementById('heroNote').textContent = state.playniteInstalled
        ? 'Ouvre votre bibliothèque Playnite complète en conservant les réglages Télé préparés par Vesper.'
        : 'Playnite Fullscreen n’a pas été détecté dans %LOCALAPPDATA%\\Playnite.';
      document.getElementById('btnPlayLabel').textContent = 'Ouvrir Playnite';
      document.getElementById('btnGameTvSettings').style.display = 'none';
    } else {
      const g = current.game;
      const preset = effectivePresetForGame(g.id);
      document.getElementById('heroTitle').textContent = g.title;
      document.getElementById('heroStore').textContent = g.store_name;
      document.getElementById('heroPreset').textContent = preset.text;
      document.getElementById('heroOverrideTag').style.display = preset.hasCustom ? 'inline-block' : 'none';
      document.getElementById('heroNote').textContent =
        'Ces réglages préparent Windows avant le démarrage du jeu sans modifier le jeu en mémoire (compatible anti-triche).';
      document.getElementById('btnPlayLabel').textContent = 'Jouer';
      document.getElementById('btnGameTvSettings').style.display = 'inline-flex';
    }

    rail.innerHTML = items
      .map((item, idx) => {
        const sel = idx === state.selectedIndex;
        if (item.kind === 'playnite') {
          return `
            <button type="button" class="poster playnite-tile ${sel ? 'selected' : ''}" data-idx="${idx}" role="option" aria-selected="${sel}">
              <div class="poster-info">
                <svg width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
                  <rect x="3" y="3" width="7" height="7" rx="1.5"></rect>
                  <rect x="14" y="3" width="7" height="7" rx="1.5"></rect>
                  <rect x="3" y="14" width="7" height="7" rx="1.5"></rect>
                  <rect x="14" y="14" width="7" height="7" rx="1.5"></rect>
                </svg>
                <div>
                  <div class="poster-title">Ouvrir Playnite</div>
                  <div class="poster-sub">${state.playniteInstalled ? 'Prêt à lancer' : 'Non détecté'}</div>
                </div>
              </div>
            </button>
          `;
        }
        const g = item.game;
        const p = effectivePresetForGame(g.id);
        const imgTag = item.cover
          ? `<img class="poster-img" src="${item.cover}" alt="" loading="lazy" />`
          : '';
        return `
          <button type="button" class="poster ${sel ? 'selected' : ''}" data-idx="${idx}" role="option" aria-selected="${sel}">
            ${imgTag}
            <div class="poster-shade"></div>
            <div class="poster-info">
              <div class="poster-title">${escapeHtml(g.title)}</div>
              <div class="poster-sub">${escapeHtml(g.store_name)} · <span class="mono">${p.shortHz}</span></div>
            </div>
          </button>
        `;
      })
      .join('');

    rail.querySelectorAll('.poster').forEach((btn) => {
      btn.addEventListener('click', () => {
        const idx = Number(btn.getAttribute('data-idx'));
        if (state.selectedIndex === idx) {
          activatePrimaryAction();
        } else {
          state.selectedIndex = idx;
          renderStage();
        }
      });
    });

    const selectedEl = rail.querySelector('.poster.selected');
    if (selectedEl) {
      selectedEl.scrollIntoView({ behavior: 'smooth', block: 'nearest', inline: 'center' });
    }

    refreshGlyphs();
  }

  function escapeHtml(str) {
    return String(str)
      .replace(/&/g, '&amp;')
      .replace(/</g, '&lt;')
      .replace(/>/g, '&gt;')
      .replace(/"/g, '&quot;');
  }

  async function activatePrimaryAction() {
    const items = getVisibleItems();
    const current = items[state.selectedIndex];
    if (!current) return;

    if (current.kind === 'playnite') {
      await triggerPlaynite();
      return;
    }

    const g = current.game;
    if (!hasTauri) {
      showToast(`Aperçu navigateur : lancement simulé de ${g.title} (${g.store_name})`);
      return;
    }

    try {
      showToast(`Démarrage de ${g.title} via ${g.store_name}…`);
      const updatedLib = await invokeBackend('launch_installed_game', { gameId: g.id });
      if (updatedLib && Array.isArray(updatedLib.games)) {
        state.games = updatedLib.games;
        state.selectedIndex = 0;
        renderStage();
      }
    } catch (err) {
      showToast(String(err), true);
    }
  }

  async function triggerPlaynite() {
    if (!hasTauri) {
      showToast('Aperçu navigateur : ouverture simulée de Playnite Fullscreen');
      return;
    }
    try {
      await invokeBackend('launch_playnite');
      showToast('Ouverture de Playnite Fullscreen…');
    } catch (err) {
      showToast(String(err), true);
    }
  }

  /* =========================================================
     TIROIRS DE RÉGLAGES TÉLÉ PRÉCIS (GLOBAL & PAR JEU)
     ========================================================= */

  function openDrawer(mode) {
    if (mode === 'game') {
      const items = getVisibleItems();
      const cur = items[state.selectedIndex];
      if (!cur || cur.kind !== 'game') return;
    }
    state.drawerMode = mode;
    state.drawerRowIndex = 0;
    state.sgdbPickerChoices = null;
    state.sgdbPickerLoading = false;
    renderDrawer();
    document.getElementById('drawerScrim').classList.add('open');
    document.getElementById('sideDrawer').classList.add('open');
    refreshGlyphs();
  }

  function closeDrawer() {
    state.drawerMode = null;
    document.getElementById('drawerScrim').classList.remove('open');
    document.getElementById('sideDrawer').classList.remove('open');
  }

  function cycleOption(list, currentVal, delta) {
    const idx = list.indexOf(currentVal);
    const start = idx >= 0 ? idx : 0;
    return list[(start + delta + list.length) % list.length];
  }

  function getGlobalDrawerRows() {
    const gp = state.globalProfile;
    const displays = state.hardware.displays;
    const dispIds = displays.map((d) => d.id);
    const selectDisplay = (id) => {
      const d = displays.find((x) => x.id === id);
      gp.target_display = id;
      gp.target_display_name = d ? d.name : null;
    };
    const curDisp = findDisplay(gp.target_display);
    const resList = availableResolutions();
    const hzList = availableRefreshRates();
    const audioIds = ['tv_auto', 'keep', ...state.hardware.audio_outputs.map((a) => a.id)];

    return [
      {
        group: 'Manette & Icônes',
        label: 'Style des boutons manette',
        value: BUTTON_STYLE_LABELS[gp.button_style] || 'Xbox (Blanc)',
        step: (d) => {
          gp.button_style = cycleOption(BUTTON_STYLE_MODES, gp.button_style, d);
        }
      },
      {
        group: 'Image & Écran Télé',
        label: 'Écran Télé cible',
        value: !curDisp
          ? 'Écran principal'
          : curDisp.is_missing
            ? curDisp.label
            : `${curDisp.label} (${curDisp.current_width}×${curDisp.current_height})`,
        step: (d) => {
          selectDisplay(cycleOption(dispIds, curDisp ? curDisp.id : dispIds[0], d));
        }
      },
      {
        label: 'Écrans du bureau pendant le jeu',
        value:
          gp.multi_monitor_mode === 'tv_only'
            ? 'Télé uniquement (couper le bureau)'
            : gp.multi_monitor_mode === 'tv_primary'
              ? 'Télé principale (garder le bureau)'
              : 'Étendre sans couper',
        step: (d) => {
          gp.multi_monitor_mode = cycleOption(['tv_only', 'tv_primary', 'extend'], gp.multi_monitor_mode, d);
        }
      },
      {
        label: 'Résolution Télé par défaut',
        value: formatRes(gp.resolution),
        mono: true,
        step: (d) => {
          gp.resolution = cycleOption(resList, gp.resolution, d);
        }
      },
      {
        label: 'Fréquence de rafraîchissement (Hz)',
        value: gp.refresh_hz === 0 ? 'Natif de la télé' : `${gp.refresh_hz} Hz`,
        mono: true,
        step: (d) => {
          gp.refresh_hz = cycleOption(hzList, gp.refresh_hz, d);
        }
      },
      {
        label: 'HDR Windows',
        value:
          gp.hdr_mode === 'on'
            ? 'Oui (Activer HDR10)'
            : gp.hdr_mode === 'off'
              ? 'Non (Forcer SDR)'
              : 'Ne pas modifier',
        step: (d) => {
          gp.hdr_mode = cycleOption(['on', 'off', 'keep'], gp.hdr_mode, d);
        }
      },
      {
        label: 'Mise à l’échelle Windows (DPI Télé)',
        value: gp.dpi_scale === 0 ? 'Ne pas modifier' : `${gp.dpi_scale} %`,
        mono: true,
        step: (d) => {
          gp.dpi_scale = cycleOption(DPI_OPTIONS, gp.dpi_scale, d);
        }
      },
      {
        group: 'Son & Comportement',
        label: 'Sortie audio Télé',
        value: findAudioName(gp.audio_device_id),
        step: (d) => {
          gp.audio_device_id = cycleOption(audioIds, gp.audio_device_id, d);
        }
      },
      {
        label: 'Couper les notifications Windows',
        value: gp.mute_notifications ? 'Oui (Mode Ne pas déranger)' : 'Non',
        step: () => {
          gp.mute_notifications = !gp.mute_notifications;
        }
      },
      {
        label: 'À la fermeture du jeu',
        value:
          gp.after_game_close === 'restore_desktop'
            ? 'Rendre tout de suite le PC au Bureau'
            : 'Revenir à l’accueil Télé Vesper',
        step: (d) => {
          gp.after_game_close = cycleOption(['vesper_tv', 'restore_desktop'], gp.after_game_close, d);
        }
      },
      {
        group: 'Veille Bureau & Démarrage',
        label: 'Réveil en arrière-plan (Bouton Guide / PS)',
        value: gp.guide_wake_enabled ? 'Oui (Guide / PS ou LB+RB+Menu)' : 'Non',
        step: () => {
          gp.guide_wake_enabled = !gp.guide_wake_enabled;
        }
      },
      {
        label: 'Démarrer en veille avec Windows',
        value: gp.start_with_windows ? 'Oui (icône barre des tâches)' : 'Non',
        step: () => {
          gp.start_with_windows = !gp.start_with_windows;
        }
      }
    ];
  }

  function getGameDrawerRows(game) {
    const gp = state.globalProfile;
    if (!state.gameOverrides[game.id]) {
      state.gameOverrides[game.id] = {
        resolution: null,
        refresh_hz: null,
        hdr_mode: null,
        audio_device_id: null,
        vrr_fullscreen_hint: null
      };
    }
    const ov = state.gameOverrides[game.id];
    const resChoices = [null, ...availableResolutions()];
    const hzChoices = [null, ...availableRefreshRates().filter((h) => h > 0)];
    const hdrChoices = [null, 'on', 'off', 'keep'];
    const audioChoices = [null, 'tv_auto', 'keep', ...state.hardware.audio_outputs.map((a) => a.id)];
    const vrrChoices = [null, true, false];

    return [
      {
        group: 'Image & Fréquence de ce jeu',
        label: 'Résolution Windows avant le lancement',
        value: ov.resolution == null ? `Par défaut (${formatRes(gp.resolution)})` : formatRes(ov.resolution),
        mono: true,
        step: (d) => {
          ov.resolution = cycleOption(resChoices, ov.resolution, d);
        }
      },
      {
        label: 'Fréquence de rafraîchissement (Hz)',
        value: ov.refresh_hz == null ? `Par défaut (${formatHz(gp.refresh_hz)})` : `${ov.refresh_hz} Hz`,
        mono: true,
        step: (d) => {
          ov.refresh_hz = cycleOption(hzChoices, ov.refresh_hz, d);
        }
      },
      {
        label: 'HDR Windows pour ce jeu',
        value:
          ov.hdr_mode == null
            ? `Par défaut (${formatHdr(gp.hdr_mode)})`
            : ov.hdr_mode === 'on'
              ? 'Oui (Activer HDR10)'
              : ov.hdr_mode === 'off'
                ? 'Non (Forcer SDR)'
                : 'Ne pas modifier',
        step: (d) => {
          ov.hdr_mode = cycleOption(hdrChoices, ov.hdr_mode, d);
        }
      },
      {
        group: 'Son & Fluidité',
        label: 'Sortie audio dédiée',
        value:
          ov.audio_device_id == null
            ? `Par défaut (${findAudioName(gp.audio_device_id)})`
            : findAudioName(ov.audio_device_id),
        step: (d) => {
          ov.audio_device_id = cycleOption(audioChoices, ov.audio_device_id, d);
        }
      },
      {
        label: 'Priorité faible latence / VRR plein écran',
        value:
          ov.vrr_fullscreen_hint == null
            ? 'Auto'
            : ov.vrr_fullscreen_hint
              ? 'Oui'
              : 'Non',
        step: (d) => {
          ov.vrr_fullscreen_hint = cycleOption(vrrChoices, ov.vrr_fullscreen_hint, d);
        }
      },
      {
        group: 'Réinitialisation',
        label: 'Rétablir tous les réglages de ce jeu',
        value: 'Revenir au profil Télé global',
        step: () => {
          delete state.gameOverrides[game.id];
        }
      }
    ];
  }

  async function persistDrawerChange() {
    if (!hasTauri) return;
    try {
      if (state.drawerMode === 'global') {
        await invokeBackend('save_global_profile', { profile: state.globalProfile });
      } else if (state.drawerMode === 'game') {
        const cur = getVisibleItems()[state.selectedIndex];
        if (cur && cur.kind === 'game') {
          const ov = state.gameOverrides[cur.game.id] || {
            resolution: null,
            refresh_hz: null,
            hdr_mode: null,
            audio_device_id: null,
            vrr_fullscreen_hint: null
          };
          await invokeBackend('save_game_tv_override', {
            gameId: cur.game.id,
            overrideCfg: ov
          });
        }
      }
    } catch (err) {
      showToast(String(err), true);
    }
  }

  function renderDrawer() {
    const body = document.getElementById('drawerBody');
    let title = '';
    let sub = '';
    let rows = [];

    if (state.drawerMode === 'global') {
      title = 'Profil Télé & Boutons';
      sub = 'Réglages par défaut utilisés lors du passage du Bureau à la Télé. Sauvegardés automatiquement.';
      rows = getGlobalDrawerRows();
    } else if (state.drawerMode === 'game') {
      const cur = getVisibleItems()[state.selectedIndex];
      if (!cur || cur.kind !== 'game') return;
      title = `Réglages télé — ${cur.game.title}`;
      sub = 'Préparent Windows avant le lancement du jeu sans modifier le jeu (aucun risque anti-triche).';
      rows = getGameDrawerRows(cur.game);
    } else {
      return;
    }

    if (state.drawerRowIndex >= rows.length) {
      state.drawerRowIndex = rows.length - 1;
    }

    let html = `
      <div class="drawer-header">
        <h2 class="drawer-title">${escapeHtml(title)}</h2>
        <p class="drawer-sub">${escapeHtml(sub)}</p>
      </div>
      <div class="setting-list">
    `;

    rows.forEach((r, idx) => {
      if (r.group) {
        html += `<div class="setting-group-title">${escapeHtml(r.group)}</div>`;
      }
      html += `
        <button type="button" class="setting-row ${idx === state.drawerRowIndex ? 'focused-row' : ''}" data-row="${idx}">
          <div>
            <div class="setting-k">${escapeHtml(r.label)}</div>
            <div class="setting-v ${r.mono ? 'mono' : ''}">${escapeHtml(r.value)}</div>
          </div>
          <span class="stepper-arrows mono">‹ ›</span>
        </button>
      `;
    });

    html += `</div>`;

    if (state.drawerMode === 'global') {
      const hasKey = Boolean(state.globalProfile.steamgriddb_api_key);
      html += `
        <div class="setting-group-title">SteamGridDB (Fonds HD sans texte &amp; Jaquettes 16:9)</div>
        <div class="sgdb-input-box">
          <div class="setting-k">${hasKey ? 'Clé API active (enregistrée en local uniquement)' : 'Optionnel — clé gratuite sur steamgriddb.com/profile/preferences/api'}</div>
          <div class="sgdb-input-row">
            <input type="password" id="sgdbKeyInput" class="sgdb-input" placeholder="Coller votre clé API SteamGridDB" value="${escapeHtml(state.globalProfile.steamgriddb_api_key || '')}" />
            <button type="button" class="btn-secondary" style="height: 2.35rem; padding: 0 0.85rem; font-size: 0.8rem;" id="btnSaveSgdbKey">Enregistrer</button>
          </div>
        </div>
        <div class="sgdb-input-box" style="border-bottom: none;">
          <button type="button" class="btn-secondary" style="height: 2.45rem; justify-content: center; font-size: 0.82rem;" id="btnRelaunchSetup">
            Relancer l’assistant de choix de la Télé
          </button>
        </div>
      `;
    } else if (state.drawerMode === 'game' && state.globalProfile.steamgriddb_api_key) {
      html += `<div class="setting-group-title">Images SteamGridDB de ce jeu</div>`;
      if (state.sgdbPickerLoading) {
        html += `<div class="sgdb-input-box"><span class="setting-k">Recherche des fonds HD et jaquettes sur SteamGridDB…</span></div>`;
      } else if (state.sgdbPickerChoices) {
        const grids = (state.sgdbPickerChoices.grids || []).slice(0, 4);
        const heroes = (state.sgdbPickerChoices.heroes || []).slice(0, 4);
        html += `<div class="sgdb-input-box">`;
        if (heroes.length) {
          html += `<div class="setting-k">Fonds plein écran (Heroes)</div><div class="sgdb-grid-picker">` +
            heroes.map((h) => `<button type="button" class="sgdb-thumb-btn" data-sgdb-kind="hero" data-sgdb-url="${escapeHtml(h.url)}"><img src="${escapeHtml(h.thumb)}" alt="" /></button>`).join('') +
            `</div>`;
        }
        if (grids.length) {
          html += `<div class="setting-k" style="margin-top:0.5rem;">Vignettes 16:9 (Grids)</div><div class="sgdb-grid-picker">` +
            grids.map((g) => `<button type="button" class="sgdb-thumb-btn" data-sgdb-kind="grid" data-sgdb-url="${escapeHtml(g.url)}"><img src="${escapeHtml(g.thumb)}" alt="" /></button>`).join('') +
            `</div>`;
        }
        if (!heroes.length && !grids.length) {
          html += `<span class="setting-k">Aucune image trouvée sur SteamGridDB pour ce titre.</span>`;
        }
        html += `</div>`;
      } else {
        html += `
          <div class="sgdb-input-box">
            <button type="button" class="btn-secondary" style="height: 2.5rem; justify-content: center; font-size: 0.84rem;" id="btnLoadSgdbPicker">
              Changer la jaquette ou le fond HD (SteamGridDB)
            </button>
          </div>
        `;
      }
    }

    body.innerHTML = html;

    const btnSaveSgdb = document.getElementById('btnSaveSgdbKey');
    if (btnSaveSgdb) {
      btnSaveSgdb.onclick = async () => {
        const val = (document.getElementById('sgdbKeyInput').value || '').trim();
        state.globalProfile.steamgriddb_api_key = val || null;
        if (hasTauri) {
          try {
            await invokeBackend('save_steamgriddb_key', { apiKey: val });
            showToast(val ? 'Clé SteamGridDB enregistrée — téléchargement des fonds HD…' : 'Clé SteamGridDB effacée.');
            renderDrawer();
          } catch (err) {
            showToast(String(err), true);
          }
        } else {
          showToast('Clé enregistrée (mode aperçu).');
          renderDrawer();
        }
      };
    }

    const btnRelaunchSetup = document.getElementById('btnRelaunchSetup');
    if (btnRelaunchSetup) {
      btnRelaunchSetup.onclick = () => {
        closeDrawer();
        openSetupWizard();
      };
    }

    const btnLoadPicker = document.getElementById('btnLoadSgdbPicker');
    if (btnLoadPicker) {
      btnLoadPicker.onclick = async () => {
        const cur = getVisibleItems()[state.selectedIndex];
        if (!cur || cur.kind !== 'game' || !hasTauri) return;
        state.sgdbPickerLoading = true;
        renderDrawer();
        try {
          state.sgdbPickerChoices = await invokeBackend('list_sgdb_artworks', { gameId: cur.game.id });
        } catch (err) {
          showToast(String(err), true);
        } finally {
          state.sgdbPickerLoading = false;
          renderDrawer();
        }
      };
    }

    body.querySelectorAll('[data-sgdb-url]').forEach((thumbBtn) => {
      thumbBtn.onclick = async () => {
        const cur = getVisibleItems()[state.selectedIndex];
        if (!cur || cur.kind !== 'game' || !hasTauri) return;
        const kind = thumbBtn.getAttribute('data-sgdb-kind');
        const url = thumbBtn.getAttribute('data-sgdb-url');
        try {
          showToast('Téléchargement de l’image choisie…');
          await invokeBackend('apply_sgdb_artwork', { gameId: cur.game.id, kind, url });
          showToast(kind === 'hero' ? 'Fond HD mis à jour.' : 'Jaquette 16:9 mise à jour.');
        } catch (err) {
          showToast(String(err), true);
        }
      };
    });

    body.querySelectorAll('.setting-row').forEach((btn) => {
      btn.addEventListener('click', async () => {
        const idx = Number(btn.getAttribute('data-row'));
        state.drawerRowIndex = idx;
        rows[idx].step(1);
        await persistDrawerChange();
        refreshGlyphs();
        renderStage();
        renderDrawer();
      });
    });

    const focusedEl = body.querySelector('.setting-row.focused-row');
    if (focusedEl) {
      focusedEl.scrollIntoView({ behavior: 'smooth', block: 'nearest' });
    }
  }

  async function stepDrawerRow(delta) {
    const rows =
      state.drawerMode === 'global'
        ? getGlobalDrawerRows()
        : state.drawerMode === 'game'
          ? getGameDrawerRows(getVisibleItems()[state.selectedIndex].game)
          : [];
    if (!rows.length) return;
    rows[state.drawerRowIndex].step(delta);
    await persistDrawerChange();
    refreshGlyphs();
    renderStage();
    renderDrawer();
  }

  function moveDrawerFocus(delta) {
    const count = document.querySelectorAll('#drawerBody .setting-row').length;
    if (!count) return;
    state.drawerRowIndex = (state.drawerRowIndex + delta + count) % count;
    renderDrawer();
  }

  function switchStoreFilter(delta) {
    const idx = STORE_FILTERS.indexOf(state.activeFilter);
    state.activeFilter = STORE_FILTERS[(idx + delta + STORE_FILTERS.length) % STORE_FILTERS.length];
    state.selectedIndex = 0;
    renderStage();
  }

  async function toggleFullscreenWindow() {
    if (hasTauri && window.__TAURI__.window) {
      try {
        const win = window.__TAURI__.window.getCurrentWindow();
        const isFs = await win.isFullscreen();
        await win.setFullscreen(!isFs);
        document.getElementById('btnFullscreen').textContent = !isFs ? 'Fenêtré' : 'Plein écran';
        return;
      } catch (_) {}
    }
    if (!document.fullscreenElement) {
      document.documentElement.requestFullscreen().catch(() => {});
    } else {
      document.exitFullscreen().catch(() => {});
    }
  }

  async function toggleTvModeHardware() {
    if (!hasTauri) {
      state.tvStatus.tv_mode_active = !state.tvStatus.tv_mode_active;
      renderStage();
      showToast(state.tvStatus.tv_mode_active ? 'Mode Télé activé (aperçu)' : 'Bureau restauré (aperçu)');
      return;
    }
    try {
      if (state.tvStatus.tv_mode_active) {
        const status = await invokeBackend('restore_desktop_now');
        state.tvStatus = status;
        renderStage();
        showToast(status.last_actions.join(' · ') || 'Bureau restauré.');
      } else {
        const status = await invokeBackend('activate_tv_mode');
        state.tvStatus = status;
        renderStage();
        showToast(status.last_actions.join(' · ') || 'Mode Télé activé.');
      }
    } catch (err) {
      showToast(String(err), true);
    }
  }

  async function minimizeToDesktop() {
    if (hasTauri) {
      try {
        await invokeBackend('hide_to_tray');
        return;
      } catch (_) {}
    }
    showToast('Mis en veille dans la barre des tâches');
  }

  async function rescanAllStores() {
    if (!hasTauri) {
      showToast('Aperçu navigateur : détection active dans l’application Windows');
      return;
    }
    try {
      showToast('Analyse des jeux Steam, Epic Games, Xbox et GOG…');
      const payload = await invokeBackend('rescan_library');
      applyBootstrap(payload);
      showToast(`${state.games.length} jeux installés détectés.`);
    } catch (err) {
      showToast(String(err), true);
    }
  }

  /* =========================================================
     ASSISTANT PREMIÈRE UTILISATION (1 SEULE FOIS)
     ========================================================= */

  function openSetupWizard() {
    state.setupOpen = true;
    state.setupStep = 0;
    state.setupFocusIndex = 0;
    renderSetupWizard();
    document.getElementById('setupModal').classList.add('open');
  }

  function closeSetupWizard() {
    state.setupOpen = false;
    document.getElementById('setupModal').classList.remove('open');
  }

  function getSetupStepChoices() {
    const gp = state.globalProfile;
    if (state.setupStep === 0) {
      return state.hardware.displays.map((d) => ({
        title: d.label,
        sub: `${d.current_width}×${d.current_height} · ${d.current_hz} Hz`,
        badge: d.is_active ? (d.is_primary ? 'Principal' : 'Actif') : 'Déconnecté / Virtuel',
        badgeOk: !d.is_active,
        apply: () => {
          gp.target_display = d.id;
          gp.target_display_name = d.name;
          state.setupStep = 1;
          state.setupFocusIndex = 0;
        }
      }));
    }
    if (state.setupStep === 1) {
      return availableResolutions().map((r) => ({
        title: formatRes(r),
        sub: r === '3840x2160' ? '4K Ultra HD' : r === '2560x1440' ? 'QHD 1440p' : r === '1920x1080' ? 'Full HD 1080p' : 'Laisser la résolution par défaut',
        badge: gp.resolution === r ? 'Sélectionné' : '',
        badgeOk: gp.resolution === r,
        apply: () => {
          gp.resolution = r;
          state.setupStep = 2;
          state.setupFocusIndex = 0;
        }
      }));
    }
    if (state.setupStep === 2) {
      return availableRefreshRates().map((hz) => ({
        title: hz === 0 ? 'Fréquence native de la télé' : `${hz} Hz`,
        sub: hz >= 120 ? 'Très fluide (HDMI 2.1 / Écran rapide)' : hz === 60 ? 'Standard téléviseur' : 'Fréquence supportée',
        badge: gp.refresh_hz === hz ? 'Sélectionné' : '',
        badgeOk: gp.refresh_hz === hz,
        apply: () => {
          gp.refresh_hz = hz;
          state.setupStep = 3;
          state.setupFocusIndex = 0;
        }
      }));
    }
    if (state.setupStep === 3) {
      return [
        {
          title: 'Oui — Activer le HDR',
          sub: 'Active automatiquement HDR10 sur la télé et le recoupe au retour bureau',
          badge: 'Recommandé OLED',
          badgeOk: true,
          apply: () => {
            gp.hdr_mode = 'on';
            state.setupStep = 4;
            state.setupFocusIndex = 0;
          }
        },
        {
          title: 'Non — Rester en SDR',
          sub: 'Force le mode SDR standard sur la télé',
          badge: '',
          badgeOk: false,
          apply: () => {
            gp.hdr_mode = 'off';
            state.setupStep = 4;
            state.setupFocusIndex = 0;
          }
        },
        {
          title: 'Ne pas modifier',
          sub: 'Garde le réglage HDR actuel de Windows',
          badge: '',
          badgeOk: false,
          apply: () => {
            gp.hdr_mode = 'keep';
            state.setupStep = 4;
            state.setupFocusIndex = 0;
          }
        }
      ];
    }
    if (state.setupStep === 4) {
      const audioChoices = state.hardware.audio_outputs.map((a) => ({
        title: a.name,
        sub: a.is_default ? 'Sortie Windows actuelle par défaut' : 'Sortie audio détectée sur ce PC',
        badge: gp.audio_device_id === a.id ? 'Sélectionné' : (a.is_default ? 'Actuel' : ''),
        badgeOk: gp.audio_device_id === a.id,
        apply: () => {
          gp.audio_device_id = a.id;
          state.setupStep = 5;
          state.setupFocusIndex = 0;
        }
      }));
      audioChoices.unshift({
        title: 'Son de la télé (automatique)',
        sub: 'Vesper trouve la sortie de votre télé dès qu’elle s’allume, même si elle est éteinte maintenant',
        badge: gp.audio_device_id === 'tv_auto' ? 'Sélectionné' : 'Recommandé',
        badgeOk: true,
        apply: () => {
          gp.audio_device_id = 'tv_auto';
          state.setupStep = 5;
          state.setupFocusIndex = 0;
        }
      });
      audioChoices.push({
        title: 'Ne pas changer le son',
        sub: 'Garde la sortie audio actuelle de Windows',
        badge: gp.audio_device_id === 'keep' ? 'Sélectionné' : '',
        badgeOk: gp.audio_device_id === 'keep',
        apply: () => {
          gp.audio_device_id = 'keep';
          state.setupStep = 5;
          state.setupFocusIndex = 0;
        }
      });
      return audioChoices;
    }
    return [
      {
        title: 'Passer sur la Télé maintenant',
        sub: 'Enregistre ces choix et bascule immédiatement l’affichage sur votre Télé',
        badge: '1 clic',
        badgeOk: true,
        apply: async () => {
          gp.setup_completed = true;
          if (hasTauri) {
            await invokeBackend('save_global_profile', { profile: gp }).catch(() => {});
          }
          closeSetupWizard();
          renderStage();
          await toggleTvModeHardware();
        }
      },
      {
        title: 'Enregistrer et rester sur cet écran',
        sub: 'Vous n’aurez plus besoin d’ouvrir les réglages : cliquez sur « Passer sur la Télé » quand vous voudrez',
        badge: '',
        badgeOk: false,
        apply: async () => {
          gp.setup_completed = true;
          if (hasTauri) {
            await invokeBackend('save_global_profile', { profile: gp }).catch(() => {});
          }
          closeSetupWizard();
          renderStage();
          showToast('Profil Télé enregistré. Vous pouvez basculer en 1 clic à tout moment.');
        }
      }
    ];
  }

  function renderSetupWizard() {
    const body = document.getElementById('setupBody');
    const choices = getSetupStepChoices();
    if (state.setupFocusIndex >= choices.length) {
      state.setupFocusIndex = Math.max(0, choices.length - 1);
    }

    const titles = [
      ['Étape 1 sur 5', 'Quel est l’écran de votre Télé ?', 'Tous vos écrans Windows apparaissent ici, y compris les écrans virtuels ou actuellement déconnectés.'],
      ['Étape 2 sur 5', 'Quelle résolution sur la Télé ?', 'Sera appliquée automatiquement à chaque passage Bureau → Télé.'],
      ['Étape 3 sur 5', 'Quelle fréquence (Hz) ?', 'Choisissez le taux de rafraîchissement souhaité sur votre Télé.'],
      ['Étape 4 sur 5', 'Activer le HDR sur la Télé ?', 'Vous pourrez toujours ajuster ce choix jeu par jeu plus tard si besoin.'],
      ['Étape 5 sur 5', 'Quelle sortie audio pour la Télé ?', 'Vesper basculera automatiquement le son sur cette sortie puis remettra votre casque/enceintes au retour bureau.'],
      ['Configuration terminée', 'Votre passage Bureau → Télé est prêt', `${(findDisplay(state.globalProfile.target_display) || {}).label || 'Télé'} · ${formatRes(state.globalProfile.resolution)} · ${formatHz(state.globalProfile.refresh_hz)} · ${formatHdr(state.globalProfile.hdr_mode)} · ${findAudioName(state.globalProfile.audio_device_id)}`]
    ];
    const [prog, heading, sub] = titles[state.setupStep] || titles[0];

    let html = `
      <div>
        <div class="setup-progress mono">${escapeHtml(prog)}</div>
        <h2 class="setup-title">${escapeHtml(heading)}</h2>
        <p class="setup-sub">${escapeHtml(sub)}</p>
      </div>
      <div class="setup-options">
    `;

    choices.forEach((c, idx) => {
      html += `
        <button type="button" class="setup-choice ${idx === state.setupFocusIndex ? 'focused-row' : ''}" data-sidx="${idx}">
          <div>
            <div style="font-weight: 600; font-size: 0.94rem;">${escapeHtml(c.title)}</div>
            <div style="font-size: 0.78rem; color: var(--ink-muted); margin-top: 0.15rem;">${escapeHtml(c.sub)}</div>
          </div>
          ${c.badge ? `<span class="setup-badge ${c.badgeOk ? 'ok' : ''}">${escapeHtml(c.badge)}</span>` : ''}
        </button>
      `;
    });

    html += `</div><div class="setup-footer">`;
    if (state.setupStep > 0) {
      html += `<button type="button" class="btn-secondary" style="height: 2.4rem; font-size: 0.82rem;" id="btnSetupPrev">Retour</button>`;
    } else {
      html += `<button type="button" class="btn-secondary" style="height: 2.4rem; font-size: 0.82rem;" id="btnSetupRefreshDisplays">Actualiser les écrans</button>`;
    }
    html += `<span class="mono" style="font-size: 0.74rem; color: var(--ink-muted);">↑↓ Choisir · A / Entrée Valider</span></div>`;

    body.innerHTML = html;

    body.querySelectorAll('.setup-choice').forEach((btn) => {
      btn.onclick = async () => {
        const idx = Number(btn.getAttribute('data-sidx'));
        state.setupFocusIndex = idx;
        await choices[idx].apply();
        if (state.setupOpen) renderSetupWizard();
      };
    });

    const prevBtn = document.getElementById('btnSetupPrev');
    if (prevBtn) {
      prevBtn.onclick = () => {
        state.setupStep = Math.max(0, state.setupStep - 1);
        state.setupFocusIndex = 0;
        renderSetupWizard();
      };
    }

    const refBtn = document.getElementById('btnSetupRefreshDisplays');
    if (refBtn) {
      refBtn.onclick = async () => {
        await rescanAllStores();
        renderSetupWizard();
      };
    }
  }

  /* Routeur d'action manette unifié (appelé par Rust `vesper://pad` ET en secours par Web Gamepad API) */
  function dispatchControllerAction(action, brand) {
    const now = performance.now();
    if (brand && state.detectedPadBrand !== brand) {
      state.detectedPadBrand = brand;
      refreshGlyphs();
    }
    if (action === 'connected') return;

    // Évite tout double déclenchement si Rust et WebView2 captent le même bouton simultanément
    if (now - state.lastInputStamp < 85) return;
    state.lastInputStamp = now;

    if (state.setupOpen) {
      const choices = getSetupStepChoices();
      if (action === 'down' && choices.length) {
        state.setupFocusIndex = (state.setupFocusIndex + 1) % choices.length;
        renderSetupWizard();
      } else if (action === 'up' && choices.length) {
        state.setupFocusIndex = (state.setupFocusIndex - 1 + choices.length) % choices.length;
        renderSetupWizard();
      } else if (action === 'confirm' && choices[state.setupFocusIndex]) {
        Promise.resolve(choices[state.setupFocusIndex].apply()).then(() => {
          if (state.setupOpen) renderSetupWizard();
        });
      } else if (action === 'cancel' && state.setupStep > 0) {
        state.setupStep -= 1;
        state.setupFocusIndex = 0;
        renderSetupWizard();
      }
      return;
    }

    if (state.drawerMode) {
      if (action === 'cancel' || action === 'menu') closeDrawer();
      else if (action === 'down') moveDrawerFocus(1);
      else if (action === 'up') moveDrawerFocus(-1);
      else if (action === 'right' || action === 'confirm') stepDrawerRow(1);
      else if (action === 'left') stepDrawerRow(-1);
      return;
    }

    const items = getVisibleItems();
    if (action === 'menu') openDrawer('global');
    else if (action === 'lb') switchStoreFilter(-1);
    else if (action === 'rb') switchStoreFilter(1);
    else if (action === 'right' && items.length) {
      state.selectedIndex = (state.selectedIndex + 1) % items.length;
      renderStage();
    } else if (action === 'left' && items.length) {
      state.selectedIndex = (state.selectedIndex - 1 + items.length) % items.length;
      renderStage();
    } else if (action === 'confirm') activatePrimaryAction();
    else if (action === 'north') openDrawer('game');
    else if (action === 'west') triggerPlaynite();
    else if (action === 'cancel') minimizeToDesktop();
  }

  function bindEvents() {
    document.getElementById('btnOpenGlobalTv').onclick = () => openDrawer('global');
    document.getElementById('btnGlobalTvSettings').onclick = () => openDrawer('global');
    document.getElementById('footGlobalSettings').onclick = () => openDrawer('global');

    document.getElementById('btnGameTvSettings').onclick = () => openDrawer('game');
    document.getElementById('footGameSettings').onclick = () => openDrawer('game');

    document.getElementById('btnCloseDrawer').onclick = closeDrawer;
    document.getElementById('drawerScrim').onclick = closeDrawer;

    document.getElementById('btnPlay').onclick = activatePrimaryAction;
    document.getElementById('footPlay').onclick = activatePrimaryAction;
    document.getElementById('footPlaynite').onclick = triggerPlaynite;
    document.getElementById('footMinimize').onclick = minimizeToDesktop;

    document.getElementById('btnRescan').onclick = rescanAllStores;
    document.getElementById('btnFullscreen').onclick = toggleFullscreenWindow;
    document.getElementById('btnToggleTvMode').onclick = toggleTvModeHardware;
    document.getElementById('btnRecoverDesktop').onclick = async () => {
      if (!hasTauri) return;
      try {
        state.tvStatus = await invokeBackend('restore_desktop_now');
        renderStage();
        showToast('État du bureau restauré.');
      } catch (err) {
        showToast(String(err), true);
      }
    };

    document.getElementById('btnCyclePadStyle').onclick = async () => {
      state.globalProfile.button_style = cycleOption(
        BUTTON_STYLE_MODES,
        state.globalProfile.button_style,
        1
      );
      refreshGlyphs();
      if (hasTauri) {
        await invokeBackend('save_global_profile', { profile: state.globalProfile }).catch(() => {});
      }
      if (state.drawerMode === 'global') renderDrawer();
    };

    document.querySelectorAll('#storeTabs .store-tab').forEach((btn) => {
      btn.addEventListener('click', () => {
        state.activeFilter = btn.getAttribute('data-filter');
        state.selectedIndex = 0;
        renderStage();
      });
    });

    window.addEventListener('keydown', (e) => {
      if (document.activeElement && document.activeElement.tagName === 'INPUT') {
        if (e.key === 'Escape') {
          document.activeElement.blur();
          closeDrawer();
        }
        return;
      }
      if (e.key === 'F11') {
        e.preventDefault();
        toggleFullscreenWindow();
        return;
      }

      if (state.setupOpen) {
        const choices = getSetupStepChoices();
        if (e.key === 'ArrowDown' && choices.length) {
          e.preventDefault();
          state.setupFocusIndex = (state.setupFocusIndex + 1) % choices.length;
          renderSetupWizard();
        } else if (e.key === 'ArrowUp' && choices.length) {
          e.preventDefault();
          state.setupFocusIndex = (state.setupFocusIndex - 1 + choices.length) % choices.length;
          renderSetupWizard();
        } else if ((e.key === 'Enter' || e.key === ' ') && choices[state.setupFocusIndex]) {
          e.preventDefault();
          Promise.resolve(choices[state.setupFocusIndex].apply()).then(() => {
            if (state.setupOpen) renderSetupWizard();
          });
        } else if ((e.key === 'Escape' || e.key === 'Backspace') && state.setupStep > 0) {
          e.preventDefault();
          state.setupStep -= 1;
          state.setupFocusIndex = 0;
          renderSetupWizard();
        }
        return;
      }

      if (state.drawerMode) {
        if (e.key === 'Escape' || e.key.toLowerCase() === 'b' || e.key === 'Backspace') {
          e.preventDefault();
          closeDrawer();
        } else if (e.key === 'ArrowDown') {
          e.preventDefault();
          moveDrawerFocus(1);
        } else if (e.key === 'ArrowUp') {
          e.preventDefault();
          moveDrawerFocus(-1);
        } else if (e.key === 'ArrowRight' || e.key === 'Enter' || e.key === ' ') {
          e.preventDefault();
          stepDrawerRow(1);
        } else if (e.key === 'ArrowLeft') {
          e.preventDefault();
          stepDrawerRow(-1);
        }
        return;
      }

      const items = getVisibleItems();
      if (e.key === 'ArrowRight' && items.length) {
        e.preventDefault();
        state.selectedIndex = (state.selectedIndex + 1) % items.length;
        renderStage();
      } else if (e.key === 'ArrowLeft' && items.length) {
        e.preventDefault();
        state.selectedIndex = (state.selectedIndex - 1 + items.length) % items.length;
        renderStage();
      } else if (e.key.toLowerCase() === 'q' || e.key === '[') {
        switchStoreFilter(-1);
      } else if (e.key.toLowerCase() === 'e' || e.key === ']') {
        switchStoreFilter(1);
      } else if (e.key === 'Enter') {
        e.preventDefault();
        activatePrimaryAction();
      } else if (e.key.toLowerCase() === 'y') {
        openDrawer('game');
      } else if (e.key.toLowerCase() === 'x') {
        triggerPlaynite();
      } else if (e.key === 'Tab' || e.key.toLowerCase() === 'm') {
        e.preventDefault();
        openDrawer('global');
      } else if (e.key === 'Escape' || e.key.toLowerCase() === 'b') {
        minimizeToDesktop();
      }
    });

    // Écoute des événements natifs envoyés par Rust (manettes & jaquettes téléchargées en tâche de fond)
    if (hasTauri && window.__TAURI__.event) {
      window.__TAURI__.event.listen('vesper://pad', (ev) => {
        if (ev && ev.payload) {
          dispatchControllerAction(ev.payload.action, ev.payload.brand);
        }
      });

      window.__TAURI__.event.listen('vesper://cover-ready', (ev) => {
        if (!ev || !ev.payload) return;
        const { game_id, cover_data_url, hero_data_url } = ev.payload;
        const target = state.games.find((g) => g.id === game_id);
        if (target) {
          if (cover_data_url) target.cover_data_url = cover_data_url;
          if (hero_data_url) target.hero_data_url = hero_data_url;
          renderStage();
        }
      });

      window.__TAURI__.event.listen('vesper://tv-state', (ev) => {
        if (!ev || !ev.payload) return;
        state.tvStatus = ev.payload;
        renderStage();
        if (ev.payload.last_actions && ev.payload.last_actions.length) {
          showToast(ev.payload.last_actions[0]);
        }
      });
    }
  }

  /* Boucle Web Gamepad API conservée uniquement pour l'aperçu hors Tauri */
  const gpPrev = {};
  function pollBrowserGamepadFallback() {
    if (!hasTauri) {
      const pads = navigator.getGamepads ? navigator.getGamepads() : [];
      const pad = pads && (pads[0] || pads[1] || pads[2] || pads[3]);
      if (pad) {
        const idLow = (pad.id || '').toLowerCase();
        const brand =
          idLow.includes('054c') || idLow.includes('dualsense') || idLow.includes('dualshock') || idLow.includes('playstation')
            ? 'playstation'
            : 'xbox';
        const b = pad.buttons;
        const axX = pad.axes[0] || 0;
        const axY = pad.axes[1] || 0;
        const cur = {
          confirm: Boolean(b[0] && b[0].pressed),
          cancel: Boolean(b[1] && b[1].pressed),
          west: Boolean(b[2] && b[2].pressed),
          north: Boolean(b[3] && b[3].pressed),
          lb: Boolean(b[4] && b[4].pressed),
          rb: Boolean(b[5] && b[5].pressed),
          menu: Boolean((b[9] && b[9].pressed) || (b[16] && b[16].pressed)),
          up: Boolean((b[12] && b[12].pressed) || axY < -0.55),
          down: Boolean((b[13] && b[13].pressed) || axY > 0.55),
          left: Boolean((b[14] && b[14].pressed) || axX < -0.55),
          right: Boolean((b[15] && b[15].pressed) || axX > 0.55)
        };
        Object.keys(cur).forEach((k) => {
          if (cur[k] && !gpPrev[k]) dispatchControllerAction(k, brand);
          gpPrev[k] = cur[k];
        });
      }
      requestAnimationFrame(pollBrowserGamepadFallback);
    }
  }

  function applyBootstrap(payload) {
    if (!payload) return;
    if (payload.library) {
      state.games = payload.library.games || [];
      state.stores = payload.library.stores || [];
      state.playniteInstalled = Boolean(payload.library.playnite_installed);
      state.playnitePath = payload.library.playnite_path || null;
    }
    if (payload.hardware) {
      if (Array.isArray(payload.hardware.displays) && payload.hardware.displays.length) {
        state.hardware.displays = payload.hardware.displays;
      }
      if (Array.isArray(payload.hardware.audio_outputs) && payload.hardware.audio_outputs.length) {
        state.hardware.audio_outputs = payload.hardware.audio_outputs;
      }
      state.hardware.xinput_controllers = payload.hardware.xinput_controllers || 0;
    }
    if (payload.settings) {
      if (payload.settings.global_profile) {
        state.globalProfile = Object.assign(state.globalProfile, payload.settings.global_profile);
      }
      state.gameOverrides = payload.settings.game_overrides || {};
    }
    if (payload.tv_status) {
      state.tvStatus = payload.tv_status;
    }
    refreshGlyphs();
    renderStage();
    if (!state.globalProfile.setup_completed && !state.setupOpen) {
      openSetupWizard();
    }
  }

  async function init() {
    updateClock();
    setInterval(updateClock, 15000);
    bindEvents();
    refreshGlyphs();

    if (hasTauri) {
      try {
        const payload = await invokeBackend('get_bootstrap_state');
        applyBootstrap(payload);
      } catch (err) {
        showToast(`Erreur au chargement : ${err}`, true);
        renderStage();
      }
    } else {
      state.games = BROWSER_DEMO_GAMES;
      state.stores = [
        { id: 'steam', name: 'Steam', count: 3 },
        { id: 'epic', name: 'Epic Games', count: 1 },
        { id: 'xbox', name: 'Xbox', count: 1 },
        { id: 'gog', name: 'GOG', count: 1 }
      ];
      state.playniteInstalled = true;
      renderStage();
      requestAnimationFrame(pollBrowserGamepadFallback);
    }
  }

  init();
})();

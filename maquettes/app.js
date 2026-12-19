/* Vesper — Maquette TV & Bascule Bureau ↔ Télé */
(function () {
  'use strict';

  const RES = ['3840×2160', '2560×1440', '1920×1080'];
  const HZ = ['60 Hz · HDR Auto', '120 Hz · HDR Auto', '120 Hz · SDR'];
  const AUDIO = ['Son HDMI', 'Casque sans-fil', 'Streaming Moonlight'];

  const ITEMS = [
    {
      id: 'elden',
      title: 'Elden Ring',
      store: 'Steam',
      last: 'Hier soir',
      img: 'assets/game_elden.jpg',
      res: 0,
      hz: 0,
      audio: 0,
      note: 'Prépare l’affichage et le son Windows avant le lancement, puis remet votre bureau à l’identique à la fermeture.'
    },
    {
      id: 'cyber',
      title: 'Cyberpunk 2077',
      store: 'Steam',
      last: 'Il y a 2 jours',
      img: 'assets/game_cyber.jpg',
      res: 1,
      hz: 1,
      audio: 0,
      note: 'Passe Windows en 1440p 120 Hz HDR avant le jeu pour garder une cadence stable sur la télé.'
    },
    {
      id: 'alan',
      title: 'Alan Wake 2',
      store: 'Epic',
      last: 'Il y a 3 jours',
      img: 'assets/game_alan.jpg',
      res: 1,
      hz: 0,
      audio: 1,
      note: 'Jeu Epic détecté automatiquement : bascule le son sur votre casque sans-fil pour les sessions tardives.'
    },
    {
      id: 'hades',
      title: 'Hades II',
      store: 'Steam',
      last: 'Aujourd’hui',
      img: 'assets/game_hades.jpg',
      res: 0,
      hz: 2,
      audio: 0,
      note: '4K natif 120 Hz en SDR. À la sortie du jeu, la manette garde le focus sans clavier.'
    },
    {
      id: 'rocket',
      title: 'Rocket League',
      store: 'Epic',
      last: 'Samedi',
      img: 'assets/game_rocket.jpg',
      res: 0,
      hz: 2,
      audio: 0,
      note: 'Aucune injection dans le processus du jeu : compatible avec tous les systèmes anti-triche.'
    },
    {
      id: 'bg3',
      title: 'Baldur’s Gate 3',
      store: 'Steam',
      last: 'Dimanche',
      img: 'assets/game_bg3.jpg',
      res: 0,
      hz: 0,
      audio: 0,
      note: 'Coupe les notifications Windows et règle la sortie HDMI avant de démarrer.'
    },
    {
      id: 'playnite',
      isPlaynite: true,
      title: 'Ouvrir Playnite',
      store: 'Passerelle',
      last: 'Toute votre bibliothèque',
      img: 'assets/game_elden.jpg',
      res: 0,
      hz: 1,
      audio: 0,
      note: 'Garde l’écran et le son de la télé actifs pendant que vous utilisez Playnite, puis restaure votre bureau dès sa fermeture.'
    }
  ];

  const GLYPHS = {
    xbox: { name: 'Xbox', a: 'A', b: 'B', x: 'X', y: 'Y' },
    ps: { name: 'PS', a: '✕', b: '○', x: '□', y: '△' }
  };

  const state = {
    idx: 0,
    pad: 'xbox',
    bgToggle: false,
    drawerMode: null, // 'game' | 'tv' | null
    simOpen: false,
    simTab: 'desktop', // 'desktop' | 'switching' | 'running' | 'restored' | 'setup' | 'offer'
    crashMode: false,
    hdmiError: false,
    streamMode: false,
    wizStep: 0,
    wizTv: 'Télé Salon HDMI 2.1 (4K 120 Hz)',
    wizAudio: 'Son HDMI (Télé / Ampli)',
    wizStart: 'Mes 6 derniers jeux (Steam et Epic)'
  };

  function updateClock() {
    const d = new Date();
    document.getElementById('clock').textContent =
      `${String(d.getHours()).padStart(2, '0')}:${String(d.getMinutes()).padStart(2, '0')}`;
  }

  function renderGlyphs() {
    const g = GLYPHS[state.pad];
    document.getElementById('btnTogglePad').textContent = g.name;
    document.querySelectorAll('[data-g]').forEach((el) => {
      el.textContent = g[el.getAttribute('data-g')] || '';
    });
  }

  function swapBackdrop(src) {
    const a = document.getElementById('bgA');
    const b = document.getElementById('bgB');
    const next = state.bgToggle ? a : b;
    const prev = state.bgToggle ? b : a;
    if (prev.getAttribute('src') === src && prev.classList.contains('active')) return;
    next.src = src;
    next.classList.add('active');
    prev.classList.remove('active');
    state.bgToggle = !state.bgToggle;
  }

  function renderTopStatus() {
    const item = ITEMS[state.idx];
    const dot = document.getElementById('statusDot');
    const summary = document.getElementById('statusSummary');
    const audioEl = document.getElementById('statusAudio');
    const err = document.getElementById('hdmiErrorBanner');

    dot.classList.toggle('error', state.hdmiError);
    err.classList.toggle('visible', state.hdmiError);

    if (state.hdmiError) {
      summary.innerHTML = 'Télé HDMI introuvable';
      audioEl.textContent = '· Mode secours actif';
    } else if (state.streamMode) {
      summary.innerHTML = 'Streaming Sunshine · <span class="mono">4K 60 Hz</span>';
      audioEl.textContent = '· Audio Moonlight · Bureau sauvegardé';
    } else {
      summary.innerHTML = `Télé Salon · <span class="mono">${RES[item.res]}</span>`;
      audioEl.textContent = `· ${AUDIO[item.audio]} · Bureau sauvegardé`;
    }
  }

  function renderStage() {
    const item = ITEMS[state.idx];
    swapBackdrop(item.img);
    renderTopStatus();

    document.getElementById('heroTitle').textContent = item.title;
    document.getElementById('heroStore').textContent = item.store;
    document.getElementById('heroLast').textContent = item.last;
    document.getElementById('heroPreset').textContent = item.isPlaynite
      ? 'Bascule écran + son maintenue pour Playnite'
      : `${RES[item.res]} · ${HZ[item.hz]} · ${state.streamMode ? 'Streaming Moonlight' : AUDIO[item.audio]}`;
    document.getElementById('heroNote').textContent = item.note;
    document.getElementById('btnPlayText').textContent = item.isPlaynite ? 'Ouvrir Playnite' : 'Jouer';
    document.getElementById('btnSettings').style.display = item.isPlaynite ? 'none' : 'inline-flex';
    document.getElementById('railPos').textContent = `${state.idx + 1} / ${ITEMS.length}`;

    const rail = document.getElementById('gameRail');
    rail.innerHTML = ITEMS.map((it, i) => {
      const sel = i === state.idx;
      if (it.isPlaynite) {
        return `
          <button type="button" class="poster playnite-tile ${sel ? 'selected' : ''}" data-i="${i}" role="option" aria-selected="${sel}">
            <div class="poster-info">
              <svg width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
                <rect x="3" y="3" width="7" height="7" rx="1.5"></rect>
                <rect x="14" y="3" width="7" height="7" rx="1.5"></rect>
                <rect x="3" y="14" width="7" height="7" rx="1.5"></rect>
                <rect x="14" y="14" width="7" height="7" rx="1.5"></rect>
              </svg>
              <div>
                <div class="poster-title">Ouvrir Playnite</div>
                <div class="poster-sub">Bibliothèque complète</div>
              </div>
            </div>
          </button>
        `;
      }
      return `
        <button type="button" class="poster ${sel ? 'selected' : ''}" data-i="${i}" role="option" aria-selected="${sel}">
          <img class="poster-img" src="${it.img}" alt="" />
          <div class="poster-shade"></div>
          <div class="poster-info">
            <div class="poster-title">${it.title}</div>
            <div class="poster-sub">${it.store} · ${RES[it.res].split('×')[1]}p</div>
          </div>
        </button>
      `;
    }).join('');

    rail.querySelectorAll('.poster').forEach((btn) => {
      btn.addEventListener('click', () => {
        const i = Number(btn.getAttribute('data-i'));
        if (state.idx === i) {
          openSim('running');
        } else {
          state.idx = i;
          renderStage();
        }
      });
    });

    const activeBtn = rail.querySelector('.poster.selected');
    if (activeBtn) {
      activeBtn.scrollIntoView({ behavior: 'smooth', block: 'nearest', inline: 'center' });
    }
  }

  /* Tiroir latéral : Réglages télé d'un jeu OU État de la bascule */
  function openDrawer(mode) {
    state.drawerMode = mode;
    renderDrawer();
    document.getElementById('drawerScrim').classList.add('open');
    document.getElementById('sideDrawer').classList.add('open');
  }

  function closeDrawer() {
    state.drawerMode = null;
    document.getElementById('drawerScrim').classList.remove('open');
    document.getElementById('sideDrawer').classList.remove('open');
  }

  function renderDrawer() {
    const body = document.getElementById('drawerBody');
    const item = ITEMS[state.idx];

    if (state.drawerMode === 'game') {
      body.innerHTML = `
        <div class="drawer-header">
          <div>
            <h2 class="drawer-title">Réglages télé — ${item.title}</h2>
            <p class="drawer-sub">Appliqués à Windows avant le lancement du jeu, puis annulés à la fermeture. Aucune modification dans le jeu.</p>
          </div>
        </div>
        <div class="setting-list">
          <button type="button" class="setting-row" data-cycle="res">
            <div>
              <div class="setting-k">Résolution Windows</div>
              <div class="setting-v mono">${RES[item.res]}</div>
            </div>
            <span class="setting-action">Changer</span>
          </button>
          <button type="button" class="setting-row" data-cycle="hz">
            <div>
              <div class="setting-k">Fréquence et HDR</div>
              <div class="setting-v mono">${HZ[item.hz]}</div>
            </div>
            <span class="setting-action">Changer</span>
          </button>
          <button type="button" class="setting-row" data-cycle="audio">
            <div>
              <div class="setting-k">Sortie audio</div>
              <div class="setting-v">${AUDIO[item.audio]}</div>
            </div>
            <span class="setting-action">Changer</span>
          </button>
        </div>
        <p class="drawer-sub" style="margin-top: 1.25rem;">
          Réglages distincts par jeu : inclus dans la version complète (12 € une fois, sans abonnement).
        </p>
      `;

      body.querySelectorAll('[data-cycle]').forEach((btn) => {
        btn.addEventListener('click', () => {
          const k = btn.getAttribute('data-cycle');
          if (k === 'res') item.res = (item.res + 1) % RES.length;
          if (k === 'hz') item.hz = (item.hz + 1) % HZ.length;
          if (k === 'audio') item.audio = (item.audio + 1) % AUDIO.length;
          renderDrawer();
          renderStage();
        });
      });
    } else if (state.drawerMode === 'tv') {
      body.innerHTML = `
        <div class="drawer-header">
          <div>
            <h2 class="drawer-title">État de la bascule</h2>
            <p class="drawer-sub">Votre configuration de bureau est sauvegardée sur disque et sera restaurée même après un plantage.</p>
          </div>
        </div>
        <div class="setting-list">
          <div class="setting-row">
            <div>
              <div class="setting-k">Bureau mémorisé</div>
              <div class="setting-v mono">2 écrans (1440p 165 Hz + 1080p) · Casque USB</div>
            </div>
            <span class="state-pill ok">Sauvé</span>
          </div>
          <button type="button" class="setting-row" id="drToggleStream">
            <div>
              <div class="setting-k">Mode de diffusion</div>
              <div class="setting-v">${state.streamMode ? 'Streaming Sunshine / Moonlight' : 'Câble HDMI direct'}</div>
            </div>
            <span class="setting-action">Basculer</span>
          </button>
          <button type="button" class="setting-row" id="drToggleErr">
            <div>
              <div class="setting-k">Simuler un câble HDMI absent</div>
              <div class="setting-v">${state.hdmiError ? 'Erreur affichée' : 'Signal normal'}</div>
            </div>
            <span class="setting-action">Tester</span>
          </button>
          <button type="button" class="setting-row" id="drRestoreNow">
            <div>
              <div class="setting-k">Fin de session</div>
              <div class="setting-v">Rendre le PC au bureau maintenant</div>
            </div>
            <span class="setting-action">Restaurer</span>
          </button>
        </div>
      `;

      document.getElementById('drToggleStream').onclick = () => {
        state.streamMode = !state.streamMode;
        if (state.streamMode) state.hdmiError = false;
        renderDrawer();
        renderStage();
      };
      document.getElementById('drToggleErr').onclick = () => {
        state.hdmiError = !state.hdmiError;
        renderDrawer();
        renderStage();
      };
      document.getElementById('drRestoreNow').onclick = () => {
        closeDrawer();
        state.crashMode = false;
        openSim('restored');
      };
    }
  }

  /* Fenêtre de simulation du cycle Bureau ↔ Télé (sans encombrer l'écran TV) */
  function openSim(tab) {
    closeDrawer();
    state.simOpen = true;
    state.simTab = tab;
    renderSim();
    document.getElementById('simModal').classList.add('open');
  }

  function closeSim() {
    state.simOpen = false;
    document.getElementById('simModal').classList.remove('open');
  }

  function renderSim() {
    document.querySelectorAll('#simTabs .sim-tab').forEach((b) => {
      b.classList.toggle('active', b.getAttribute('data-sim') === state.simTab);
    });

    const box = document.getElementById('simContent');
    const item = ITEMS[state.idx];

    if (state.simTab === 'desktop') {
      box.innerHTML = `
        <div>
          <h2 class="drawer-title">Avant la bascule : le PC est en mode Bureau</h2>
          <p class="drawer-sub">Un seul appui sur le bouton de la manette enregistre cet état puis envoie l'image et le son sur la télé.</p>
        </div>
        <div class="check-list">
          <div class="check-row"><span>Écrans actifs</span><span class="mono">27" 1440p 165 Hz + 24" 1080p</span></div>
          <div class="check-row"><span>Sortie audio</span><span class="mono">Casque USB Bureau · 68 %</span></div>
          <div class="check-row"><span>HDR Windows</span><span class="mono">Désactivé (SDR)</span></div>
        </div>
        <div style="display: flex; gap: 0.75rem; flex-wrap: wrap;">
          <button type="button" class="btn-play" id="simDoSwitch">Appuyer sur la manette — Passer sur la télé</button>
        </div>
      `;
      document.getElementById('simDoSwitch').onclick = () => {
        state.simTab = 'switching';
        renderSim();
        setTimeout(() => {
          if (state.simOpen && state.simTab === 'switching') closeSim();
        }, 1250);
      };
    } else if (state.simTab === 'switching') {
      box.innerHTML = `
        <div>
          <h2 class="drawer-title">Passage sur la télé en cours…</h2>
          <p class="drawer-sub">Sauvegarde de l'état bureau, bascule HDMI 4K 120 Hz et redirection audio.</p>
        </div>
        <div class="check-list">
          <div class="check-row"><span>Empreinte du bureau enregistrée sur disque</span><span class="state-pill ok">OK</span></div>
          <div class="check-row"><span>Télé Salon 3840×2160 · 120 Hz activée</span><span class="state-pill ok">OK</span></div>
          <div class="check-row"><span>Son Windows redirigé vers HDMI</span><span class="state-pill ok">OK</span></div>
        </div>
      `;
    } else if (state.simTab === 'running') {
      box.innerHTML = `
        <div>
          <h2 class="drawer-title">${item.isPlaynite ? 'Playnite est ouvert sur la télé' : `${item.title} est lancé sur la télé`}</h2>
          <p class="drawer-sub">
            ${item.isPlaynite
              ? 'Vesper reste en veille derrière Playnite pour restaurer le bureau dès que vous quittez.'
              : `Windows préparé avant le jeu (${RES[item.res]} · ${HZ[item.hz]} · ${AUDIO[item.audio]}). Rien n'est injecté dans le jeu.`}
          </p>
        </div>
        <div style="display: flex; gap: 0.75rem; flex-wrap: wrap;">
          <button type="button" class="btn-play" id="simExitOk">Quitter et revenir au bureau</button>
          <button type="button" class="btn-secondary danger" id="simExitCrash">Simuler un plantage du jeu</button>
          <button type="button" class="btn-secondary" id="simBackHome">Revenir aux 6 jeux</button>
        </div>
      `;
      document.getElementById('simExitOk').onclick = () => { state.crashMode = false; state.simTab = 'restored'; renderSim(); };
      document.getElementById('simExitCrash').onclick = () => { state.crashMode = true; state.simTab = 'restored'; renderSim(); };
      document.getElementById('simBackHome').onclick = closeSim;
    } else if (state.simTab === 'restored') {
      box.innerHTML = `
        <div>
          <h2 class="drawer-title">${state.crashMode ? 'Plantage détecté — Bureau restauré' : 'Bureau restauré à l’identique'}</h2>
          <p class="drawer-sub">
            ${state.crashMode
              ? 'Le processus de garde a constaté l’arrêt brutal du jeu et réappliqué votre configuration de départ.'
              : 'La télé est coupée et vos réglages de bureau sont revenus exactement comme avant la session.'}
          </p>
        </div>
        <div class="check-list">
          <div class="check-row"><span>2 écrans de bureau réactivés (1440p 165 Hz + 1080p)</span><span class="state-pill ok">Restauré</span></div>
          <div class="check-row"><span>HDR Windows recoupé (couleurs SDR normales)</span><span class="state-pill ok">Restauré</span></div>
          <div class="check-row"><span>Audio remis sur Casque USB Bureau (68 %)</span><span class="state-pill ok">Restauré</span></div>
        </div>
        <div>
          <button type="button" class="btn-play" id="simToTv">Revenir sur l’écran télé</button>
        </div>
      `;
      document.getElementById('simToTv').onclick = closeSim;
    } else if (state.simTab === 'setup') {
      if (state.wizStep === 0) {
        box.innerHTML = `
          <div>
            <h2 class="drawer-title">Mise en route sans clavier (1 sur 3)</h2>
            <p class="drawer-sub">Choisissez l’écran de votre téléviseur. Les autres écrans seront gardés comme votre bureau.</p>
          </div>
          <div class="setting-list">
            ${['Télé Salon HDMI 2.1 (4K 120 Hz)', 'Télé Chambre HDMI (1080p 60 Hz)', 'Streaming Sunshine / Moonlight'].map((o) =>
              `<button type="button" class="setting-row" data-w="${o}"><span class="setting-v">${o}</span><span class="setting-action">Choisir</span></button>`
            ).join('')}
          </div>
        `;
        box.querySelectorAll('[data-w]').forEach((b) => { b.onclick = () => { state.wizTv = b.getAttribute('data-w'); state.wizStep = 1; renderSim(); }; });
      } else if (state.wizStep === 1) {
        box.innerHTML = `
          <div>
            <h2 class="drawer-title">Mise en route sans clavier (2 sur 3)</h2>
            <p class="drawer-sub">Où envoyer le son lorsque la télé s’allume ?</p>
          </div>
          <div class="setting-list">
            ${['Son HDMI (Télé / Ampli)', 'Casque sans-fil du salon', 'Garder le son du PC'].map((o) =>
              `<button type="button" class="setting-row" data-w="${o}"><span class="setting-v">${o}</span><span class="setting-action">Choisir</span></button>`
            ).join('')}
          </div>
        `;
        box.querySelectorAll('[data-w]').forEach((b) => { b.onclick = () => { state.wizAudio = b.getAttribute('data-w'); state.wizStep = 2; renderSim(); }; });
      } else if (state.wizStep === 2) {
        box.innerHTML = `
          <div>
            <h2 class="drawer-title">Mise en route sans clavier (3 sur 3)</h2>
            <p class="drawer-sub">Que souhaitez-vous voir juste après la bascule ?</p>
          </div>
          <div class="setting-list">
            ${['Mes 6 derniers jeux (Steam et Epic)', 'Ouvrir directement Playnite Fullscreen'].map((o) =>
              `<button type="button" class="setting-row" data-w="${o}"><span class="setting-v">${o}</span><span class="setting-action">Valider</span></button>`
            ).join('')}
          </div>
        `;
        box.querySelectorAll('[data-w]').forEach((b) => { b.onclick = () => { state.wizStart = b.getAttribute('data-w'); state.wizStep = 3; renderSim(); }; });
      } else {
        box.innerHTML = `
          <div>
            <h2 class="drawer-title">Prêt en moins de 2 minutes, sans clavier</h2>
            <p class="drawer-sub">Votre profil est enregistré. Appuyez sur le bouton de la manette quand vous voulez jouer.</p>
          </div>
          <div class="check-list">
            <div class="check-row"><span>Téléviseur</span><strong>${state.wizTv}</strong></div>
            <div class="check-row"><span>Sortie son</span><strong>${state.wizAudio}</strong></div>
            <div class="check-row"><span>Écran d’accueil</span><strong>${state.wizStart}</strong></div>
          </div>
          <div style="display: flex; gap: 0.75rem;">
            <button type="button" class="btn-play" id="wizFinish">Voir l’accueil télé</button>
            <button type="button" class="btn-secondary" id="wizRestart">Recommencer</button>
          </div>
        `;
        document.getElementById('wizFinish').onclick = () => { state.wizStep = 0; closeSim(); };
        document.getElementById('wizRestart').onclick = () => { state.wizStep = 0; renderSim(); };
      }
    } else if (state.simTab === 'offer') {
      box.innerHTML = `
        <div>
          <h2 class="drawer-title">Périmètre première version et prix</h2>
          <p class="drawer-sub">Volontairement sans thèmes, émulateurs, boutique ni succès pour sortir vite et rester fiable.</p>
        </div>
        <div class="check-list">
          <div class="check-row"><span><strong>Gratuit</strong> — 1 profil télé, 6 derniers jeux Steam/Epic, passerelle Playnite, retour bureau anti-plantage</span><span class="state-pill ok">0 €</span></div>
          <div class="check-row"><span><strong>Complet (achat unique)</strong> — Réglages télé par jeu, plusieurs écrans, intégration streaming Sunshine</span><span class="state-pill">12 € une fois</span></div>
        </div>
      `;
    }
  }

  /* Événements */
  document.getElementById('btnTogglePad').onclick = () => {
    state.pad = state.pad === 'xbox' ? 'ps' : 'xbox';
    renderGlyphs();
  };
  document.getElementById('btnOpenTvState').onclick = () => openDrawer('tv');
  document.getElementById('btnSettings').onclick = () => openDrawer('game');
  document.getElementById('footSettings').onclick = () => openDrawer('game');
  document.getElementById('btnCloseDrawer').onclick = closeDrawer;
  document.getElementById('drawerScrim').onclick = closeDrawer;

  document.getElementById('btnPlay').onclick = () => openSim('running');
  document.getElementById('footPlay').onclick = () => openSim('running');
  document.getElementById('footPlaynite').onclick = () => {
    state.idx = 6;
    renderStage();
    openSim('running');
  };
  document.getElementById('footDesktop').onclick = () => {
    state.crashMode = false;
    openSim('restored');
  };
  document.getElementById('btnOpenFlowSim').onclick = () => openSim('desktop');
  document.getElementById('btnCloseSim').onclick = closeSim;
  document.getElementById('btnFixHdmi').onclick = () => {
    state.hdmiError = false;
    state.streamMode = true;
    renderStage();
  };

  document.querySelectorAll('#simTabs .sim-tab').forEach((btn) => {
    btn.onclick = () => {
      state.simTab = btn.getAttribute('data-sim');
      renderSim();
    };
  });

  window.addEventListener('keydown', (e) => {
    if (e.key === 'Escape' || e.key.toLowerCase() === 'b') {
      if (state.drawerMode) { closeDrawer(); return; }
      if (state.simOpen) { closeSim(); return; }
      state.crashMode = false;
      openSim('restored');
      return;
    }
    if (state.drawerMode || state.simOpen) return;

    if (e.key === 'ArrowRight') {
      state.idx = (state.idx + 1) % ITEMS.length;
      renderStage();
    } else if (e.key === 'ArrowLeft') {
      state.idx = (state.idx - 1 + ITEMS.length) % ITEMS.length;
      renderStage();
    } else if (e.key === 'Enter') {
      openSim('running');
    } else if (e.key.toLowerCase() === 'y') {
      if (!ITEMS[state.idx].isPlaynite) openDrawer('game');
    } else if (e.key.toLowerCase() === 'x') {
      state.idx = 6;
      renderStage();
      openSim('running');
    }
  });

  /* Support Manette (Web Gamepad API) */
  const prev = {};
  function pollPad() {
    const pads = navigator.getGamepads ? navigator.getGamepads() : [];
    const p = pads && (pads[0] || pads[1]);
    if (p) {
      const b = p.buttons;
      const ax = p.axes[0] || 0;
      const cur = {
        a: Boolean(b[0] && b[0].pressed),
        b: Boolean(b[1] && b[1].pressed),
        x: Boolean(b[2] && b[2].pressed),
        y: Boolean(b[3] && b[3].pressed),
        left: Boolean((b[14] && b[14].pressed) || ax < -0.55),
        right: Boolean((b[15] && b[15].pressed) || ax > 0.55)
      };
      const hit = (k) => cur[k] && !prev[k];

      if (state.drawerMode || state.simOpen) {
        if (hit('b')) { closeDrawer(); closeSim(); }
      } else {
        if (hit('right')) { state.idx = (state.idx + 1) % ITEMS.length; renderStage(); }
        if (hit('left')) { state.idx = (state.idx - 1 + ITEMS.length) % ITEMS.length; renderStage(); }
        if (hit('a')) openSim('running');
        if (hit('y') && !ITEMS[state.idx].isPlaynite) openDrawer('game');
        if (hit('x')) { state.idx = 6; renderStage(); openSim('running'); }
        if (hit('b')) { state.crashMode = false; openSim('restored'); }
      }
      Object.keys(cur).forEach((k) => { prev[k] = cur[k]; });
    }
    requestAnimationFrame(pollPad);
  }

  updateClock();
  setInterval(updateClock, 15000);
  renderGlyphs();
  renderStage();
  requestAnimationFrame(pollPad);
})();

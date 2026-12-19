/* Menu rapide (bouton PS / Guide) */
import { invokeBackend } from './backend.js';
import { clipLength, getClipItems, openClips } from './clips.js';
import { openConfirmModal } from './confirm.js';
import { BUTTON_STYLE_LABELS } from './constants.js';
import { batteryText, closeKeyboard, padHintsHtml, refreshBattery } from './controller-help.js';
import { refreshGlyphs, setBusy, showToast } from './feedback.js';
import { escapeHtml, formatHz, formatRes } from './format.js';
import { renderStage, showScreen } from './home.js';
import { getMusicItems, nowPlayingHtml, refreshMusic, syncMusicProgressTicker } from './music.js';
import { closeSettings, openSettings } from './settings.js';
import { VOLUME_STEP, changeVolume, getOutputItems, getSoundItems, loadSound } from './sound.js';
import { hasTauri, state } from './state.js';
import { minimizeToDesktop, toggleTvModeHardware } from './tv.js';
import { updatesSummary } from './updates.js';

function getQuickItems() {
  const gp = state.globalProfile;
  const isTv = Boolean(state.tvStatus && state.tvStatus.tv_mode_active);
  const { page, resumeTitle, volume } = state.quickMenu;
  if (page === 'power') return getPowerItems(isTv);
  if (page === 'music') return getMusicItems();
  if (page === 'sound') return getSoundItems();
  if (page === 'output') return getOutputItems();
  if (page === 'pad') return getPadItems();
  if (page === 'clips') return getClipItems();
  const items = [];
  if (state.tvStatus && state.tvStatus.pending_crash_recovery) {
    items.push({ label: 'Restaurer', sub: 'Remettre le Bureau en place', run: recoverDesktop });
  }
  if (resumeTitle) {
    items.push(
      { label: 'Reprendre', sub: resumeTitle, run: resumeGame },
      { label: 'Fermer le jeu', sub: resumeTitle, run: () => confirmCloseGame(resumeTitle) }
    );
  }
  items.push(
    { label: 'Accueil', sub: 'Retour aux jeux', run: () => showScreen('home') },
    isTv
      ? { label: 'Bureau', sub: 'Rallumer les écrans', run: toggleTvModeHardware }
      : { label: 'Télé', sub: 'Image et son sur la télé', run: toggleTvModeHardware },
    {
      label: 'Son',
      sub: !volume ? 'Volumes et sortie' : volume.muted ? 'Son coupé' : `${volume.percent} %`,
      ...(volume && {
        level: volume.muted ? 0 : volume.percent,
        adjust: (delta) => changeVolume('change_volume', { delta: delta * VOLUME_STEP })
      }),
      keepOpen: true,
      run: () => showQuickPage('sound')
    },
    ...(state.music.installed
      ? [
          {
            label: 'Musique',
            sub: state.music.now ? state.music.now.title : 'Spotify',
            keepOpen: true,
            run: () => showQuickPage('music')
          }
        ]
      : []),
    ...(resumeTitle || gp.clips_enabled
      ? [
          {
            label: 'Clips',
            sub: resumeTitle && gp.clips_enabled ? `Garder les ${clipLength()}` : 'Vidéos et captures',
            keepOpen: Boolean(resumeTitle),
            run: () => (resumeTitle ? showQuickPage('clips') : openClips())
          }
        ]
      : []),
    ...(state.updates.length
      ? [{ label: 'Mises à jour', sub: updatesSummary(), run: () => openSettings('updates') }]
      : []),
    // Pendant un jeu, la place va à ce qui sert en jouant
    ...(resumeTitle
      ? []
      : [
          {
            label: 'Image',
            sub: `${formatRes(gp.resolution)}, ${formatHz(gp.refresh_hz)}`,
            run: () => openSettings('global', 'resolution')
          }
        ]),
    {
      label: 'Manette',
      sub: state.padBattery
        ? `Batterie ${batteryText(state.padBattery)}`
        : BUTTON_STYLE_LABELS[gp.button_style] || 'Auto',
      keepOpen: true,
      run: () => showQuickPage('pad')
    },
    {
      label: 'Arrêt',
      sub: 'Veille, quitter',
      keepOpen: true,
      run: () => showQuickPage('power')
    }
  );
  return items;
}

function getPadItems() {
  return [
    {
      label: state.pointer ? 'Arrêter la souris' : 'Souris à la manette',
      sub: 'Pour les fenêtres des boutiques',
      run: () => setPointer(!state.pointer)
    },
    { label: 'Réglages de la manette', sub: 'Boutons, sons, vibrations', run: () => openSettings('global', 'buttons') }
  ];
}

export const POINTER_HELP = 'Stick gauche : souris. Croix : clic. Stick droit : défiler. Bouton PS : revenir à Vesper.';

// Jamais dans un jeu : le mode s'arrête de lui-même quand un jeu ou Vesper passe devant
async function setPointer(on) {
  try {
    // Afficher la fenêtre qui attend met aussi la souris en marche
    await (on ? invokeBackend('show_launcher') : invokeBackend('set_pointer', { on: false }));
    if (on) showToast(POINTER_HELP);
  } catch (err) {
    showToast(String(err), true);
  }
}

function getPowerItems(isTv) {
  const screens = isTv ? 'Vos écrans de bureau seront d’abord rallumés. ' : '';
  const game = state.quickMenu.resumeTitle
    ? `${state.quickMenu.resumeTitle} est encore ouvert : enregistrez votre partie avant. `
    : '';
  const power = (action, title, confirmLabel) => () =>
    openConfirmModal({
      title,
      message: `${game}${screens}`.trim() || 'Vous pourrez annuler en restant sur cette page.',
      confirmLabel,
      onConfirm: () => runPowerAction(action)
    });
  return [
    {
      label: 'Mettre en veille',
      sub: 'Le PC se met en veille',
      run: power('sleep', 'Mettre le PC en veille ?', 'Mettre en veille')
    },
    {
      label: 'Éteindre le PC',
      sub: 'Arrêt de Windows',
      run: power('shut_down', 'Éteindre le PC ?', 'Éteindre')
    },
    {
      label: 'Réduire Vesper',
      sub: 'Vesper attend la manette',
      run: minimizeToDesktop
    },
    {
      label: 'Quitter Vesper',
      sub: 'Fermer l’application',
      run: () =>
      openConfirmModal({
        title: 'Quitter Vesper ?',
        message: isTv
          ? 'Vos écrans de bureau seront rallumés avant la fermeture.'
          : 'Le bouton PS / Guide ne pourra plus ouvrir Vesper tant qu’il sera fermé.',
        confirmLabel: 'Quitter',
        onConfirm: quitVesper
      })
    }
  ];
}

export function showQuickPage(page) {
  state.quickMenu.page = page;
  state.quickMenu.index = page === 'music' && state.music.now ? 1 : 0;
  renderQuickMenu();
  syncMusicProgressTicker();
  if (page === 'music') refreshMusic();
  if (page === 'sound') loadSound();
}

async function runPowerAction(action) {
  if (!hasTauri) {
    showToast('Action simulée (aperçu)');
    return;
  }
  setBusy(action === 'sleep' ? 'Mise en veille…' : 'Arrêt du PC…');
  try {
    await invokeBackend('power_action', { action });
  } catch (err) {
    showToast(String(err), true);
  } finally {
    setBusy(null);
  }
}

function confirmCloseGame(title, force) {
  openConfirmModal({
    title: force ? `${title} est toujours ouvert` : `Fermer ${title} ?`,
    message: force
      ? 'Il attend peut-être une réponse de votre part : annulez puis choisissez Reprendre pour le voir. Forcer la fermeture fait perdre ce qui n’est pas enregistré.'
      : 'Enregistrez votre partie avant : ce qui ne l’est pas peut être perdu.',
    confirmLabel: force ? 'Forcer la fermeture' : 'Fermer le jeu',
    onConfirm: async () => {
      if (!hasTauri) {
        showToast('Fermeture simulée (aperçu)');
        return;
      }
      setBusy(`Fermeture de ${title}…`);
      let closed = true;
      try {
        closed = await invokeBackend('close_game', { force: Boolean(force) });
      } catch (err) {
        showToast(String(err), true);
      } finally {
        setBusy(null);
      }
      if (!closed) confirmCloseGame(title, true);
    }
  });
}

export async function recoverDesktop() {
  if (!hasTauri || state.busyMessage) return;
  setBusy('Retour au Bureau…');
  try {
    state.tvStatus = await invokeBackend('restore_desktop_now');
    state.zone = 'cards';
    renderStage();
    showToast('État du bureau restauré.');
  } catch (err) {
    showToast(String(err), true);
  } finally {
    setBusy(null);
  }
}

export async function openQuickMenu() {
  state.quickMenu = { open: true, page: 'main', index: 0, resumeTitle: null, volume: null };
  renderQuickMenu();
  document.getElementById('quickMenu').classList.add('open');
  if (!hasTauri) return;
  const menu = state.quickMenu;
  refreshBattery();
  refreshMusic();
  // Chaque réponse arrive quand elle peut, sans déplacer un choix déjà fait
  const fill = async (command, apply) => {
    try {
      const answer = await invokeBackend(command);
      if (!answer || state.quickMenu !== menu) return;
      apply(answer);
      if (menu.open) renderQuickMenu();
    } catch (_) {}
  };
  fill('get_volume', (volume) => {
    menu.volume = volume;
  });
  fill('game_screen_rate', (hz) => {
    showToast(
      `Ce jeu a fait passer la télé à ${hz} Hz : choisissez « Fenêtré plein écran » dans ses réglages vidéo.`,
      true
    );
  });
  fill('resumable_game', (title) => {
    const item = menu.page === 'main' && menu.index > 0 ? getQuickItems()[menu.index] : null;
    menu.resumeTitle = title;
    if (item) menu.index = getQuickItems().findIndex((i) => i.label === item.label);
  });
}

export function closeQuickMenu() {
  state.quickMenu.open = false;
  document.getElementById('quickMenu').classList.remove('open');
  syncMusicProgressTicker();
}

export function renderQuickMenu() {
  const items = getQuickItems();
  const isMusic = state.quickMenu.page === 'music';
  // La musique change toute seule : le nombre de choix aussi
  state.quickMenu.index = Math.min(state.quickMenu.index, items.length - 1);
  const panel = document.querySelector('#quickMenu .quick-panel');
  if (panel) {
    panel.classList.toggle('quick-music', isMusic);
    const art = isMusic && state.music.now && state.music.now.art ? `url("${state.music.now.art}")` : 'none';
    panel.style.setProperty('--music-art', art);
  }
  document.getElementById('quickMenuTop').innerHTML = isMusic ? nowPlayingHtml() : '';
  document.getElementById('quickMenuItems').innerHTML = items
    .map((item, idx) => {
      const level =
        item.level === undefined ? '' : `<span class="quick-level"><i style="width:${item.level}%"></i></span>`;
      const icon = item.icon ? `<span class="quick-icon">${item.icon}</span>` : '';
      const cls = [
        'quick-item',
        idx === state.quickMenu.index ? 'focused-row' : '',
        item.transport ? 'quick-transport' : '',
        item.primary ? 'quick-primary' : ''
      ]
        .filter(Boolean)
        .join(' ');
      return `<button type="button" class="${cls}" data-quick="${idx}">${icon}<span class="quick-label">${escapeHtml(item.label)}</span><small>${escapeHtml(item.sub)}</small>${level}</button>`;
    })
    .join('');
  const current = items[state.quickMenu.index];
  document.getElementById('quickMenuHints').innerHTML = `${
    current && current.adjust ? '<span>Haut et bas pour régler</span>' : ''
  }${padHintsHtml([
    ['confirm', (current && current.confirmLabel) || 'Choisir'],
    ['cancel', state.quickMenu.page === 'main' ? 'Fermer' : 'Retour']
  ])}`;
  refreshGlyphs();
  syncMusicProgressTicker();
}

// Directions dans le menu rapide, à la manette comme au clavier
export function quickMenuDirection(direction) {
  const item = getQuickItems()[state.quickMenu.index];
  const vertical = direction === 'up' || direction === 'down';
  if (vertical && item && item.adjust) item.adjust(direction === 'up' ? 1 : -1);
  else moveQuickMenu(direction === 'left' || direction === 'up' ? -1 : 1);
}

export function quickMenuBack() {
  const { page } = state.quickMenu;
  if (page === 'main') closeQuickMenu();
  else showQuickPage(page === 'output' ? 'sound' : 'main');
}

function moveQuickMenu(delta) {
  const count = getQuickItems().length;
  state.quickMenu.index = (state.quickMenu.index + delta + count) % count;
  renderQuickMenu();
}

export function runQuickItem(index) {
  const item = getQuickItems()[index];
  if (!item) return;
  if (item.keepOpen) state.quickMenu.index = index;
  else closeQuickMenu();
  item.run();
}

// Bouton PS : ouvre le menu, ou le referme en rendant la main au jeu en cours
export function toggleQuickMenu() {
  if (state.quickMenu.open) {
    const resume = Boolean(state.quickMenu.resumeTitle);
    closeQuickMenu();
    if (resume) resumeGame();
    return;
  }
  if (
    state.launchModeModal.open ||
    state.confirmModal.open ||
    state.libraryModal.open ||
    state.setupOpen
  ) {
    return;
  }
  closeKeyboard();
  closeSettings();
  openQuickMenu();
}

async function resumeGame() {
  try {
    await invokeBackend('resume_game');
  } catch (err) {
    showToast(String(err), true);
  }
}

async function quitVesper() {
  if (!hasTauri) {
    showToast('Fermeture simulée (aperçu)');
    return;
  }
  try {
    await invokeBackend('quit_vesper');
  } catch (err) {
    showToast(String(err), true);
  }
}

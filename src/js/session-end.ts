/* Fin d'une partie : une grande carte, au retour à l'accueil. Elle s'efface dès qu'on fait autre chose */
import { openViewer } from './clips.js';
import { closeKeyboard, openKeyboardFor } from './controller-help.js';
import { claimFeedback, feedback, playSound, refreshGlyphs, sayDone } from './feedback.js';
import { escapeHtml, formatPlayed, nameKey } from './format.js';
import { getGameMeta, getGameStatus } from './game-hub.js';
import { saveGameMeta } from './game-meta.js';
import { durationGaugeHtml, durationGoal, renderStage, renderStageHints } from './home.js';
import { t, tCount } from './i18n.js';
import { momentOf } from './moments.js';
import { allSessions, playedSeconds } from './play-time.js';
import { state } from './state.js';
import { openLayer } from './tab-focus.js';
import type { Game } from './types.js';
import type { Clip, SessionEndedEvent } from './backend-types.js';

const MIN_SECONDS = 300;
const HOLD_MS = 1200; // un bouton encore enfoncé en quittant le jeu ne doit pas l'effacer
const WAIT_MS = 600000; // au-delà, cette partie n'est plus une nouvelle
const FINISHED = ['completed', 'platinum', 'dropped'];

interface EndedSession {
  info: SessionEndedEvent;
  at: number;
  shown: boolean;
  noting: boolean;
  step?: { label: string; run(): unknown } | null;
}

let ended: EndedSession | null = null; // { info, at, shown, noting }
let watcher: MutationObserver | null = null;

const during = (title: string, at: number) =>
  at >= ended!.info.start_unix &&
  at <= ended!.info.start_unix + ended!.info.seconds + 30 &&
  nameKey(title) === nameKey(ended!.info.title);

export function showSessionEnd(info: SessionEndedEvent | null) {
  if (!info || !info.seconds || info.seconds < MIN_SECONDS) return;
  ended = { info: { ...info, start_unix: info.start_unix || 0 }, at: Date.now(), shown: false, noting: false };
  watch();
  renderSessionEnd();
}

// Seulement à l'accueil, et jamais par-dessus un autre écran
const homeIsClear = () => state.screen === 'home' && !openLayer() && !document.documentElement.classList.contains('over-game');

/** Un autre écran s'ouvre : la carte s'en va. La Fiche d'où venait le jeu se ferme : la carte attendait, elle arrive */
function watch() {
  if (watcher || typeof MutationObserver !== 'function') return;
  watcher = new MutationObserver(() => {
    if (!ended) return;
    const clear = homeIsClear();
    if (ended.shown && !clear) closeSessionEnd();
    else if (!ended.shown && clear) renderSessionEnd();
  });
  watcher.observe(document.documentElement, { attributes: true, attributeFilter: ['class'], subtree: true });
}

const gameOf = ({ info }: { info: SessionEndedEvent }) => state.games.find((g) => g.id === info.game_id);

/** Ce qu'on peut faire d'un bouton : finir l'histoire passe avant revoir un clip */
function nextStep(game: Game | null | undefined, clip: Clip | null | undefined) {
  const goal = game ? durationGoal(game) : 0;
  if (goal && playedSeconds(game!.id) >= goal && !FINISHED.includes(getGameStatus(game!.id).id)) {
    return {
      label: t('session.mark_done'),
      run: () => {
        saveGameMeta(game!.id, { status: 'completed' });
        sayDone(t('hub.status_toast', { label: t('status.completed') }));
        renderStage();
      }
    };
  }
  return clip ? { label: t('session.view_clip'), run: () => openViewer(clip.id) } : null;
}

const HOUR_MILESTONES = [10, 25, 50, 100, 200];
const SESSION_COUNT_MILESTONES = [10, 25, 50, 100];
const KNOWN_SHARE = 0.8;

/** Jalon local discret franchi pendant cette partie (cap d'heures, record de session ou nombre de parties) */
export function detectSessionMilestone(info: SessionEndedEvent, game: Game | null | undefined) {
  if (!info || !game) return null;
  const total = playedSeconds(game.id);
  const before = Math.max(0, total - (info.seconds || 0));
  for (let i = HOUR_MILESTONES.length - 1; i >= 0; i -= 1) {
    const h = HOUR_MILESTONES[i];
    if (before < h * 3600 && total >= h * 3600) {
      return t('session.milestone_hours', { hours: h });
    }
  }
  const gameSessions = allSessions().filter((s) => s.game_id === game.id);
  const prior = gameSessions.filter((s) => Math.abs((s.start || 0) - (info.start_unix || 0)) > 5);
  if (prior.length >= 2 && (info.seconds || 0) >= 1800) {
    const bestPrior = Math.max(...prior.map((s) => s.seconds || 0));
    if (info.seconds > bestPrior) return t('session.milestone_record');
  }
  const sessionCount = prior.length + 1;
  // Un jeu commencé avant Vesper : ses premières parties n'ont pas été comptées, leur nombre serait faux
  const known = prior.reduce((sum, s) => sum + (s.seconds || 0), info.seconds || 0);
  if (known >= total * KNOWN_SHARE && SESSION_COUNT_MILESTONES.includes(sessionCount)) {
    return t('session.milestone_sessions', { count: sessionCount });
  }
  return null;
}

// Les succès et le temps de jeu arrivent parfois juste après : la carte se complète sur place
export function renderSessionEnd() {
  const el = document.getElementById('sessionCard');
  if (ended && !ended.shown && Date.now() - ended.at > WAIT_MS) ended = null;
  const open = Boolean(ended && (ended.shown || homeIsClear()));
  el!.classList.toggle('open', open);
  // La colonne de droite lui laisse la place, et la légende du bas devient la sienne
  if (document.body.classList.contains('session-open') !== open) {
    document.body.classList.toggle('session-open', open);
    renderStageHints();
  }
  if (open) document.getElementById('heroDetails')?.classList.remove('details-enter');
  el!.setAttribute('aria-hidden', String(!open));
  if (!open || (ended!.noting && (document.getElementById('sessionNote') as HTMLInputElement | null))) return; // une saisie en cours ne s'efface pas
  if (!ended!.shown) {
    ended!.shown = true;
    playSound('notify');
  }
  const { info } = ended!;
  const game = gameOf(ended!);
  const clip = (state.clips || []).find((c) => during(c.game, c.created));
  const unlocked = ((state.achievements && state.achievements.recent) || []).filter((a) => during(a.game_title, a.unlocked_at));
  const moment = momentOf(game);
  const image = (moment && moment.url) || (clip && clip.thumb) || (game && (game.hero_data_url || game.cover_data_url));
  const note = game && getGameMeta(game.id).note;
  const milestone = detectSessionMilestone(info, game);
  ended!.step = nextStep(game, clip);
  const button = (id: string, pad: string, label: string) =>
    `<button type="button" class="btn-secondary" id="${id}" tabindex="-1"><span class="pad-glyph" data-pad-btn="${pad}"></span>${escapeHtml(label)}</button>`;
  const html = `
    ${image ? `<img class="session-image" src="${escapeHtml(image)}" alt="" />` : ''}
    <div class="session-body">
      <p class="session-eyebrow">${escapeHtml(t('session.ended'))}</p>
      <h2>${escapeHtml(info.title)}</h2>
      <p class="session-time">${escapeHtml(formatPlayed(info.seconds))}</p>
      ${milestone ? `<p class="session-milestone">★ ${escapeHtml(milestone)}</p>` : ''}
      ${
        unlocked.length
          ? `<p class="session-trophies">${escapeHtml(
              tCount(unlocked.length, 'session.unlocked_one', 'session.unlocked_many')
            )}</p>`
          : ''
      }
      ${game ? durationGaugeHtml(game, playedSeconds(game.id)) : ''}
      ${
        ended!.noting
          ? `<input type="text" id="sessionNote" class="hub-note-input" maxlength="240" autocomplete="off" value="${escapeHtml(note || '')}" placeholder="${escapeHtml(t('hub.note_placeholder'))}" aria-label="${escapeHtml(t('hub.note'))}" />`
          : `${note ? `<p class="session-note"><span>${escapeHtml(t('launch.note_label'))}</span>${escapeHtml(note)}</p>` : ''}
            <div class="session-actions">
              ${ended!.step ? button('btnSessionStep', 'view', ended!.step.label) : ''}
              ${game ? button('btnSessionNote', 'west', t(note ? 'session.edit_note' : 'session.leave_note')) : ''}
            </div>`
      }
    </div>`;
  if (el!.dataset.shown === html) return;
  el!.dataset.shown = html;
  el!.innerHTML = html;
  const on = (id: string, run: () => unknown) => {
    const btn = document.getElementById(id);
    if (btn) btn.onclick = run;
  };
  on('btnSessionStep', runSessionStep);
  on('btnSessionNote', startNote);
  refreshGlyphs();
}

export function closeSessionEnd() {
  if (!ended) return;
  if (ended.noting) closeKeyboard();
  ended = null;
  renderSessionEnd();
}

export function runSessionStep() {
  const step = ended && ended.step;
  closeSessionEnd();
  if (step) step.run();
}

/** « Où j'en étais », écrit tout de suite : au lancement suivant, la note est là */
function startNote() {
  const card = ended;
  const game = gameOf(card!);
  card!.noting = true;
  renderSessionEnd();
  const input = (document.getElementById('sessionNote') as HTMLInputElement | null);
  const stop = () => {
    card!.noting = false;
    if (card === ended) document.getElementById('sessionCard')!.dataset.shown = '';
    if (card === ended) renderSessionEnd();
  };
  const save = () => {
    const note = input!.value.trim().slice(0, 240);
    saveGameMeta(game!.id, { note });
    sayDone(note ? t('hub.note_saved') : t('hub.note_cleared'));
    stop();
    renderStage();
  };
  input!.onkeydown = (e) => {
    if (e.key !== 'Enter' && e.key !== 'Escape') return;
    e.preventDefault();
    e.stopPropagation();
    if (e.key === 'Enter') save();
    else stop();
  };
  if (state.usingPad) openKeyboardFor(input!, { onConfirm: save, onClose: stop });
  else input!.focus();
}

const CLOSES = ['confirm', 'cancel', 'Enter', 'Escape'];

function answer(kind: string) {
  claimFeedback();
  feedback(kind);
}

/** Un bouton de la manette. Create et □ font ce que propose la carte, ✕ et ○ la ferment ; tout autre l'efface et agit comme d'habitude */
export function sessionEndAction(action: string) {
  if (!ended || !ended.shown) return false;
  if (ended.noting) return false; // c'est le clavier qui répond
  if (action === 'create' && ended.step) {
    answer('confirm');
    runSessionStep();
    return true;
  }
  const held = Date.now() - ended.at <= HOLD_MS;
  const note = (action === 'west' || action === 'f') && gameOf(ended);
  if (note || CLOSES.includes(action)) {
    if (held) claimFeedback(); // il vient du jeu qu'on quitte : ni geste, ni son
    else if (note) {
      answer('confirm');
      startNote();
    } else {
      closeSessionEnd(); // ✕ ne relance pas le jeu qu'on vient de quitter
      answer('back');
    }
    return true;
  }
  if (!held) closeSessionEnd();
  return false;
}

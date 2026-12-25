/* Minuterie : veille ou arrêt du PC après un délai, à la fin du jeu ou des téléchargements.
   Le compte à rebours est tenu par Rust : l'interface dort derrière un jeu. */
import { invokeBackend } from './backend.js';
import { padLabels } from './controller-help.js';
import { sayDone, showToast } from './feedback.js';
import { formatPlayed } from './format.js';
import { t } from './i18n.js';
import { startNightLight } from './idle.js';
import { hasTauri, state } from './state.js';
import { isUpdating } from './updates.js';
import type { PowerTimerState, QuickItem } from './types.js';
import type { PowerTimer } from './backend-types.js';

const DELAYS = [30, 60, 90, 120];
const WARNING_SECONDS = 120; // comme WARNING dans power_timer.rs

let action = 'sleep';
let ticker: ReturnType<typeof setTimeout> | null = null;

const name = (kind: string) => (kind === 'shut_down' ? 'shutdown' : 'sleep');

function timeLeft(timer: PowerTimerState) {
  const minutes = Math.ceil((timer.endsAt! - Date.now()) / 60000);
  return formatPlayed(Math.max(1, minutes) * 60);
}

export function powerTimerText(timer = state.powerTimer) {
  if (!timer) return '';
  const verb = name(timer.action);
  if (timer.endsAt === null) return t(`timer.${verb}_${timer.until}`);
  return t(`timer.${verb}_in`, { time: timeLeft(timer) });
}

function renderHeaderTimer() {
  const el = document.getElementById('powerTimer');
  if (!el) return;
  const timer = state.powerTimer;
  el.hidden = !timer;
  // L'en-tête est déjà bien rempli : l'icône et le temps qui reste, le détail est dans l'infobulle
  el.title = powerTimerText();
  el.setAttribute('aria-label', powerTimerText());
  el.querySelector<HTMLElement>('span')!.textContent = timer && timer.endsAt !== null ? timeLeft(timer) : '';
}

/** `null` quand il n'y a pas, ou plus, de minuterie */
export function applyPowerTimer(payload: PowerTimer | null) {
  state.powerTimer = payload
    ? {
        action: payload.action,
        until: payload.until,
        endsAt: typeof payload.seconds_left === 'number' ? Date.now() + payload.seconds_left * 1000 : null
      }
    : null;
  clearInterval(ticker!);
  ticker = state.powerTimer && state.powerTimer.endsAt !== null ? setInterval(renderHeaderTimer, 15000) : null;
  renderHeaderTimer();
}

export async function loadPowerTimer() {
  if (!hasTauri) return;
  try {
    applyPowerTimer(await invokeBackend('power_timer'));
  } catch (_) {}
}

export async function cancelPowerTimer() {
  if (hasTauri) {
    try {
      await invokeBackend('cancel_power_timer');
    } catch (err) {
      showToast(String(err), true);
      return;
    }
  }
  applyPowerTimer(null);
  sayDone(t('timer.cancelled'));
}

/** Personne depuis une heure. Le moteur refuse s'il y a un jeu, une vidéo, de la musique ou un téléchargement */
export async function startIdleSleep() {
  try {
    await invokeBackend('start_idle_sleep');
  } catch (err) {
    console.error(err);
  }
}

/** Quelqu'un est là : rien à dire, l'écran se rallume. La Veilleuse s'arrête aussi */
export function dropIdleSleep() {
  if (!['idle', 'night_light'].includes(state.powerTimer?.until || '')) return;
  applyPowerTimer(null);
  invokeBackend('cancel_power_timer').catch((err) => showToast(String(err), true));
}

async function startTimer(until: string, minutes: number | null = null) {
  const verb = name(action);
  try {
    if (hasTauri) {
      await invokeBackend('set_power_timer', {
        action,
        until,
        minutes,
        // Affiché par-dessus le jeu, dans la langue de l'interface
        warning: {
          title: t(`timer.${verb}_in`, { time: formatPlayed(WARNING_SECONDS) }),
          body: t('timer.warning', { guide: padLabels().guide })
        }
      });
    }
    sayDone(minutes ? t(`timer.${verb}_in`, { time: formatPlayed(minutes * 60) }) : t(`timer.${verb}_${until}`));
  } catch (err) {
    showToast(String(err), true);
  }
}

/** Ligne de la page Alimentation : régler la minuterie, ou l'annuler */
export function powerTimerRow(openPage: (page: string) => unknown, redraw: () => unknown) {
  return state.powerTimer
    ? { label: t('timer.cancel'), sub: powerTimerText(), keepOpen: true, run: () => cancelPowerTimer().then(redraw) }
    : { label: t('timer.title'), sub: t('timer.sub'), keepOpen: true, run: () => openPage('timer') };
}

export const getNightLightItems = (): QuickItem[] =>
  DELAYS.map((minutes) => ({ label: formatPlayed(minutes * 60), run: () => startNightLight(minutes) }));

export function getTimerItems(redraw: () => unknown): QuickItem[] {
  const switchAction = () => {
    action = action === 'sleep' ? 'shut_down' : 'sleep';
    redraw();
  };
  const { resumeTitle } = state.quickMenu;
  return [
    {
      label: t('timer.action'),
      sub: action === 'sleep' ? t('quick.power.sleep') : t('quick.power.shutdown'),
      adjust: switchAction,
      keepOpen: true,
      run: switchAction
    },
    ...DELAYS.map((minutes) => ({
      label: t(`timer.${name(action)}_in`, { time: formatPlayed(minutes * 60) }),
      run: () => startTimer('minutes', minutes)
    })),
    ...(resumeTitle ? [{ label: t('timer.game_end'), sub: resumeTitle, run: () => startTimer('game') }] : []),
    ...(state.updates.some(isUpdating)
      ? [{ label: t('timer.downloads_end'), sub: t('timer.downloads_end_sub'), run: () => startTimer('downloads') }]
      : [])
  ];
}

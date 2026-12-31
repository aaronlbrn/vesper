/* « Quoi de neuf » : après une mise à jour, ses plus gros ajouts, une seule fois. Se coupe dans Réglages → Avancé.
   Une version sort : renommer `next` en son numéro. Une petite version sans rien à montrer garde une liste vide. */
import { invokeBackend } from './backend.js';
import { isBooting } from './boot.js';
import { openConfirmModal } from './confirm.js';
import { showToast } from './feedback.js';
import { t } from './i18n.js';
import { hasTauri, state } from './state.js';
import { openLayer } from './tab-focus.js';

export const WHATS_NEW: Record<string, string[]> = {
  '1.5.0': ['whatsnew.clear_settings', 'whatsnew.profile_code', 'whatsnew.gfn', 'whatsnew.deals'],
  '1.4.0': ['whatsnew.own_playtime', 'whatsnew.sounds_volume', 'whatsnew.rockstar', 'whatsnew.keyboard'],
  '1.3.0': ['whatsnew.free_games', 'whatsnew.own_buttons', 'whatsnew.own_banner', 'whatsnew.music_app'],
  '1.2.1': [],
  '1.2.0': ['whatsnew.theme_shop', 'whatsnew.three_homes', 'whatsnew.arrivals', 'whatsnew.ea_epic'],
  '1.1.2': [],
  '1.1.1': [],
  '1.1.0': ['whatsnew.pad_test', 'whatsnew.clips_folder', 'whatsnew.tv_buttons'],
  '1.0.0': [],
  '0.16.0': ['whatsnew.playtime_total', 'whatsnew.personalization', 'whatsnew.profile_summary', 'whatsnew.tv_wake'],
  '0.15.0': ['whatsnew.cinema', 'whatsnew.dock', 'whatsnew.recomp'],
  '0.14.1': [],
  '0.14.0': ['whatsnew.transfer', 'whatsnew.browser', 'whatsnew.uninstall', 'whatsnew.tv_margin'],
  '0.13.1': [],
  '0.13.0': ['whatsnew.good_night', 'whatsnew.own_pictures', 'whatsnew.moment_full', 'whatsnew.pegi'],
  '0.12.3': ['whatsnew.discord_status', 'whatsnew.ambience_volume']
};
const MOST = 4;

const numbers = (version: string) => version.split('.').map(Number);
const isAfter = (a: string, b: string) => {
  const [x, y] = [numbers(a), numbers(b)];
  const at = x.findIndex((n, i) => n !== y[i]);
  return at >= 0 && x[at] > y[at];
};

/** Les ajouts depuis la version `seen`, les plus récents d'abord. Sans elle, ceux de la version actuelle */
export function newsSince(seen: string | null, current: string, news = WHATS_NEW) {
  return Object.keys(news)
    .filter((v) => v !== 'next' && !isAfter(v, current) && (seen ? isAfter(v, seen) : v === current))
    .sort((a, b) => (isAfter(a, b) ? -1 : 1))
    .flatMap((v) => news[v])
    .slice(0, MOST);
}

function remember(version: string) {
  state.globalProfile.last_seen_version = version;
  if (hasTauri) invokeBackend('save_global_profile', { profile: state.globalProfile }).catch(() => {});
}

/** Rien d'autre à l'écran : ni démarrage, ni choix du joueur, ni jeu */
const isFree = () =>
  !isBooting() && !openLayer() && !state.launching && !state.overGame && !state.busyMessage && !state.arrange && !state.tvStatus.active_game_title;

/** Vesper a-t-il changé de version depuis la dernière fois ? Le message attend que l'accueil soit libre */
export function checkWhatsNew(news = WHATS_NEW) {
  const gp = state.globalProfile;
  const version = state.appUpdate.current_version;
  // Au tout premier démarrage, tout est neuf : l'assistant retient la version
  if (!version || !gp.setup_completed || gp.last_seen_version === version) return;
  const items = newsSince(gp.last_seen_version, version, news);
  if (!items.length || gp.show_whats_new === false) {
    remember(version);
    return;
  }
  const show = () => {
    if (!isFree()) return false;
    openConfirmModal({
      title: t('whatsnew.title', { version }),
      items: items.map((key) => t(key)),
      cancelLabel: t('whatsnew.ok'),
      confirmLabel: t('whatsnew.never'),
      isSafe: true,
      onCancel: () => remember(version),
      onConfirm: () => {
        gp.show_whats_new = false;
        remember(version);
        showToast(t('whatsnew.off'));
      }
    });
    return true;
  };
  const wait = () => show() || setTimeout(wait, 1000);
  wait();
}

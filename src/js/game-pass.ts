/* Catalogue du Game Pass (gamepass.rs) : jeux PC, nouveautés et derniers jours. Seulement pour un abonné : la
   formule est lue dans l'application Xbox de ce PC */
import { invokeBackend } from './backend.js';
import { showToast } from './feedback.js';
import { formatBytes, formatWhen, normalizeText } from './format.js';
import { compareText, isEmulated } from './games.js';
import { renderStage } from './home.js';
import { getIntlLocale, t } from './i18n.js';
import { sameName, storeNames } from './owned.js';
import { pointerHelpText } from './quick-menu.js';
import { refreshSettings } from './settings.js';
import { hasTauri, state } from './state.js';
import { loadCloudGames } from './xcloud.js';
import type { Game, PassEntry } from './types.js';
import type { OwnedGame, PassGame } from './backend-types.js';

export const PASS_TAB = 'gamepass';
export const PASS_NAMES: Record<string, string> = { pc: 'PC Game Pass', essential: 'Essential', premium: 'Premium', ultimate: 'Ultimate' };
const WARNED_KEY = 'vesper.gamepass.warned';

/** Abonné, et le catalogue n'est pas masqué dans Réglages → Jeux et stockage */
const passShown = () => Boolean(state.passPlan) && state.globalProfile.show_game_pass !== false;
export const onPassTab = () => state.screen === 'library' && state.activeFilter === PASS_TAB;

// « Call of Duty®: WWII (Windows) », « Avowed Standard Edition » : les autres boutiques n'écrivent pas tout ça
const EXTRA_WORDS = /\([^)]*\)\s*$|\b(?:for |pour |para |fur |per )?(?:windows(?: 1[01])?|pc)\b|\b(?:standard|edition|edicion|edicao|edizione)\b/g;
export const plainName = (title: string) => sameName(normalizeText(title).replace(EXTRA_WORDS, ' '));

let known: { from: PassGame[] | null; games: Game[] | null; owned: OwnedGame[] | null; plan: string | null; list: PassEntry[] } = { from: null, games: null, owned: null, plan: null, list: [] };

/** Jeux du catalogue qui ne sont pas installés, par nom, comme les autres jeux de l'écran. `pass` garde le reste */
export function getPassGames(): PassEntry[] {
  if (!passShown()) return [];
  const { passGames: from, passPlan: plan, games, ownedGames: owned } = state;
  if (known.from !== from || known.games !== games || known.owned !== owned || known.plan !== plan) {
    const installed = new Set(games.filter((g) => !isEmulated(g)).map((g) => plainName(g.title)));
    const ids = new Set(games.map((g) => g.id));
    const ownedBy = new Map<string, OwnedGame[]>();
    owned.forEach((g) => {
      const name = plainName(g.title);
      ownedBy.set(name, [...(ownedBy.get(name) || []), g]);
    });
    const now = Date.now();
    const list = from
      .filter((p) => p.plans.includes(plan!))
      .filter((p) => !(p.until && Date.parse(p.until) < now)) // parti depuis la dernière lecture
      .filter((p) => !ids.has(`xbox:${p.package}`) && !installed.has(plainName(p.title)))
      .map((p) => ({
        id: `gamepass:${p.id}`,
        store_id: PASS_TAB,
        store_name: 'Game Pass',
        title: p.title,
        cover_data_url: p.cover,
        hero_data_url: p.hero,
        details: { genres: p.genres, year: p.year, developer: p.developer, pegi: p.pegi, description: p.description, local_coop: p.local_coop },
        copies: ownedBy.get(plainName(p.title)) || [],
        pass: p
      }))
      .sort((a, b) => compareText(a.title, b.title));
    known = { from, games, owned, plan, list };
  }
  return known.list;
}

// Microsoft laisse parfois dans ses nouveautés un jeu arrivé l'an dernier
const NEW_FOR = 60 * 86400000;
const isNew = ({ is_new: listed, since }: Pick<PassGame, 'is_new' | 'since'>) => listed && !(since && Date.now() - Date.parse(since) > NEW_FOR);

const byDate = (key: 'since' | 'until', order: number) => (a: PassEntry, b: PassEntry) => (Date.parse(a.pass[key] || '0') - Date.parse(b.pass[key] || '0')) * order;
/** Les derniers arrivés d'abord */
export const newPassGames = () => getPassGames().filter((g) => isNew(g.pass)).sort(byDate('since', -1));
/** Les premiers partis d'abord */
export const leavingPassGames = () => getPassGames().filter((g) => g.pass.is_leaving).sort(byDate('until', 1));

/** Ce que montre l'onglet, avec ses filtres */
export function filteredPassGames() {
  const { show, genre } = state.passFilters;
  const list = show === 'new' ? newPassGames() : show === 'leaving' ? leavingPassGames() : getPassGames();
  return genre ? list.filter((g) => g.details.genres.includes(genre)) : list;
}

export const passGenres = () => [...new Set(getPassGames().flatMap((g) => g.details.genres))].sort(compareText);

const day = (iso: string, month: 'long' | 'short') => new Date(iso).toLocaleDateString(getIntlLocale(), { day: 'numeric', month }).replace(/^1 (?=\p{L})/u, getIntlLocale().startsWith('fr') ? '1er ' : '1 ');

const untilText = (p: PassGame) => (p.until ? t('pass.until', { date: day(p.until, 'long') }) : t('pass.until_soon'));

/** Sur la jaquette : la date de départ, sinon rien */
export const passBadge = ({ pass }: Pick<PassEntry, 'pass'>) => (pass.is_leaving ? (pass.until ? day(pass.until, 'short') : t('pass.until_soon')) : '');

/** Sous le titre */
export function passLine({ pass, copies }: Pick<PassEntry, 'pass' | 'copies'>) {
  return [
    pass.is_leaving ? untilText(pass) : isNew(pass) && pass.since ? t('pass.since', { when: formatWhen(Date.parse(pass.since) / 1000) }) : 'Game Pass',
    pass.size > 0 && formatBytes(pass.size),
    copies.length && t('pass.owned', { stores: storeNames({ copies }) })
  ]
    .filter(Boolean)
    .join(' · ');
}

/** Jeu installé par l'app Xbox et bientôt retiré de l'abonnement : le dire. Vide sinon */
export function passNotice(game: Game) {
  const entry = leavingEntry(game);
  return entry ? untilText(entry) : '';
}

function leavingEntry(game: Game) {
  if (!passShown() || game.store_id !== 'xbox') return null;
  const name = plainName(game.title);
  const entry = state.passGames.find((p) => p.is_leaving && (`xbox:${p.package}` === game.id || plainName(p.title) === name));
  return entry && !(entry.until && Date.parse(entry.until) < Date.now()) ? entry : null;
}

/** Un message par jeu et par date, une seule fois */
function warnLeaving() {
  let warned: string[] = [];
  try {
    warned = JSON.parse(localStorage.getItem(WARNED_KEY)!) || [];
  } catch (_) {}
  const leaving = state.games
    .filter((g) => !g.hidden)
    .map((game) => ({ game, entry: leavingEntry(game) }))
    .filter((l): l is { game: Game; entry: PassGame } => Boolean(l.entry));
  const keyOf = ({ entry }: { entry: PassGame }) => `${entry.id}|${entry.until || ''}`;
  const fresh = leaving.filter((l) => !warned.includes(keyOf(l)));
  try {
    localStorage.setItem(WARNED_KEY, JSON.stringify(leaving.map(keyOf)));
  } catch (_) {}
  if (!fresh.length) return;
  const [{ game, entry }] = fresh;
  const one = fresh.length === 1;
  const title = one ? t('pass.alert_one', { title: game.title }) : t('pass.alert_many', { count: fresh.length });
  const body = one
    ? `${untilText(entry)}. ${t('pass.alert_bought')}`
    : `${fresh.map((l) => l.game.title).join(', ')}. ${t('pass.alert_bought')}`;
  showToast(`${title}. ${body}`, false, { kind: 'warning', title, body });
}

let lastLoad = 0;

/** `loud` : l'utilisateur vient de le demander, un échec se dit */
export async function loadPassGames(loud = false) {
  if (!hasTauri) return;
  const load = ++lastLoad;
  const plan = await invokeBackend('game_pass_plan').catch(() => state.passPlan);
  if (load !== lastLoad) return;
  if (state.passPlan !== plan) {
    state.passPlan = plan;
    if (state.settings.mode) refreshSettings();
  }
  loadCloudGames();
  if (!passShown()) {
    state.passGames = [];
    if (state.activeFilter === PASS_TAB) state.activeFilter = 'all'; // son onglet n'existe plus
    renderStage();
    return;
  }
  try {
    const games = await invokeBackend('game_pass_games');
    if (load !== lastLoad || !passShown()) return;
    state.passGames = games || [];
    renderStage();
    warnLeaving();
  } catch (err) {
    if (loud) showToast(String(err), true); // sinon la liste d'avant reste
  }
}

/** Retour sur Vesper, peut-être depuis l'application Xbox où l'on vient de s'abonner */
export async function checkPassPlan() {
  if (!hasTauri) return;
  const plan = await invokeBackend('game_pass_plan').catch(() => state.passPlan);
  if (plan !== state.passPlan) loadPassGames();
}

/** L'installation se fait sur la page du jeu, qui passe devant Vesper */
export async function openPassPage(game: Pick<PassEntry, 'title' | 'pass'>) {
  if (state.batchMode) return;
  const withPad = state.usingPad;
  try {
    const app = await invokeBackend('open_game_pass_page', { productId: game.pass.id, withPad });
    const body = t('pass.opening', { app, help: withPad ? pointerHelpText() : '' }).trim();
    showToast(`${game.title}. ${body}`, false, { kind: 'info', title: game.title, body });
  } catch (err) {
    showToast(String(err), true);
  }
}

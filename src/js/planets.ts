/* Les planètes : chaque jeu terminé en donne une, la même partout et pour toujours. Son nom est choisi une fois,
   d'après le genre et la jaquette, puis gardé ici : un jeu désinstallé garde la sienne */
import { colorOf } from './ambilight.js';
import { nameKey, normalizeText } from './format.js';
import { keepInPage } from './page-store.js';
import { mapsOf } from './planet-painter.js';
import { allSessions, playedSeconds } from './play-time.js';
import { finishedGames } from './profile-home.js';
import { OWNER, hasTauri, state } from './state.js';
import type { Planet, PlanetKind } from './planet-painter.js';
import type { Game } from './types.js';

const KEY = 'vesper.planets';
const IN_SKY = 5;
const KEPT = 300; // les goûts de la page ont une taille limite, voir page_store.rs
const FULL_SIZE_HOURS = 150;
const FAR_IMAGE_MS = 4000;

/** Un jeu terminé */
export interface Finished {
  id: string;
  title: string;
  /** Null s'il n'est plus installé */
  game: Game | null;
  /** 0 si rien ne le dit */
  at: number;
  /** `at` est bien le jour où il a été fini, pas la dernière partie */
  dated: boolean;
  seconds: number;
  ring: boolean;
  image: string | null;
}

/** Une planète du démarrage. Tout est là : l'écran s'ouvre avant que les jeux soient lus */
export interface SkyPlanet {
  title: string;
  world: string;
  ring: boolean;
  size: number;
}

interface Saved {
  /** jeu -> [titre, planète] */
  games: Record<string, [string, string]>;
  /** Les derniers finis, du plus ancien au plus récent */
  sky: SkyPlanet[];
}

const KINDS: PlanetKind[] = ['earth', 'giant', 'lava', 'ice', 'desert', 'moon', 'mist'];

// Du plus parlant au plus vague, dans les neuf langues des boutiques. Un genre très large hésite entre plusieurs mondes
const WORLDS_OF: [RegExp, PlanetKind[]][] = [
  [/shoot|\btir|dispar|sparat|шутер|シュー|射击|fight|combat|kampf|lucha|picchia|\bluta|фаитинг|格闘|格斗|horr|terror|ужас|хоррор|ホラー|恐怖/, ['lava']],
  [/platform|plate-?forme|plataform|piattaform|платформ|プラットフォ|平台|metroid/, ['ice']],
  [/puzzle|reflexion|ratsel|rompe|rompi|quebra|головолом|パズル|解谜|益智|\bcard|\bcart[ae]|\bkarten|карточ|カード|卡牌/, ['moon']],
  [/racing|course|renn|carrera|\bcorse|corrida|гонк|レース|竞速|sport|deport|спорт|スポーツ|体育/, ['desert']],
  [/simul|симул|シミュ|模拟|sandbox|bac a sable/, ['earth']],
  [/rpg|\brole|rollen|\brol\b|ruolo|ролев|ロール|角色|mmo|massiv/, ['giant', 'earth']],
  [/strat|estrat|стратег|ストラテ|策略/, ['giant', 'mist']],
  [/aventur|adventur|abenteuer|avventur|приключ|アドベンチャー|冒险/, ['desert', 'earth', 'ice']],
  [/action|accion|azione|acao|экш|боевик|アクション|动作/, ['lava', 'giant', 'earth']],
  [/casual|occasionnel|gelegenheit|passatempo|казуал|カジュアル|休闲/, ['mist', 'moon']]
];

export function kindOf(genres: string[], seed: number): PlanetKind {
  const text = genres.map(normalizeText).join(' | ').normalize('NFC');
  const kinds = WORLDS_OF.find(([genre]) => genre.test(text))?.[1] ?? KINDS;
  return kinds[seed % kinds.length];
}

function seedOf(text: string) {
  let h = 2166136261;
  for (const letter of text) h = Math.imul(h ^ letter.codePointAt(0)!, 16777619);
  h = Math.imul(h ^ (h >>> 15), 2246822507);
  return (h ^ (h >>> 13)) >>> 0;
}

/** Des tirages toujours pareils pour cette planète */
export function diceOf(seed: number) {
  let h = seed ^ 0x9e3779b9;
  return () => {
    h = Math.imul(h ^ (h >>> 15), 2246822507);
    h = Math.imul(h ^ (h >>> 13), 3266489909);
    return ((h ^= h >>> 16) >>> 0) / 4294967296;
  };
}

const NAME = new RegExp(`^(${KINDS.join('|')})-(\\d{1,3})-(\\d{1,3})-([0-9a-f]{1,8})$`);

/** Null pour un nom que rien ici n'a choisi : il peut venir d'un fichier de réglages importé */
export function planetOf(world: string, ring: boolean): Planet | null {
  const [, kind, hue, strength, seed] = NAME.exec(world) || [];
  if (!kind) return null;
  const number = parseInt(seed, 16);
  const roll = diceOf(number);
  const tilt = -0.42 + roll() * 0.7;
  const lean = ring ? 0.3 + roll() * 0.1 : 0.12 + roll() * 0.25; // des anneaux se voient de plus haut
  return { world, kind: kind as PlanetKind, hue: Number(hue), strength: Number(strength) / 100, seed: number, ring, tilt, lean };
}

/** De 0 à 1, selon les heures passées */
export const sizeOf = (seconds: number) => Math.min(1, Math.sqrt(seconds / 3600 / FULL_SIZE_HOURS));

let saved: Saved | null = null;

function read(): Saved {
  if (saved) return saved;
  try {
    const { games, sky } = JSON.parse(localStorage.getItem(KEY)!);
    const known = Object.entries({ ...games }).filter((entry): entry is [string, [string, string]] => Array.isArray(entry[1]) && Boolean(planetOf(String(entry[1][1]), false)));
    const last = (Array.isArray(sky) ? sky : []).filter((p) => p && planetOf(String(p.world), false)).slice(-IN_SKY);
    saved = { games: Object.fromEntries(known), sky: last.map((p) => ({ title: String(p.title), world: p.world, ring: Boolean(p.ring), size: Math.min(1, Number(p.size) || 0) })) };
  } catch (_) {
    saved = { games: {}, sky: [] };
  }
  return saved;
}

function save() {
  const { games, sky } = read();
  // Les plus anciennes d'abord : ce sont elles qui partent
  saved = { games: Object.fromEntries(Object.entries(games).slice(-KEPT)), sky };
  keepInPage(KEY, JSON.stringify(saved));
}

/** Celles du démarrage, la dernière née à la fin */
export const skyPlanets = () => read().sky;

/** Tous les jeux finis, du plus ancien au plus récent, même ceux qui ne sont plus installés */
export function finishedForGalaxy(): Finished[] {
  const progress = (state.achievements && state.achievements.games) || [];
  const sessions = new Map(allSessions().map((s) => [s.game_id, s]));
  const list: Finished[] = [];
  const add = (id: string, title: string, game: Game | null, ring: boolean, day: number, image: string | null) => {
    const last = sessions.get(id);
    const at = day || (last ? last.start + last.seconds : 0) || (game && game.last_played_unix) || 0;
    list.push({ id, title, game, at, dated: Boolean(day), seconds: playedSeconds(id), ring, image });
  };
  const lastUnlock = (id: string) => {
    const found = progress.find((p) => p.library_id === id);
    return found && found.unlocked >= found.total ? found.last_unlock : 0;
  };

  for (const { game, platinum, at } of finishedGames()) {
    if (!game.hidden) add(game.id, game.title, game, platinum, at || lastUnlock(game.id), game.cover_data_url || game.hero_data_url || null);
  }
  // Désinstallés : le statut reste, le titre vient de la planète ou des parties
  const installed = new Set(state.games.map((g) => g.id));
  for (const [id, { status, completed_at: at }] of Object.entries(state.gameMeta)) {
    if ((status !== 'completed' && status !== 'platinum') || installed.has(id) || state.hiddenGameIds.includes(id)) continue;
    const title = read().games[id]?.[0] || sessions.get(id)?.title;
    if (title) add(id, title, null, status === 'platinum', at || 0, null);
  }
  // Finis à 100 % sur le compte, sans être sur ce PC. Les comptes sont ceux du premier joueur
  const names = new Set([...state.games, ...list].map((g) => nameKey(g.title)));
  for (const p of state.profile.id === OWNER ? progress : []) {
    if (p.library_id || !p.total || p.unlocked < p.total || state.hiddenGameIds.includes(p.key) || names.has(nameKey(p.title))) continue;
    names.add(nameKey(p.title));
    add(p.key, p.title, null, true, p.last_unlock, p.image);
  }

  // Le même jeu dans deux boutiques ne donne qu'une planète
  const seen = new Set<string>();
  return list
    .sort((a, b) => a.at - b.at || a.title.localeCompare(b.title))
    .filter(({ title }) => !seen.has(nameKey(title)) && seen.add(nameKey(title)));
}

/** La planète de ce jeu, choisie maintenant si c'est la première fois */
export async function worldOf({ id, title, game, image }: Finished) {
  const kept = read().games[id];
  if (kept) return kept[1];
  const seed = seedOf(nameKey(title));
  // Un jeu absent de ce PC n'a qu'une image sur internet, qui peut ne pas répondre
  const far = /^https:/i.test(image || '');
  const late = () => new Promise<null>((done) => setTimeout(done, FAR_IMAGE_MS, null));
  const color = await (far ? Promise.race([colorOf(image), late()]) : colorOf(image));
  // Sans couleur à lire, une teinte discrète
  const [hue, strength] = color || [seed % 360, 0.3];
  const world = [kindOf(game?.details?.genres || [], seed), Math.round(hue) % 360, Math.round(strength * 100), seed.toString(16)].join('-');
  if (color || !far) {
    read().games[id] = [title, world];
    save();
  }
  return world;
}

/** Prépare le ciel du prochain démarrage. Les cartes d'une planète neuve sont fabriquées tout de suite, pas ce jour-là */
export async function refreshSky() {
  // Sans les succès, il manquerait les jeux finis à 100 %
  if (!hasTauri || !state.achievements) return;
  const player = state.profile.id;
  const sky: SkyPlanet[] = [];
  for (const game of finishedForGalaxy().slice(-IN_SKY)) {
    sky.push({ title: game.title, world: await worldOf(game), ring: game.ring, size: Math.round(sizeOf(game.seconds) * 100) / 100 });
  }
  if (player !== state.profile.id || JSON.stringify(sky) === JSON.stringify(read().sky)) return;
  const known = new Set(read().sky.map((p) => p.world));
  read().sky = sky;
  save();
  for (const { world } of sky) {
    if (!known.has(world)) await Promise.all(mapsOf(world).map((url) => fetch(url))).catch(() => {});
  }
}

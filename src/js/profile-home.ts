/* Le profil : son résumé, le mur des jeux finis, la bannière et les jeux préférés */
import { saveLayout } from './arrange.js';
import { awayGame, awayGames } from './away.js';
import { showToast } from './feedback.js';
import { capitalize, escapeHtml, formatDay, formatPlayed, formatUnlockDate, formatWhen, nameKey, parseDay, safeColor } from './format.js';
import { openGalaxy } from './galaxy.js';
import { openGameHub } from './game-hub.js';
import { getGameRating, isFinished, renderStarsText, saveGameMeta } from './game-meta.js';
import { compareText, getVisibleGames } from './games.js';
import { refreshGameFacts, showScreen } from './home.js';
import { getIntlLocale, t, tCount } from './i18n.js';
import { installOwnedGame, storeCopies } from './owned.js';
import { importBanner, ownPicture } from './picture.js';
import { planetTitle } from './planets.js';
import { allSessions, lastSession, playedSeconds } from './play-time.js';
import { achievementsOfGame, getProfileSettings, isPlatinumProgress, openAchievements } from './profile.js';
import { askInSettings, closeSettings, leaveSettings, refreshSettings, renderSettings, settingsHeadHtml, showSettingsCategory } from './settings.js';
import { OWNER, hasTauri, state } from './state.js';
import { SHARP_WIDTH, openYear } from './year.js';
import type { Game, SettingsCategory, SettingsPickState, SettingsRow } from './types.js';

const SHOWCASE_MAX = 3;
const GRID = 6; // jaquettes par ligne, comme --grid dans styles.css

type PickKind = SettingsPickState['kind'];

export interface FinishedGame {
  game: Game;
  platinum: boolean;
  rating: number;
  at: number;
  played: number;
  /** Pas installé */
  away: boolean;
}

/* Des tuiles à la place des lignes : ce sont toujours des lignes de Réglages, dessinées autrement */

/** Où mène une flèche entre des rangées de tuiles. Null au bord : à gauche, on revient aux catégories */
const between =
  (lengths: number[], isGrid = false) =>
  (index: number, action: string): number | null => {
    let row = 0;
    let col = index;
    while (col >= lengths[row]) col -= lengths[row++];
    if (action === 'left') return col ? index - 1 : null;
    if (action === 'right') return col < lengths[row] - 1 ? index + 1 : null;
    const to = row + (action === 'down' ? 1 : -1);
    if (!lengths[to]) return null;
    const share = isGrid ? col : Math.round((col / Math.max(1, lengths[row] - 1)) * (lengths[to] - 1));
    return lengths.slice(0, to).reduce((sum, n) => sum + n, 0) + Math.min(share, lengths[to] - 1);
  };

const gridRows = (count: number) => Array.from({ length: Math.ceil(count / GRID) }, (_, i) => Math.min(GRID, count - i * GRID));

const tile = (index: number, look: string, inner: string, pressed?: boolean) =>
  `<button type="button" class="set-row ${look}" data-row="${index}" ${pressed == null ? '' : `aria-pressed="${pressed}"`}>${inner}</button>`;

const pictureHtml = (src: string | null | undefined, title: string) =>
  src ? `<img src="${escapeHtml(src)}" alt="" loading="lazy" />` : `<b>${escapeHtml(title)}</b>`;

const gameTile = (row: SettingsRow, index: number) =>
  tile(
    index,
    `game-tile ${row.chosen ? 'is-chosen' : ''}`,
    `<span class="game-tile-art">${pictureHtml(row.poster, row.label)}<i class="game-tile-badge">${escapeHtml(row.badge || '')}</i></span>
      ${row.game === null ? '' : `<span class="game-tile-name">${escapeHtml(row.label)}</span>`}${row.hint ? `<small>${escapeHtml(row.hint)}</small>` : ''}`,
    row.chosen
  );

/** Un bouton, avec ce qu'il fait dessous */
export const actionTile = (row: Pick<SettingsRow, 'label' | 'hint'>, index: number) =>
  tile(index, 'action-tile', `<span class="set-label">${escapeHtml(row.label)}${row.hint ? `<small>${escapeHtml(row.hint)}</small>` : ''}</span>`);

/** Rien à montrer : une phrase et ce qu'on peut faire, pour que ✕ réponde toujours */
export function emptyCategory(category: Pick<SettingsCategory, 'id' | 'label' | 'icon'>, note: string, row: SettingsRow): SettingsCategory {
  return {
    ...category,
    note,
    rows: [row],
    html: `<div class="profile-empty"><p class="set-note">${escapeHtml(note)}</p>${actionTile(row, 0)}</div>`,
    next: between([1])
  };
}

/** Aller à une autre catégorie du profil, sur sa première ligne */
export const goTo = (id: string) => showSettingsCategory(getProfileSettings().findIndex((c) => c.id === id), 'rows');

/** Choisir un jeu dans la Bibliothèque : il n'y a encore rien à montrer ici */
export const playSomethingRow = (): SettingsRow => ({
  id: 'play',
  label: t('profile.play_go'),
  hint: t('profile.play_go_hint'),
  run: () => {
    closeSettings();
    showScreen('library');
  }
});

/* Bannière et jeux préférés */

const findGame = (id: string | null | undefined) => (id && state.games.find((g) => g.id === id && !g.hidden)) || null;
/** Un jeu désinstallé ou masqué n'est plus montré ; il revient s'il est réinstallé */
const showcaseGames = () => (state.layout.showcase || []).map(findGame).filter((g): g is Game => Boolean(g)).slice(0, SHOWCASE_MAX);

/** `layout.banner` quand c'est l'image importée, et non un jeu */
const OWN = 'own';

interface Banner {
  /** Un jeu, ou `OWN` */
  id: string;
  src: string;
  title: string;
}

function bannerOf(id: string): Banner | null {
  const { banner_picture: picture } = state.layout;
  if (id === OWN) return picture ? { id, src: ownPicture(picture, true), title: t('profile.avatar_mine') } : null;
  const game = findGame(id);
  return game && game.hero_data_url ? { id, src: game.hero_data_url, title: game.title } : null;
}
const currentBanner = () => bannerOf(state.layout.banner);

/** La partie visible : haut ou gauche, bas ou droite, sinon le centre */
const placeClass = (position: string) => (position ? `at-${position}` : '');

function bannerImage(banner: Banner | null, look = '') {
  if (!banner) return '';
  const place = banner.id === state.layout.banner ? placeClass(state.layout.banner_position) : '';
  return `<img class="${[look, place, banner.id === OWN && 'is-own'].filter(Boolean).join(' ')}" src="${escapeHtml(banner.src)}" alt="" decoding="sync" />`;
}

/** L'image dépasse sur les côtés, comme celles de Steam : c'est de gauche à droite qu'elle se place */
let isCutOnSides = false;

document.addEventListener(
  'load',
  ({ target }) => {
    const img = target as HTMLImageElement | null;
    if (!img || !img.matches || !img.matches('.profile-banner img')) return;
    // Une image de Nintendo DS se verrait pixel par pixel : elle passe floue, comme dans le Bilan. La sienne, on l'a voulue
    img.classList.toggle('is-soft', !img.classList.contains('is-own') && img.naturalWidth < SHARP_WIDTH);
    if (state.settings.mode !== 'profile' || state.settings.pick) return;
    const isWider = img.naturalWidth * img.clientHeight > img.naturalHeight * img.clientWidth;
    if (isWider === isCutOnSides) return;
    isCutOnSides = isWider;
    refreshSettings();
  },
  true
);

/** Derrière tout l'écran. Toujours là pendant qu'on la choisit : l'aperçu s'y fait */
export function bannerHtml() {
  const banner = currentBanner();
  const choosing = state.settings.pick && state.settings.pick.kind === 'banner';
  return banner || choosing ? `<div class="profile-banner" aria-hidden="true">${bannerImage(banner, 'on')}</div>` : '';
}

export function showcaseHtml() {
  const games = showcaseGames();
  return games.length
    ? `<div class="profile-showcase">${games.map((g) => `<span title="${escapeHtml(g.title)}">${pictureHtml(g.cover_data_url, g.title)}</span>`).join('')}</div>`
    : '';
}

/** Montre une position sans l'enregistrer. `isTrying` : la bannière passe en pleine lumière */
function showPosition(position: string, isTrying: boolean) {
  const box = document.querySelector('#settingsHead .profile-banner');
  const image = box && box.querySelector('img.on');
  if (!image) return;
  image.classList.remove('at-start', 'at-end');
  if (position) image.classList.add(placeClass(position));
  box.classList.toggle('is-framing', isTrying);
}

function positionRow(): SettingsRow {
  return {
    id: 'banner-position',
    label: t('profile.banner_position'),
    hint: t('profile.banner_position_hint'),
    value: state.layout.banner_position,
    options: [
      { value: 'start', label: isCutOnSides ? t('profile.banner_left') : t('profile.banner_top') },
      { value: '', label: t('profile.banner_center') },
      { value: 'end', label: isCutOnSides ? t('profile.banner_right') : t('profile.banner_bottom') }
    ],
    preview: (value) => showPosition(String(value), true),
    cancelPreview: () => showPosition(state.layout.banner_position, false),
    choose: (value) => {
      state.layout.banner_position = String(value);
      saveLayout();
      renderSettings();
    }
  };
}

export function lookRows(): SettingsRow[] {
  const banner = currentBanner();
  const games = showcaseGames();
  return [
    {
      id: 'banner',
      label: t('profile.banner'),
      hint: t('profile.banner_hint'),
      ...(banner && { wide: banner.src }),
      text: banner ? banner.title : t('profile.banner_none'),
      run: () => openPick('banner')
    },
    ...(banner ? [positionRow()] : []),
    {
      id: 'showcase',
      label: t('profile.showcase'),
      hint: t('profile.showcase_hint'),
      text: games.map((g) => g.title).join(', ') || t('profile.showcase_none'),
      run: () => openPick('showcase')
    }
  ];
}

let previewTimer: ReturnType<typeof setTimeout> | null = null;

/** L'image sous le cadre passe en fondu derrière le nom, une fois qu'on s'y arrête */
function previewBanner(banner: Banner | null) {
  if (previewTimer) clearTimeout(previewTimer);
  previewTimer = setTimeout(() => {
    const { pick } = state.settings;
    if (!pick || pick.kind !== 'banner') return;
    const box = document.querySelector('#settingsHead .profile-banner');
    if (!box) return;
    const before = [...box.children];
    const shown = before[before.length - 1];
    if (shown && banner && shown.getAttribute('src') === banner.src) return;
    if (banner) box.insertAdjacentHTML('beforeend', bannerImage(banner));
    const image = banner && (box.lastElementChild as HTMLImageElement | null);
    const reveal = () => {
      if (image) image.classList.add('on');
      before.forEach((el) => el.classList.remove('on'));
      setTimeout(() => before.forEach((el) => el.remove()), 320);
    };
    // Une fois dans la page, pour que le fondu ait un départ
    if (image) Promise.resolve(image.decode && image.decode()).catch(() => {}).then(() => requestAnimationFrame(reveal));
    else reveal();
  }, 140);
}

/** Une autre image repart du centre : la position de la précédente ne lui va pas */
function setBanner(id: string, picture = state.layout.banner_picture) {
  const { layout } = state;
  if (id !== layout.banner || picture !== layout.banner_picture) layout.banner_position = '';
  Object.assign(layout, { banner: id, banner_picture: picture });
  saveLayout();
}

let importing = false;

/** Sa propre image, mise aussitôt. Si on renonce, on choisit encore */
async function importOwnBanner() {
  if (importing) return;
  importing = true;
  const chosenIn = state.settings;
  try {
    const picture = await importBanner();
    if (!picture) return;
    setBanner(OWN, picture);
    if (state.settings === chosenIn) leaveSettings();
  } catch (err) {
    showToast(String(err), true);
  } finally {
    importing = false;
  }
}

/** Avant les jeux : aucune, importer, et celle déjà importée */
function ownBannerRows(): SettingsRow[] {
  const { banner, banner_picture: picture } = state.layout;
  const choose = (id: string) => () => {
    setBanner(id);
    leaveSettings();
  };
  return [
    { id: '', label: t('profile.banner_none'), poster: '', chosen: !currentBanner(), game: null, run: choose('') },
    { id: 'import', label: `+ ${t('profile.avatar_import')}`, poster: '', game: null, run: importOwnBanner },
    ...(picture ? [{ id: OWN, label: t('profile.avatar_mine'), poster: ownPicture(picture), chosen: banner === OWN, run: choose(OWN) }] : [])
  ];
}

/* Choisir un jeu, en jaquettes */

const playedText = (gameId: string) => {
  const seconds = playedSeconds(gameId);
  return seconds >= 60 ? formatPlayed(seconds) : '';
};
const byPlayed = (a: Game, b: Game) => playedSeconds(b.id) - playedSeconds(a.id);

interface PickConfig {
  note: string;
  games(): Game[];
  choose(game: Game | null): void;
}

const PICKS: Record<PickKind, PickConfig> = {
  finished: {
    note: 'profile.wall_pick',
    games: () => {
      const done = new Set(finishedAway().map((f) => nameKey(f.game.title)));
      return [...getVisibleGames().filter((g) => !finishing(g)), ...awayGames().filter((g) => !done.has(nameKey(g.title)))].sort(byPlayed);
    },
    choose: (game) => {
      if (!game) return;
      askFinishDay(game.title, 0, (at) => {
        markFinished(game, at);
        refreshGameFacts();
        leaveSettings();
        const row = finishedGames().findIndex((f) => f.game.id === game.id);
        if (row >= 0) state.settings.row = row + 1; // la première ligne est le bouton
        renderSettings();
        showToast(t('profile.wall_added', { game: game.title }), false, { kind: 'success' });
      });
    }
  },
  banner: {
    note: 'profile.banner_pick',
    games: () => getVisibleGames().filter((g) => g.hero_data_url).sort(byPlayed),
    choose: (game) => {
      setBanner(game ? game.id : '');
      leaveSettings();
    }
  },
  showcase: {
    note: 'profile.showcase_pick',
    // Ceux déjà choisis d'abord, pour les enlever sans les chercher
    games: () => {
      const chosen = showcaseGames();
      return [...chosen, ...getVisibleGames().filter((g) => !chosen.includes(g)).sort(byPlayed)];
    },
    choose: (game) => {
      if (!game) return;
      const ids = showcaseGames().map((g) => g.id);
      if (!ids.includes(game.id) && ids.length >= SHOWCASE_MAX) {
        showToast(t('profile.showcase_full'));
        return;
      }
      state.layout.showcase = ids.includes(game.id) ? ids.filter((id) => id !== game.id) : [...ids, game.id];
      saveLayout();
      refreshChosen();
    }
  }
};

/** Les numéros et le profil changent en place : redessiner la grille ferait clignoter ses jaquettes */
function refreshChosen() {
  const { rows } = pickCategory();
  document.getElementById('settingsHead')!.innerHTML = settingsHeadHtml();
  document.querySelectorAll<HTMLElement>('#settingsRows .game-tile').forEach((el, i) => {
    const chosen = Boolean(rows[i].chosen);
    el.classList.toggle('is-chosen', chosen);
    el.setAttribute('aria-pressed', String(chosen));
    el.querySelector<HTMLElement>('.game-tile-badge')!.textContent = rows[i].badge ?? '';
  });
}

export function openPick(kind: PickKind) {
  // L'ordre reste celui de l'ouverture : rien ne bouge sous le cadre pendant qu'on choisit
  const ids = PICKS[kind].games().map((g) => g.id);
  const row = kind === 'banner' ? Math.max(0, [...ownBannerRows().map((r) => r.id), ...ids].indexOf(state.layout.banner)) : 0;
  state.settings = { mode: 'profile', pick: { kind, ids }, category: 0, row, zone: 'rows', picker: null, back: state.settings };
  document.getElementById('settingsRows')!.scrollTop = 0;
  renderSettings();
}

export function pickCategory(): SettingsCategory {
  const { kind, ids } = state.settings.pick!;
  const { note, choose } = PICKS[kind];
  const showcase = showcaseGames();
  const known = new Map([...(kind === 'finished' ? awayGames() : []), ...state.games].map((g) => [g.id, g]));
  // Demandée plusieurs fois par appui, avec toute la bibliothèque : seul ce qui se lit est calculé
  const rows: SettingsRow[] = ids
    .map((id) => known.get(id))
    .filter((g): g is Game => Boolean(g))
    .map((game) => {
      const place = kind === 'showcase' ? showcase.indexOf(game) : -1;
      return {
        label: game.title,
        get hint() {
          return [playedText(game.id), !isInstalled(game) && t('owned.not_installed')].filter(Boolean).join(' · ');
        },
        poster: game.cover_data_url || '',
        badge: place >= 0 ? String(place + 1) : '',
        chosen: kind === 'showcase' ? place >= 0 : kind === 'banner' ? game.id === state.layout.banner : undefined,
        game,
        run: () => choose(game)
      };
    });
  if (kind === 'banner') rows.unshift(...ownBannerRows());
  const title = t(rows.length ? note : 'profile.pick_none');
  if (!rows.length) return emptyCategory({ label: title }, title, { label: t('settings.back'), run: leaveSettings });
  return {
    label: title,
    rows,
    get html() {
      return `<div class="profile-pick is-${kind}"><h3>${escapeHtml(title)}</h3><div class="game-grid">${rows.map(gameTile).join('')}</div></div>`;
    },
    next: between(gridRows(rows.length), true),
    onFocus: kind === 'banner' ? (row) => previewBanner(rows[row].id === 'import' ? currentBanner() : bannerOf(rows[row].game?.id ?? rows[row].id ?? '')) : undefined
  };
}

/* Mur des jeux finis */

/** Fini d'après le joueur, ou par ses succès : { platinum }, ou null */
function finishing(game: Game) {
  const { status } = (state.gameMeta && state.gameMeta[game.id]) || {};
  const progress = achievementsOfGame(game.id);
  const platinum = status === 'platinum' || isPlatinumProgress(progress);
  return platinum || status === 'completed' ? { platinum } : null;
}

const isInstalled = (game: Game) => state.games.some((g) => g.id === game.id);

const markFinished = (game: Game, at: number) => saveGameMeta(game.id, { status: 'completed', completed_at: at, title: game.title });

/** Le jour où un jeu a été fini. Rien d'écrit : aujourd'hui */
export function askFinishDay(title: string, current: number, save: (at: number) => unknown) {
  const example = formatDay(new Date(new Date().getFullYear() - 1, 11, 25).getTime() / 1000);
  askInSettings({
    label: title,
    input: {
      current: current ? formatDay(current) : '',
      maxLength: 10,
      note: t('profile.finish_day_ask', { date: example }),
      save: (text) => {
        const at = text ? parseDay(text) : Math.floor(Date.now() / 1000);
        if (at) return save(at);
        showToast(t('profile.finish_day_invalid', { date: example }), true);
        askFinishDay(title, current, save);
      }
    }
  });
}

/** Change le jour d'un jeu déjà fini, dans toutes ses boutiques */
export const changeFinishDay = (title: string, ids: string[], current: number) =>
  askFinishDay(title, current, (at) => {
    ids.forEach((id) => saveGameMeta(id, { completed_at: at }));
    showToast(t('galaxy.finished_on', { date: formatUnlockDate(at) }), false, { kind: 'success' });
  });

/** Finis sans être sur ce PC : le statut reste, le nom vient de la boutique ou de ce que Vesper a gardé */
function finishedAway(): FinishedGame[] {
  const complete = new Set(
    ((state.profile.id === OWNER && state.achievements?.games) || []).filter(isPlatinumProgress).map((p) => nameKey(p.title))
  );
  const installed = new Set(state.games.map((g) => g.id));
  const done: FinishedGame[] = [];
  for (const [id, meta] of Object.entries(state.gameMeta || {})) {
    if (!isFinished(meta.status) || installed.has(id) || state.hiddenGameIds.includes(id)) continue;
    const known = awayGame(id);
    const title = known?.title || meta.title || planetTitle(id) || lastSession(id)?.title;
    if (!title) continue;
    const game: Game = { store_id: id.split(':')[0], store_name: '', ...known, id, title };
    const platinum = meta.status === 'platinum' || complete.has(nameKey(title));
    done.push({ game, platinum, rating: getGameRating(id), at: Number(meta.completed_at) || 0, played: playedSeconds(id), away: true });
  }
  return done;
}

/** Il n'a pas de fiche : l'installer, le mettre sur le mur ou l'en retirer */
export function askAway(game: Game) {
  const name = nameKey(game.title);
  const done = finishedAway().filter((f) => nameKey(f.game.title) === name);
  const copies = storeCopies({ copies: game.copies || [] });
  askInSettings({
    label: game.title,
    options: [
      ...copies.map((copy) => ({ value: copy.id, label: t('owned.install'), sub: copy.store_name })),
      ...(done.length ? [{ value: 'day', label: t('profile.finish_day_change'), sub: done[0].at ? formatUnlockDate(done[0].at) : null }] : []),
      { value: 'wall', label: t(done.length ? 'profile.wall_remove' : 'profile.wall_put') }
    ],
    choose: async (value) => {
      const copy = copies.find((c) => c.id === value);
      if (copy) {
        await installOwnedGame(copy);
        return;
      }
      const say = (key: string) => {
        renderSettings();
        showToast(t(key, { game: game.title }), false, { kind: 'success' });
      };
      if (value === 'day') changeFinishDay(game.title, done.map((f) => f.game.id), done[0].at);
      else if (done.length) {
        done.forEach((f) => saveGameMeta(f.game.id, { status: '' }));
        say('profile.wall_removed');
      } else {
        askFinishDay(game.title, 0, (at) => {
          markFinished(game, at);
          say('profile.wall_added');
        });
      }
    }
  });
}

/** Les plus beaux d'abord : à 100 %, les mieux notés, puis les derniers finis */
export function finishedGames(): FinishedGame[] {
  const byName = new Map<string, FinishedGame>();
  for (const game of state.games) {
    const finish = finishing(game);
    if (!finish) continue;
    const { completed_at: at } = (state.gameMeta && state.gameMeta[game.id]) || {};
    const entry: FinishedGame = { game, ...finish, rating: getGameRating(game.id), at: Number(at) || 0, played: playedSeconds(game.id), away: false };
    const name = nameKey(game.title);
    const prev = byName.get(name);
    if (!prev) {
      byName.set(name, entry);
    } else {
      // Le même jeu installé dans deux boutiques n'apparaît qu'une fois sur le mur
      const pick = Number(entry.platinum) > Number(prev.platinum) || entry.rating > prev.rating ? entry : prev;
      byName.set(name, {
        ...pick,
        platinum: prev.platinum || entry.platinum,
        rating: Math.max(prev.rating, entry.rating),
        at: Math.max(prev.at, entry.at),
        played: Math.max(prev.played, entry.played)
      });
    }
  }
  // Fini dans une boutique et installé par une autre : une seule fois
  for (const finish of finishedAway()) {
    const name = nameKey(finish.game.title);
    if (!byName.has(name)) byName.set(name, finish);
  }
  return [...byName.values()].sort(
    (a, b) =>
      Number(b.platinum) - Number(a.platinum) || b.rating - a.rating || b.at - a.at || b.played - a.played || compareText(a.game.title, b.game.title)
  );
}

function wallNote(done: FinishedGame[]) {
  const intl = getIntlLocale();
  const platinum = done.filter((e) => e.platinum).length;
  const rated = done.filter((e) => e.rating > 0);
  const average = rated.reduce((sum, e) => sum + e.rating, 0) / rated.length;
  return [
    tCount(done.length, 'profile.completed_one', 'profile.completed_other'),
    platinum && t('profile.wall_platinum_count', { count: platinum.toLocaleString(intl) }),
    rated.length && t('profile.wall_avg_rating', { avg: average.toLocaleString(intl, { maximumFractionDigits: 1 }) })
  ]
    .filter(Boolean)
    .join(' · ');
}

export function wallCategory(): SettingsCategory {
  const wall = { id: 'wall', label: t('profile.completed_wall') };
  const add: SettingsRow = { id: 'wall-add', label: t('profile.wall_add'), hint: t('profile.wall_add_hint'), run: () => openPick('finished') };
  const done = finishedGames();
  if (!done.length) return emptyCategory(wall, t('profile.wall_empty'), add);
  const games: SettingsRow[] = done.map(({ game, platinum, rating, away }) => ({
    label: game.title,
    get hint() {
      return [renderStarsText(rating), playedText(game.id), away && t('owned.not_installed')].filter(Boolean).join(' · ');
    },
    poster: game.cover_data_url || '',
    badge: platinum ? t('profile.badge_100') : '',
    run: () => {
      if (away) {
        askAway(game);
        return;
      }
      closeSettings();
      openGameHub(game.id);
    }
  }));
  const note = wallNote(done);
  return {
    ...wall,
    note,
    rows: [add, ...games],
    next: between([1, ...gridRows(games.length)], true),
    get html() {
      return `<div class="profile-wall"><div class="profile-wall-head">${actionTile({ label: add.label }, 0)}<p class="set-note">${escapeHtml(note)}</p></div>
        <div class="game-grid">${games.map((row, i) => gameTile(row, i + 1)).join('')}</div></div>`;
    }
  };
}

/* Résumé */

/** Les sept derniers jours, aujourd'hui compris : le temps de chaque jour, et le jeu qui en a pris le plus */
export function lastDays(now = new Date()) {
  const days = Array.from({ length: 7 }, (_, i) => ({ date: new Date(now.getFullYear(), now.getMonth(), now.getDate() - 6 + i), seconds: 0 }));
  const games = new Map<string, number>();
  let total = 0;
  for (const s of allSessions()) {
    const day = days.findLast((d) => s.start * 1000 >= d.date.getTime());
    if (!day) continue;
    day.seconds += s.seconds;
    total += s.seconds;
    games.set(s.title, (games.get(s.title) || 0) + s.seconds);
  }
  const [top] = [...games].sort((a, b) => b[1] - a[1]);
  return { days, total, top: top ? top[0] : '' };
}

function weekHtml() {
  const { days, total, top } = lastDays();
  const longest = Math.max(...days.map((d) => d.seconds), 1);
  const letter = (date: Date) => date.toLocaleDateString(getIntlLocale(), { weekday: 'narrow' });
  return `<span class="overview-week">
      <span class="overview-title">${escapeHtml(t('profile.week'))}</span>
      <strong>${escapeHtml(total >= 60 ? formatPlayed(total) : t('profile.week_none'))}</strong>
      ${total >= 60 && top ? `<span class="overview-sub">${escapeHtml(t('profile.week_top', { game: top }))}</span>` : ''}
    </span>
    <span class="overview-days" aria-hidden="true">${days
      .map((d) => `<span class="${d.seconds ? '' : 'is-empty'}"><i style="--h:${(d.seconds / longest).toFixed(3)}"></i>${escapeHtml(letter(d.date))}</span>`)
      .join('')}</span>`;
}

/** « 152 succès dans 8 jeux » : le nombre en grand, la phrase entière dans chaque langue */
const countHtml = (count: number, text: string) => {
  const n = count.toLocaleString(getIntlLocale());
  return `<span class="${text.startsWith(n) ? 'is-first' : ''}">${escapeHtml(text).replace(n, `<strong>${n}</strong>`)}</span>`;
};
const shortDate = (unix: number) => new Date(unix * 1000).toLocaleDateString(getIntlLocale(), { day: 'numeric', month: 'short' });

/** Ce que le joueur a débloqué et fini, quatre lignes au plus */
function countsHtml() {
  const done = finishedGames();
  const data = state.achievements;
  if (!data) return hasTauri ? `<span class="overview-sub">${escapeHtml(t('profile.ach_loading'))}</span>` : '';
  const unlocked = data.games.reduce((sum, g) => sum + g.unlocked, 0);
  const played = data.games.filter((g) => g.unlocked).length;
  // Comme au Mur, plus ce qui est fini sur les comptes sans être sur ce PC
  const onWall = new Set(done.map((f) => nameKey(f.game.title)));
  const awayKeys = new Set<string>();
  for (const g of data.games) {
    if (g.library_id || !isPlatinumProgress(g) || state.hiddenGameIds.includes(g.key)) continue;
    const key = nameKey(g.title);
    if (!onWall.has(key)) awayKeys.add(key);
  }
  const away = awayKeys.size;
  const complete = done.filter((g) => g.platinum).length + away;
  const finished = done.length + away;
  return [
    unlocked &&
      countHtml(unlocked, tCount(played, 'profile.head_ach_one', 'profile.head_ach_other', { unlocked: unlocked.toLocaleString(getIntlLocale()), games: played })),
    complete && countHtml(complete, tCount(complete, 'profile.head_complete_one', 'profile.head_complete_other')),
    finished > complete && countHtml(finished, tCount(finished, 'profile.completed_one', 'profile.completed_other')),
    data.retro_user && countHtml(data.retro_points, tCount(data.retro_points, 'profile.head_retro_one', 'profile.head_retro_other')),
    data.xbox_gamerscore && countHtml(data.xbox_gamerscore, `${data.xbox_gamerscore.toLocaleString(getIntlLocale())} G (Xbox)`)
  ]
    .filter(Boolean)
    .slice(0, 4)
    .join('');
}

/** Les trois derniers succès, sinon les trois derniers jeux */
function latest(): { title: string; rows: SettingsRow[] } {
  const data = state.achievements;
  if (data && data.recent.length) {
    return {
      title: t('profile.recent_achievements'),
      rows: data.recent.slice(0, 3).map((a) => ({
        label: a.title,
        hint: a.game_title,
        note: a.unlocked_at ? shortDate(a.unlocked_at) : null,
        icon: a.icon || '',
        run: () => {
          const progress = data.games.find((g) => g.key === a.game_key);
          if (progress) openAchievements(progress);
          else goTo('recent');
        }
      }))
    };
  }
  const last = new Map<string, number>();
  allSessions().forEach((s) => findGame(s.game_id) && last.set(s.game_id, s.start));
  const games = [...last].sort((a, b) => b[1] - a[1]).slice(0, 3);
  return {
    title: t('home.row.recent'),
    rows: games.map(([id, start]) => {
      const game = findGame(id)!;
      return {
        label: game.title,
        hint: capitalize(formatWhen(start)),
        poster: game.cover_data_url || '',
        run: () => {
          closeSettings();
          openGameHub(id);
        }
      };
    })
  };
}

const latestTile = (row: SettingsRow, index: number) =>
  tile(
    index,
    'latest-tile',
    `<span class="set-thumb ${row.poster != null ? 'poster' : 'icon'}">${row.poster || row.icon ? `<img src="${escapeHtml(row.poster || row.icon)}" alt="" />` : ''}</span>
      <span class="set-label"><span>${escapeHtml(row.label)}</span><small><span>${escapeHtml(row.hint)}</span>${row.note ? `<span>· ${escapeHtml(row.note)}</span>` : ''}</small></span>`
  );

/** Ce que le profil montre en s'ouvrant */
export function overviewCategory(): SettingsCategory {
  const year = new Date().getFullYear();
  const counts = countsHtml();
  const waiting = hasTauri && !state.achievements;
  const { title, rows: last } = waiting ? { title: t('profile.recent_achievements'), rows: [] } : latest();
  const rows: SettingsRow[] = [
    { label: t('profile.week'), run: () => goTo('playtime') },
    counts
      ? { label: t('profile.achievements_by_game'), run: () => goTo('achievements') }
      : { label: t('profile.add_account'), hint: t('profile.add_account_hint'), run: () => goTo('accounts') },
    ...last,
    { id: 'galaxy', label: t('galaxy.title'), hint: t('galaxy.hint'), run: () => openGalaxy() },
    { id: 'year', label: t('profile.year_open', { year }), hint: t('profile.year_open_hint'), run: () => openYear(year) },
    { id: 'customize', label: t('profile.customize'), hint: t('profile.customize_hint'), run: () => goTo('identity') }
  ];
  const after = 2 + last.length;
  return {
    id: 'overview',
    label: t('profile.overview'),
    rows,
    get html() {
      return `<div class="profile-overview" style="--player:${safeColor(state.profile.color)}">
        <div class="overview-line">
          ${tile(0, 'overview-tile is-week', weekHtml())}
          ${counts ? tile(1, 'overview-tile is-counts', counts) : actionTile(rows[1], 1)}
        </div>
        ${last.length || waiting ? `<h3>${escapeHtml(title)}</h3><div class="overview-latest">${waiting ? '<i></i><i></i><i></i>' : last.map((row, i) => latestTile(row, 2 + i)).join('')}</div>` : ''}
        <div class="overview-line is-even">${rows.slice(after).map((row, i) => actionTile(row, after + i)).join('')}</div>
      </div>`;
    },
    next: between([2, last.length, rows.length - after].filter(Boolean))
  };
}

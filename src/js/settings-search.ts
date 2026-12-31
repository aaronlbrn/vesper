/* Recherche dans les Réglages : une phrase, avec les mots de chacun, et les réglages qui y répondent.
   Tout se passe ici, sans rien envoyer : chaque mot compte selon l'endroit où il est trouvé, et selon sa rareté */
import { getLocale } from './i18n.js';
import { searchWords } from './search-words.js';
import type { SettingsCategory, SettingsRow } from './types.js';

export interface SearchEntry {
  /** Son écran et sa ligne : de quoi le retrouver quand les lignes sont refaites */
  key: string;
  place: string;
  row: SettingsRow;
}

const MOST = 8;

/** Des mots qui ne disent rien du réglage cherché */
const EMPTY_WORDS: Record<string, string> = {
  fr: 'le la les un une des de du au aux et ou est sont ce cet cette ces ça mon ma mes ton ta tes votre vos notre nos je tu il elle on nous vous ils me te se que qui quoi quand comment pourquoi pour par sur sous dans avec sans en ne pas plus moins trop très tout tous toute toutes veux veut voudrais voulez peux peut faire fait mettre mets changer change modifier régler réglage réglages paramètre paramètres est-ce ai as avoir être suis vesper',
  en: 'the a an of to in on at is are it its this that these my your our i me you we they and or for with without from by be do does don how what when why which where not no too very all want would like can could make set put change adjust setting settings option vesper',
  es: 'el la los las un una unos unas de del al y o es son esta este esto estos mi mis tu tus su sus yo me te se que qué como cómo cuando por para con sin en no muy demasiado más menos todo todos quiero quisiera puedo puede hacer poner cambiar ajustar ajuste ajustes opción lo vesper',
  de: 'der die das den dem des ein eine einen einem einer und oder ist sind es ich du mich mir mein meine meinen meinem meiner dein deine ihr wir sie man zu zum zur im in am an auf aus von vom mit ohne für bei nicht kein keine sehr alle alles will möchte kann können machen ändern einstellen einstellung einstellungen wie was wenn wann warum wo vesper',
  it: 'il lo la i gli le un uno una di del della dei delle dello al alla ai alle e o è sono questo questa mio mia miei mie tuo tua io mi ti si che chi come quando perché per con senza in nel nella su sul sulla da dal dalla non troppo molto più meno tutto tutti voglio vorrei posso può fare mettere cambiare regolare impostazione impostazioni vesper',
  pt: 'o a os as um uma uns umas de do da dos das ao à e ou é são este esta isto meu minha meus minhas seu sua eu me te se que quem como quando por para com sem em no na nos nas não muito demais mais menos tudo todos quero queria posso pode fazer colocar mudar ajustar configuração configurações está vesper',
  ru: 'и или в во на с со к ко у о об от до за из по под над не ни это этот эта эти мой моя мои мне меня я ты вы мы он она они как что когда где почему для без очень слишком всё все хочу можно могу сделать изменить настроить настройка настройки бы же vesper',
  ja: 'vesper',
  zh: 'vesper'
};

const CJK = /[\u3040-\u30ff\u3400-\u9fff]/;
const HIRAGANA = /^[\u3040-\u309f]+$/;

/** Sans accents ni majuscules. Seuls les accents d'Europe s'en vont : en japonais, ils changent le son */
const plain = (text: string) =>
  text
    .normalize('NFKC')
    .toLowerCase()
    .normalize('NFD')
    .replace(/[\u0300-\u036f]/g, '')
    .normalize('NFC')
    .replace(/ß/g, 'ss');

const wordsIn = (text: string) => plain(text).split(/[^\p{L}\p{N}]+/u).filter(Boolean);

/** Les mots qui portent le sens. Une phrase qui n'en a aucun est gardée telle quelle */
function meaningful(words: string[], locale: string) {
  const empty = new Set(wordsIn(EMPTY_WORDS[locale] || ''));
  const kept = words.filter((word) => !empty.has(word) && (word.length > 1 || CJK.test(word) || /\d/.test(word)));
  return kept.length ? kept : words.filter((word) => word.length > 1);
}

/** « coupée » et « coupe », « Bildschirm » et « Bildschirme » : le même mot, avec une autre fin */
function sameStem(a: string, b: string) {
  let common = 0;
  while (common < a.length && a[common] === b[common]) common += 1;
  const [short, long] = [a.length - common, b.length - common].sort((x, y) => x - y);
  if (common >= 5) return long <= 3;
  return common === 4 && short <= 1 && long <= 2;
}

/** Une lettre en trop, en moins, changée, ou deux échangées */
function oneSlip(a: string, b: string) {
  if (Math.min(a.length, b.length) < 5 || Math.abs(a.length - b.length) > 1) return false;
  let i = 0;
  while (i < a.length && a[i] === b[i]) i += 1;
  const [restA, restB] = [a.slice(i), b.slice(i)];
  return (
    restA.slice(1) === restB.slice(1) ||
    restA.slice(1) === restB ||
    restA === restB.slice(1) ||
    (restA[0] === restB[1] && restA[1] === restB[0] && restA.slice(2) === restB.slice(2))
  );
}

/** De 0 à 1. `typing` : le mot n'est peut-être pas fini */
function likeness(asked: string, word: string, typing: boolean) {
  if (asked === word) return 1;
  if (sameStem(asked, word)) return 0.85;
  if (typing && asked.length >= 2 && word.startsWith(asked)) return 0.8;
  // Les mots composés de l'allemand et du russe
  if (word.length >= 5 && asked.includes(word)) return 0.6;
  if (asked.length >= 5 && word.includes(asked)) return 0.6;
  return 0;
}

interface Field {
  weight: number;
  text: string;
  words: string[];
}

/** Les mêmes textes reviennent à chaque lettre tapée */
const read = new Map<string, { text: string; words: string[] }>();

function readOnce(text: string) {
  let known = read.get(text);
  if (!known) read.set(text, (known = { text: plain(text), words: wordsIn(text) }));
  return known;
}

function fieldsOf({ row, place }: SearchEntry, locale: string): Field[] {
  const field = (weight: number, text: string): Field => ({ weight, ...readOnce(text) });
  return [
    field(3.1, row.label),
    field(3, searchWords(row.id, locale).join(' , ')),
    field(1.2, (row.options || []).map((o) => o.label).join(' , ')),
    field(1, row.hint || ''),
    field(0.7, place)
  ];
}

const bestOf = (fields: Field[], score: (field: Field) => number) => Math.max(0, ...fields.map((f) => f.weight * score(f)));

/** Ce que chaque morceau de la phrase vaut pour chaque réglage */
type Asked = (fields: Field[]) => number;

function askedWords(query: string, all: Field[][], locale: string): Asked[] {
  const words = wordsIn(query);
  const unfinished = /[\p{L}\p{N}]$/u.test(query) ? words[words.length - 1] : null;
  return meaningful(words.filter((word) => !CJK.test(word)), locale).map((word) => {
    const near: Asked = (fields) => bestOf(fields, (f) => Math.max(0, ...f.words.map((w) => likeness(word, w, word === unfinished))));
    if (all.some((fields) => near(fields) > 0)) return near;
    // Inconnu partout : sans doute une faute de frappe
    return (fields) => bestOf(fields, (f) => (f.words.some((w) => oneSlip(word, w)) ? 0.7 : 0));
  });
}

/** Le japonais et le chinois n'ont pas d'espaces : on y cherche les mots connus, puis les suites de deux signes */
function askedSigns(query: string, entries: SearchEntry[], locale: string): Asked[] {
  const text = plain(query).replace(/\s+/g, '');
  if (!CJK.test(text)) return [];
  const known = new Set(entries.flatMap(({ row }) => searchWords(row.id, locale)).map(plain).filter((word) => CJK.test(word) && text.includes(word)));
  const pairs = new Set<string>();
  for (let i = 0; i < text.length - 1; i += 1) {
    const pair = text.slice(i, i + 2);
    if (CJK.test(pair[0]) && CJK.test(pair[1]) && !HIRAGANA.test(pair)) pairs.add(pair);
  }
  const whole = text.length <= 6 ? [text] : [];
  return [
    ...[...known].map((word): Asked => (fields) => (fields[1].text.split(' , ').includes(word) ? 3 : 0)),
    ...[...pairs].map((pair): Asked => (fields) => bestOf(fields, (f) => (f.text.includes(pair) ? 0.5 : 0))),
    ...whole.map((word): Asked => (fields) => bestOf(fields.slice(0, 2), (f) => (f.text.includes(word) ? 0.8 : 0)))
  ];
}

/** Son nom exact, ou une de ses expressions en entier : « pas de son » dit plus que « son » */
function sureness(query: string, { row }: SearchEntry, locale: string) {
  const said = ` ${wordsIn(query).join(' ')} `;
  if (said === ` ${readOnce(row.label).words.join(' ')} `) return 1.6;
  const phrases = searchWords(row.id, locale).map((phrase) => readOnce(phrase).words);
  return phrases.some((words) => words.length > 1 && said.includes(` ${words.join(' ')} `)) ? 1.4 : 1;
}

/** Les réglages qui répondent à la phrase, le plus probable d'abord */
export function searchSettings(query: string, entries: SearchEntry[], locale = getLocale()): SearchEntry[] {
  if (!query.trim()) return [];
  const fields = entries.map((entry) => fieldsOf(entry, locale));
  const scores = entries.map(() => 0);
  for (const asked of [...askedWords(query, fields, locale), ...askedSigns(query, entries, locale)]) {
    const values = fields.map(asked);
    const found = values.filter((value) => value >= 1).length || values.filter(Boolean).length;
    if (!found) continue;
    const rarity = Math.log(1 + entries.length / found);
    values.forEach((value, i) => (scores[i] += value * rarity));
  }
  entries.forEach((entry, i) => {
    // À égalité, le réglage lui-même plutôt que la page où il est rangé
    if (scores[i]) scores[i] *= sureness(query, entry, locale) * (entry.row.page ? 0.9 : 1);
  });
  const best = Math.max(...scores);
  if (!(best > 0)) return [];
  return entries
    .map((entry, i) => ({ entry, score: scores[i] }))
    .filter(({ score }) => score >= best * 0.45)
    .sort((a, b) => b.score - a.score)
    .slice(0, MOST)
    .map(({ entry }) => entry);
}

/** Tout ce qui se règle ou s'ouvre, avec l'endroit où c'est rangé */
export function searchEntries(categories: SettingsCategory[], pages: SettingsCategory[], isOpen: (page: string) => boolean): SearchEntry[] {
  const usable = (row: SettingsRow) => Boolean(row.run || row.toggle || row.options || row.level || row.input);
  const entriesOf = (category: SettingsCategory, at: string, place: string) =>
    category.rows.filter(usable).map((row): SearchEntry => ({ key: `${at}/${row.id || row.label}`, place, row }));
  const entries = categories.flatMap((category) => entriesOf(category, category.icon!, category.label));
  // Une page dit d'où elle s'ouvre : « Jeux › Clips ». Celles des services s'ouvrent depuis une autre page
  const known = new Map(entries.filter(({ row }) => row.page).map(({ row, place }) => [row.id!.replace(/^page-/, ''), place]));
  for (const page of pages) {
    const from = known.get(page.id!);
    if (!from || !isOpen(page.id!)) continue;
    const place = `${from} › ${page.label}`;
    const rows = entriesOf(page, page.id!, place);
    rows.filter(({ row }) => row.page).forEach(({ row }) => known.set(row.id!.replace(/^page-/, ''), place));
    entries.push(...rows);
  }
  return entries;
}

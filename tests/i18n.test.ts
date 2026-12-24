import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import {
  DICTIONARIES,
  SUPPORTED_LOCALES,
  getLocale,
  getLocaleOptions,
  normalizeLocaleCode,
  setLocale,
  t,
  tCount
} from '../src/js/i18n.js';

const placeholdersOf = (s: string) => [...s.matchAll(/\{(\w+)\}/g)].map((m) => m[1]).sort();

test('toutes les 9 langues ont exactement les mêmes clés non vides et les mêmes variables que fr.ts', () => {
  const codes = SUPPORTED_LOCALES.map((l) => l.code);
  assert.deepEqual(codes, ['fr', 'en', 'es', 'de', 'it', 'pt', 'ru', 'ja', 'zh']);

  const refKeys = Object.keys(DICTIONARIES.fr).sort();
  assert.ok(refKeys.length >= 1000, 'au moins 1 000 clés de traduction attendues');

  for (const code of codes) {
    const dict = DICTIONARIES[code];
    assert.ok(dict, `dictionnaire manquant pour ${code}`);
    assert.deepEqual(Object.keys(dict).sort(), refKeys, `écart de clés pour ${code}`);
    for (const key of refKeys) {
      assert.equal(typeof dict[key], 'string', `${code}.${key} doit être une chaîne`);
      assert.ok(dict[key].trim().length > 0, `${code}.${key} ne doit pas être vide`);
      assert.deepEqual(
        placeholdersOf(dict[key]),
        placeholdersOf(DICTIONARIES.fr[key]),
        `variables différentes pour ${code}.${key}`
      );
    }
  }
});

test('chaque clé t(...) et data-i18n utilisée dans l’interface existe dans fr.ts', () => {
  const jsDir = path.resolve('src/js');
  const missing = [];
  for (const fname of fs.readdirSync(jsDir).filter((f) => f.endsWith('.ts'))) {
    const content = fs.readFileSync(path.join(jsDir, fname), 'utf8');
    for (const m of content.matchAll(/\bt\(\s*['"]([a-z0-9_.-]+)['"]/g)) {
      if (!(m[1] in DICTIONARIES.fr)) missing.push(`${fname}:${m[1]}`);
    }
    for (const m of content.matchAll(/\btCount\([^']+'([a-z0-9_.]+)',\s*'([a-z0-9_.]+)'/g)) {
      for (const key of m.slice(1)) if (!(key in DICTIONARIES.fr)) missing.push(`${fname}:${key}`);
    }
  }
  const html = fs.readFileSync(path.resolve('src/index.html'), 'utf8');
  for (const m of html.matchAll(/data-i18n(?:-[a-z]+)?="([a-z0-9_.-]+)"/g)) {
    if (!(m[1] in DICTIONARIES.fr)) missing.push(`index.html:${m[1]}`);
  }
  assert.deepEqual(missing, [], `clés manquantes dans fr.ts : ${missing.join(', ')}`);
});

test('chaque texte que le moteur demande à traduire existe dans fr.ts', () => {
  const found: any[] = [];
  const walk = (dir: string) => {
    for (const entry of fs.readdirSync(dir, { withFileTypes: true })) {
      const full = path.join(dir, entry.name);
      if (entry.isDirectory()) walk(full);
      else if (entry.name.endsWith('.rs')) {
        for (const call of fs.readFileSync(full, 'utf8').matchAll(/\.translated\(([^;]*?)\)/g)) {
          found.push(...[...call[1].matchAll(/"([a-z0-9_]+\.[a-z0-9_.]+)"/g)].map((m) => m[1]));
        }
      }
    }
  };
  walk(path.resolve('src-tauri/src'));
  assert.ok(found.length >= 6, 'les messages de clip sont traduits');
  assert.deepEqual(found.filter((key) => !(key in DICTIONARIES.fr)), []);
});

test('changement de langue, normalisation et interpolation fonctionnent', () => {
  assert.equal(normalizeLocaleCode('en-US'), 'en');
  assert.equal(normalizeLocaleCode('pt_BR'), 'pt');
  assert.equal(normalizeLocaleCode('zh-Hans'), 'zh');
  assert.equal(normalizeLocaleCode('xx'), null);

  const opts = getLocaleOptions();
  assert.equal(opts.length, 10, 'auto + 9 langues');
  assert.equal(opts[0].value, 'auto');

  setLocale('en');
  assert.equal(getLocale(), 'en');
  assert.equal(t('nav.library'), DICTIONARIES.en['nav.library']);
  assert.ok(t('profile.year_review', { year: 2026 }).includes('2026'));
  assert.ok(t('storage.games_count', { count: 42 }).includes('42'));

  setLocale('ja');
  assert.equal(getLocale(), 'ja');
  assert.equal(t('nav.games'), DICTIONARIES.ja['nav.games']);

  setLocale('auto');
});

test('un nombre s’écrit selon la langue : 0 jeu, 0 games, 21 игра', () => {
  const said = (locale: any, n: number) => {
    setLocale(locale);
    return tCount(n, 'collections.game_count_one', 'collections.game_count_many');
  };
  try {
    assert.deepEqual([0, 1, 2].map((n) => said('fr', n)), ['0 jeu', '1 jeu', '2 jeux']);
    assert.deepEqual([0, 1, 2].map((n) => said('en', n)), ['0 games', '1 game', '2 games']);
    assert.deepEqual([1, 2, 21].map((n) => said('ru', n)), ['1 игра', 'Игр: 2', '21 игра']);
    assert.equal(said('en', 1200), '1,200 games', 'les milliers sont séparés');
  } finally {
    setLocale('auto');
  }
});

test('chaque nom lu par un lecteur d’écran est traduit', () => {
  const html = fs.readFileSync(path.resolve('src/index.html'), 'utf8');
  const forgotten = [...html.matchAll(/<[^>]*\saria-label="([^"]*)"[^>]*>/g)]
    .filter(([tag, name]) => name !== 'Vesper' && !tag.includes('data-i18n-aria='))
    .map(([, name]) => name);
  assert.deepEqual(forgotten, []);
});

test('le champ de recherche ne nomme aucune touche du clavier : la manette n’en a pas', () => {
  const html = fs.readFileSync(path.resolve('src/index.html'), 'utf8');
  const [, key] = html.match(/id="librarySearch"[^>]*data-i18n-placeholder="([^"]+)"/)!;
  for (const [code, dict] of Object.entries(DICTIONARIES)) assert.doesNotMatch(dict[key], /\//, code);
});

test('aucun texte ne laisse « jeu(x) » à deviner', () => {
  const lazy = Object.entries(DICTIONARIES).flatMap(([code, dict]) =>
    Object.keys(dict)
      .filter((key) => /\p{L}\((s|x|e|es)\)|\p{L}\/i(?!\p{L})/u.test(dict[key]))
      .map((key) => `${code}.${key}`)
  );
  assert.deepEqual(lazy, []);
});

test('en russe, aucun nombre n’est suivi d’un génitif pluriel : faux pour 2, 3 et 4', () => {
  const wrong = Object.entries(DICTIONARIES.ru).filter(([, text]) => /\{count\} (игр|сессий|достижений|файлов|папок|треков|очков)(?!\p{L})/u.test(text));
  assert.deepEqual(wrong, []);
});

test('une langue de Windows sans traduction donne l’anglais, pas le français', async () => {
  const { localeFrom } = await import('../src/js/i18n.js');
  assert.equal(localeFrom(['pl-PL', 'de-DE']), 'de', 'la première langue que Vesper connaît');
  assert.equal(localeFrom(['fr-CA']), 'fr');
  assert.equal(localeFrom(['pl-PL', undefined as never]), 'en');
  assert.equal(localeFrom([]), 'en');
});

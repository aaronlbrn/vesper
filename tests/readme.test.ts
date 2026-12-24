// Le README est en anglais, et chaque traduction dit la même chose : mêmes titres, mêmes images, mêmes raccourcis
import assert from 'node:assert/strict';
import { existsSync, readFileSync } from 'node:fs';
import { test } from 'node:test';

const TRANSLATIONS = ['fr', 'es', 'de', 'it', 'pt', 'ru', 'ja', 'zh'];
const root = new URL('../', import.meta.url);
const pageOf = (lang: string) => new URL(lang === 'en' ? 'README.md' : `docs/README.${lang}.md`, root);
const read = (lang: string) => readFileSync(pageOf(lang), 'utf8').replaceAll('\r\n', '\n');
const LANGS = ['en', ...TRANSLATIONS];

const targets = (text: string) => [...text.matchAll(/\]\(([^)\s]+)\)|(?:src|srcset|href)="([^"]+)"/g)].map((m) => m[1] ?? m[2]);
const count = (text: string, pattern: any) => [...text.matchAll(pattern)].length;
const shape = (text: string) => ({
  headings: [...text.matchAll(/^(#+) /gm)].map((m) => m[1]).join(' '),
  rows: count(text, /^\|/gm),
  items: count(text, /^(?:-|\d\.) /gm),
  images: count(text, /!\[|<img /g),
  code: count(text, /^npm /gm)
});
// L'ancre que GitHub donne à un titre
const slug = (title: string) => title.trim().toLowerCase().replace(/[^\p{L}\p{N}\p{M}\s_-]/gu, '').replaceAll(' ', '-');

for (const lang of LANGS) {
  test(`README ${lang} : mêmes parties que l’anglais`, () => {
    assert.deepEqual(shape(read(lang)), shape(read('en')));
  });

  test(`README ${lang} : on passe d’un clic à toutes les autres langues`, () => {
    const files = targets(read(lang)).filter((link) => !/^(https?:|#)/.test(link)).map((link) => new URL(link, pageOf(lang)));
    for (const other of LANGS.filter((l) => l !== lang)) {
      assert.ok(files.some((file) => file.href === pageOf(other).href), other);
    }
  });

  test(`README ${lang} : aucun lien mort dans le dépôt`, () => {
    const text = read(lang);
    const anchors = [...text.matchAll(/^#+ (.+)$/gm)].map((m) => slug(m[1]));
    for (const link of targets(text)) {
      if (link.startsWith('#')) assert.ok(anchors.includes(link.slice(1)), link);
      else if (!/^https?:/.test(link)) assert.ok(existsSync(new URL(link, pageOf(lang))), link);
    }
  });
}

// playvesper.app : les deux langues disent la même chose, rien ne manque, et /download mène au bon fichier
import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { existsSync, mkdtempSync, readFileSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import path from 'node:path';
import { after, test } from 'node:test';
import { build } from '../site/build.js';
import { LANGS, PATHS } from '../site/pages.js';
import worker, { installerUrl } from '../site/worker.js';

const out = mkdtempSync(path.join(tmpdir(), 'vesper-site-'));
build(out);
after(() => rmSync(out, { recursive: true, force: true }));

const read = (url: string) => readFileSync(path.join(out, url.endsWith('/') ? `${url}index.html` : url), 'utf8');
const pages = [...LANGS.flatMap((lang) => Object.values(PATHS[lang])), '/404.html'];

for (const page of pages) {
  test(`${page} : chaque image, page et feuille de style existe`, () => {
    const links = [...read(page).matchAll(/(?:src|href)="(\/[^"]*)"/g)].map((m) => m[1].split('?')[0]).filter((link) => link !== '/download');
    assert.ok(links.length > 3);
    for (const link of links) assert.ok(existsSync(path.join(out, link.endsWith('/') ? `${link}index.html` : link)), link);
  });

  test(`${page} : ne charge rien d’un autre site et n’a pas de style que la sécurité refuserait`, () => {
    assert.doesNotMatch(read(page), /(?:<img|<script|<link rel="stylesheet")[^>]*(?:src|href)="https?:/);
    assert.doesNotMatch(read(page), / style="/);
  });
}

test('l’image de partage existe dans chaque langue', () => {
  for (const lang of LANGS) assert.ok(existsSync(path.join(out, 'img', lang, 'share.png')), lang);
});

test('une image refaite change d’adresse, pour que personne ne revoie l’ancienne', () => {
  for (const page of pages) {
    for (const [, file, version] of read(page).matchAll(/(\/img\/[\w/.-]+)(?:\?v=(\w+))?"/g)) {
      assert.equal(version, createHash('sha256').update(readFileSync(path.join(out, file))).digest('hex').slice(0, 8), file);
    }
  }
});

test('le français a les mêmes parties que l’anglais', () => {
  const shape = (html: string) => [...html.matchAll(/<(h[1-3]|img|figure|section|li|a|button|kbd)\b/g)].map((m) => m[1]).join(' ');
  for (const page of ['home', 'guide'] as const) assert.equal(shape(read(PATHS.fr[page])), shape(read(PATHS.en[page])));
});

test('le script du guide est celui que la sécurité autorise', () => {
  const scripts = [...read(PATHS.en.guide).matchAll(/<script>([\s\S]*?)<\/script>/g)];
  assert.equal(scripts.length, 1);
  for (const lang of LANGS) {
    const [, script] = read(PATHS[lang].guide).match(/<script>([\s\S]*?)<\/script>/)!;
    assert.ok(read('/_headers').includes(createHash('sha256').update(script).digest('base64')), lang);
  }
});

const answer = (body: string, status = 200) => async () => new Response(body, { status });
const latest = 'https://github.com/aaronlbrn/vesper/releases/latest';

test('/download mène à l’installateur de la dernière version', async () => {
  assert.equal(await installerUrl(answer('{"version":"1.2.1"}')), 'https://github.com/aaronlbrn/vesper/releases/download/v1.2.1/Vesper_1.2.1_x64-setup.exe');
});

test('/download mène à la page des versions si GitHub ne répond pas comme prévu', async () => {
  assert.equal(await installerUrl(answer('{"version":"1.2.1"}', 500)), latest);
  assert.equal(await installerUrl(answer('{"version":"../../autre"}')), latest);
  assert.equal(await installerUrl(answer('<html>')), latest);
  assert.equal(await installerUrl(async () => { throw new Error('hors ligne'); }), latest);
});

test('toute autre adresse rend une page', async () => {
  const env = { ASSETS: { fetch: async (request: Request) => new Response(request.url) } };
  assert.equal(await (await worker.fetch(new Request('https://playvesper.app/install/'), env)).text(), 'https://playvesper.app/install/');
});

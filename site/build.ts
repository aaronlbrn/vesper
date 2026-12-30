// Fabrique playvesper.app dans site/dist : « npm run site »
import { createHash } from 'node:crypto';
import { cpSync, mkdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import path from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';
import { GUIDE_SCRIPT, LANGS, ORIGIN, PATHS, notFound, render } from './pages.js';

const here = path.dirname(fileURLToPath(import.meta.url));
const PAGES = ['home', 'guide'] as const;

/** Rien ne vient d'ailleurs, et seul le script du guide a le droit de tourner */
const headers = () => {
  const script = createHash('sha256').update(GUIDE_SCRIPT).digest('base64');
  return `/*
  Content-Security-Policy: default-src 'none'; img-src 'self'; style-src 'self'; font-src 'self'; script-src 'sha256-${script}'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'
  X-Content-Type-Options: nosniff
  Referrer-Policy: strict-origin-when-cross-origin
/img/*
  Cache-Control: public, max-age=86400
/fonts/*
  Cache-Control: public, max-age=31536000, immutable
`;
};

/** Une image refaite change d'adresse : personne ne garde l'ancienne en mémoire */
const stamped = (html: string) =>
  html.replace(/\/img\/[\w/.-]+\.(?:webp|png|svg)/g, (url) => `${url}?v=${createHash('sha256').update(readFileSync(path.join(here, url))).digest('hex').slice(0, 8)}`);

export function build(out: string) {
  rmSync(out, { recursive: true, force: true });
  mkdirSync(out, { recursive: true });
  for (const name of ['img', 'fonts', 'site.css', 'favicon.svg', 'favicon.ico']) cpSync(path.join(here, name), path.join(out, name), { recursive: true });
  const urls: string[] = [];
  for (const lang of LANGS) {
    for (const page of PAGES) {
      const dir = path.join(out, PATHS[lang][page]);
      mkdirSync(dir, { recursive: true });
      writeFileSync(path.join(dir, 'index.html'), stamped(render(lang, page)));
      urls.push(ORIGIN + PATHS[lang][page]);
    }
  }
  writeFileSync(path.join(out, '404.html'), stamped(notFound()));
  writeFileSync(path.join(out, '_headers'), headers());
  writeFileSync(path.join(out, 'robots.txt'), `User-agent: *\nDisallow: /download\n\nSitemap: ${ORIGIN}/sitemap.xml\n`);
  writeFileSync(
    path.join(out, 'sitemap.xml'),
    `<?xml version="1.0" encoding="UTF-8"?>\n<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">\n${urls.map((url) => `  <url><loc>${url}</loc></url>`).join('\n')}\n</urlset>\n`
  );
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  build(path.join(here, 'dist'));
  console.log('Site prêt dans site/dist');
}

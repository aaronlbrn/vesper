// Annonce une version sur le Discord de Vesper, avec ses notes du CHANGELOG.
// DISCORD_WEBHOOK=… npx tsx .github/discord-release.ts [version]   (par défaut, celle de package.json)
import { readFileSync } from 'node:fs';
import { pathToFileURL } from 'node:url';
import { releaseNotes } from './release-notes.js';

const REPO = 'https://github.com/aaronlbrn/vesper';
const RELEASE_PINGS = '1585301543085932804'; // le rôle « Release pings », que chacun choisit
const MAX = 4096; // limite de Discord pour un encadré

export function announcement(changelog: string, version: string) {
  const links = `\n\n**[Download](${REPO}/releases/latest)**`;
  const more = `\n\n…and more in the [full changelog](${REPO}/blob/main/CHANGELOG.md).`;
  let notes = releaseNotes(changelog, version);
  if (notes.length + links.length > MAX) {
    const room = MAX - links.length - more.length;
    // Au bout d'une ligne, pour ne pas laisser une phrase en suspens
    notes = notes.slice(0, notes.lastIndexOf('\n', room)).trimEnd() + more;
  }
  return {
    content: `<@&${RELEASE_PINGS}>`,
    allowed_mentions: { roles: [RELEASE_PINGS] },
    embeds: [{ title: `Vesper v${version}`, url: `${REPO}/releases/tag/v${version}`, color: 0xff6a3d, description: notes + links }],
  };
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  const read = (path: string) => readFileSync(new URL(`../${path}`, import.meta.url), 'utf8');
  const version = process.argv[2] ?? JSON.parse(read('package.json')).version;
  const message = announcement(read('CHANGELOG.md'), version);
  if (!process.env.DISCORD_WEBHOOK) throw new Error('Il manque DISCORD_WEBHOOK');
  const response = await fetch(`${process.env.DISCORD_WEBHOOK.trim()}?wait=true`, {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify(message),
  });
  if (!response.ok) throw new Error(`Discord a refusé l'annonce : ${response.status} ${await response.text()}`);
  console.log(`v${version} annoncée sur Discord`);
}

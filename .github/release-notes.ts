// Texte d'une release GitHub : la partie du CHANGELOG qui parle de cette version.
// npx tsx .github/release-notes.ts [version]   (par défaut, celle de package.json)
import { readFileSync } from 'node:fs';
import { pathToFileURL } from 'node:url';

export function releaseNotes(changelog: string, version: string) {
  const sections = changelog.replaceAll('\r\n', '\n').split(/^## /m);
  const section = sections.find((text: string) => text.startsWith(`[${version}]`));
  if (!section) throw new Error(`CHANGELOG.md ne dit rien de la version ${version}`);
  const [heading, ...lines] = section.split('\n');
  const title = heading.split(' — ')[1]?.trim();
  return [title && `**${title}**`, lines.join('\n').trim()].filter(Boolean).join('\n\n');
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  const read = (path: string) => readFileSync(new URL(`../${path}`, import.meta.url), 'utf8');
  const version = process.argv[2] ?? JSON.parse(read('package.json')).version;
  console.log(releaseNotes(read('CHANGELOG.md'), version));
}

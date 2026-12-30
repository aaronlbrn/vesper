// Compte les installateurs pris sur GitHub, pour le badge du README. Les mises à jour automatiques
// prennent un autre fichier (…-update.exe) et ne comptent pas, sauf jusqu'à la 1.2.1 : c'était le même.
// npx tsx .github/downloads.ts   (écrit le JSON que lit shields.io)
import { pathToFileURL } from 'node:url';

const API = 'https://api.github.com/repos/aaronlbrn/vesper/releases';
const PAGE = 100; // le plus que GitHub donne à la fois

type Release = { assets: { name: string; download_count: number }[] };

export const installs = (releases: Release[]) =>
  releases.flatMap((r) => r.assets).filter((a) => a.name.endsWith('-setup.exe')).reduce((sum, a) => sum + a.download_count, 0);

export const badge = (count: number) => ({
  schemaVersion: 1,
  label: 'downloads',
  message: new Intl.NumberFormat('en', { notation: 'compact', maximumFractionDigits: 1 }).format(count),
});

async function allReleases() {
  const token = process.env.GITHUB_TOKEN;
  const releases: Release[] = [];
  for (let page = 1; ; page++) {
    const response = await fetch(`${API}?per_page=${PAGE}&page=${page}`, { headers: token ? { Authorization: `Bearer ${token}` } : {} });
    if (!response.ok) throw new Error(`GitHub ne donne pas les versions : ${response.status} ${await response.text()}`);
    const some = await response.json() as Release[];
    releases.push(...some);
    if (some.length < PAGE) return releases;
  }
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  console.log(JSON.stringify(badge(installs(await allReleases()))));
}

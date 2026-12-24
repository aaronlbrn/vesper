import { readdirSync, readFileSync } from 'node:fs';

/** Toute la feuille de style, comme dans dist/ */
export const css = readdirSync('src/styles').sort().map((name) => readFileSync(`src/styles/${name}`, 'utf8')).join('');

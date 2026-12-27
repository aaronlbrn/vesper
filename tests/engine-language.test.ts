// Les textes du moteur (Rust) : écrits en français dans le code, traduits dans src-tauri/locales/messages.json
import { test } from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';

const CATALOGUE: Record<string, string[]> = JSON.parse(fs.readFileSync(path.resolve('src-tauri/locales/messages.json'), 'utf8'));
const OTHER_LANGUAGES = 8;

// Détails techniques : ils vont dans les journaux, une phrase simple les remplace à l'écran
const TECHNICAL = ['clips/audio.rs', 'clips/capture.rs', 'clips/encoder.rs', 'clips/muxer.rs', 'durations_builtin.rs'];
// Mots cherchés dans les données de Windows ou des boutiques, jamais affichés
const SEARCHED = ['Pokémon Pokopia', 'Pokémon Pokopia Co-op', 
  'téléchargements', '\\\\téléchargements', 'Pokémon FullDex', 'écran partagé', 'écran scindé', 'coopération locale',
  // Nom des autorisations de jeux dans le Planificateur de tâches
  'Jeu ',
  'écouteurs', 'casque pour téléphone', 'casque pour telephone', 'sortie numérique', 'audio numérique'
];
// Écrits dans les journaux par une fonction qui les reçoit
const JOURNAL = [
  'Un écran du bureau a été éteint ou rallumé', 'Télé laissée éteinte', 'Bureau complété',
  'La Télé n’affiche plus rien, elle est rallumée…', 'Son : en attente de la sortie de la télé',
  'le chemin de Vesper contient un signe que Windows remplacerait', 'la tâche relue n’est pas celle demandée'
];

const files = (dir: string): string[] =>
  fs.readdirSync(dir, { withFileTypes: true }).flatMap((e) => {
    const full = path.join(dir, e.name);
    return e.isDirectory() ? files(full) : e.name.endsWith('.rs') && e.name !== 'tests.rs' ? [full] : [];
  });

/** Position juste après la parenthèse qui ferme celle ouverte avant `i` */
function afterClosing(code: string, i: number) {
  for (let depth = 1, quoted = false; depth && i < code.length; i++) {
    const c = code[i];
    if (quoted) {
      if (c === '\\') i++;
      else if (c === '"') quoted = false;
    } else if (c === '"') quoted = true;
    else if (c === '(') depth++;
    else if (c === ')') depth--;
  }
  return i;
}

const JOURNAL_CALLS = [
  /\blogs::(?:info|error)\(/, /\b(?:e?println|panic|debug_assert)!\(/, /\.expect\(/, /\b(?:technical|try_acquire_quietly)\(/, /\.usual\(/
];

/** Le code sans ses tests, ses commentaires ni ce qu'il écrit dans les journaux */
function visibleCode(file: string) {
  const all = fs.readFileSync(file, 'utf8').replaceAll('\r\n', '\n');
  const tests = all.search(/\n *#\[cfg\((?:test|all\(test, windows\))\)\]\s*\n\s*(?:pub(?:\(crate\))? )?mod tests/);
  let code = (tests < 0 ? all : all.slice(0, tests))
    .replace(/^\s*\/\/.*$/gm, '')
    // Un guillemet ou une parenthèse seuls ('"', '(') et les chemins r"…\" tromperaient la lecture
    .replace(/'(?:["()]|\\["'\\])'/g, "' '")
    .replace(/\br(#*)"([\s\S]*?)"\1/g, (_, _hashes, text) => JSON.stringify(text));
  for (const call of JOURNAL_CALLS) {
    for (let at; (at = code.search(call)) >= 0; ) code = code.slice(0, at) + code.slice(afterClosing(code, code.indexOf('(', at) + 1));
  }
  return code;
}

const LITERAL = String.raw`"((?:[^"\\]|\\.)*)"`;
// Une fin de ligne « \ » dans un texte Rust n'en fait pas partie
const read = (text: string) => JSON.parse(`"${text.replace(/\\\n\s*/g, '')}"`);
const sources = files(path.resolve('src-tauri/src')).map((file: string) => ({
  name: path.relative(path.resolve('src-tauri/src'), file).replaceAll('\\', '/'),
  code: visibleCode(file)
}));
const translated = sources.flatMap(({ code }: { code: string }) =>
  [...code.matchAll(new RegExp(String.raw`\b(?:tr|fr)!\(\s*${LITERAL}`, 'g'))].map((m) => {
    const from = m.index + m[0].length;
    // Ce qu'une valeur contient entre parenthèses ne compte pas
    let given = code.slice(from, afterClosing(code, from) - 1);
    while (/\([^()]*\)/.test(given)) given = given.replace(/\([^()]*\)/g, '');
    return { text: read(m[1]), values: [...given.matchAll(/,\s*(\w+)\s*(?==(?!=)|,|$)/g)].map((v) => v[1]) };
  })
);
const variables = (text: string) => [...new Set([...text.matchAll(/\{(\w*)\}/g)].map((m) => m[1]))].sort();

test('chaque texte du moteur est traduit dans les 8 autres langues, avec les mêmes variables', () => {
  assert.ok(translated.length > 150, `seulement ${translated.length} textes trouvés`);
  const missing = [...new Set(translated.map((m) => m.text))].filter((text) => !CATALOGUE[text]);
  assert.deepEqual(missing, [], 'à ajouter dans messages.json');
  for (const [text, others] of Object.entries(CATALOGUE)) {
    assert.equal(others.length, OTHER_LANGUAGES, text);
    for (const other of others) {
      assert.ok(other.trim(), `traduction vide : ${text}`);
      assert.deepEqual(variables(other), variables(text), `variables différentes : ${other}`);
    }
  }
});

test('les variables d’un texte du moteur reçoivent toutes une valeur', () => {
  const wrong = translated.filter(({ text, values }: { text: string; values: any }) => values.length && variables(text).join() !== [...new Set(values)].sort().join());
  assert.deepEqual(wrong, []);
});

test('messages.json ne garde aucun texte disparu', () => {
  const used = new Set(translated.map((m) => m.text));
  assert.deepEqual(Object.keys(CATALOGUE).filter((text) => !used.has(text)), []);
});

test('aucun texte français du moteur n’échappe à la traduction', () => {
  const french = (s: string) =>
    /[éèàêçùîôûœÉÀ«»’]/.test(s) ||
    /^(Appareil|Aucun|Bureau|Erreur|Fermer|Jeu|Jeux|Joueur|Manette|Ouvrir)\b/.test(s) ||
    (/\s/.test(s) && /\b(le|la|les|une?|des|est|pas|dans|pour|sur|avec|impossible|introuvable|aucune?)\b/i.test(s));
  const left = sources
    .filter(({ name }: { name: string }) => !TECHNICAL.includes(name))
    .flatMap(({ name, code }: { name: string; code: string }) =>
      [...code.replace(new RegExp(String.raw`\b(?:tr|fr)!\(\s*${LITERAL}`, 'g'), '(').matchAll(new RegExp(LITERAL, 'g'))]
        .map((m) => m[1])
        .filter((s) => french(s) && !SEARCHED.includes(s) && !JOURNAL.includes(s))
        .map((s) => `${name} : ${s}`)
    );
  assert.deepEqual(left, []);
});

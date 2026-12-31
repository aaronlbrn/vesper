/* Écrit src/js/backend-types.ts à partir du moteur : ce que chaque commande demande et répond, ce que chaque événement
   apporte. À relancer (npm run types) quand une commande ou une structure change dans src-tauri. */
import { readdirSync, readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';

const root = fileURLToPath(new URL('../', import.meta.url));
const OUTPUT = join(root, 'src/js/backend-types.ts');

// Le type d'un événement ne se lit pas dans `emit(…)` : il est noté ici, avec le nom du type Rust
const EVENTS: Record<string, string> = {
  'vesper://achievement': '()',
  'vesper://app-keyboard': 'app_keyboard::Message',
  'vesper://app-update': 'app_update::AppUpdateStatus',
  'vesper://clip': 'Result<clips::Clip, String>',
  'vesper://clips-enabled': '()',
  'vesper://cover-ready': 'CoverReadyEvent',
  'vesper://desktop-overlay-dismissed': '()',
  'vesper://guide-over-game': 'GuideEvent',
  'vesper://hotkeys': 'HotkeysEvent',
  'vesper://launch': 'LaunchEvent',
  'vesper://moment': 'moments::Moment',
  'vesper://notify': 'overlay::OverlayNotification',
  'vesper://notify-close': '&str',
  'vesper://over-game': 'bool',
  'vesper://overlay-notify': 'overlay::OverlayNotification',
  'vesper://pad': 'PadEventPayload',
  'vesper://pad-state': 'PadState',
  'vesper://pc-woke': '()',
  'vesper://played': '()',
  'vesper://pointer': 'PointerEventPayload',
  'vesper://power-timer': 'Option<power_timer::PowerTimer>',
  'vesper://session-ended': 'SessionEndedEvent',
  'vesper://shortcut-tried': '&str',
  'vesper://tv-audio': 'LateSwitch',
  'vesper://tv-busy': 'TvBusyEvent',
  'vesper://tv-check': 'TvCheckEvent',
  'vesper://tv-error': 'TvErrorEvent',
  'vesper://tv-state': 'TvModeStatus',
  'vesper://updates': 'Vec<updates::GameUpdate>',
  'vesper://watched-candidates': 'WatchedCandidates'
};

interface Item {
  name: string;
  module: string;
  attrs: string;
  body: string;
  kind: 'struct' | 'enum' | 'tuple' | 'alias';
}

interface Command {
  name: string;
  module: string;
  params: string;
  result: string;
}

function rustFiles(dir: string): string[] {
  return readdirSync(dir, { withFileTypes: true }).flatMap((entry) => {
    const path = join(dir, entry.name);
    if (entry.isDirectory()) return rustFiles(path);
    return entry.name.endsWith('.rs') ? [path] : [];
  });
}

/** Sans commentaires ni tests, en laissant les textes entre guillemets intacts */
function readRust(path: string): string {
  const code = readFileSync(path, 'utf8')
    .replaceAll('\r\n', '\n')
    .replace(/^\s*\/\/.*$/gm, '')
    .replace(/([,;{}(])[ \t]*\/\/.*$/gm, '$1');
  const tests = code.search(/^#\[cfg\(test\)\]\s*\n(?:#\[.*\]\s*\n)*mod tests \{/m);
  return tests < 0 ? code : code.slice(0, tests);
}

/** Position juste après la parenthèse, l'accolade ou le chevron qui ferme celui de `start` */
function closing(code: string, start: number): number {
  const pairs: Record<string, string> = { '(': ')', '{': '}', '<': '>', '[': ']' };
  const open = code[start];
  const close = pairs[open];
  let depth = 0;
  for (let i = start; i < code.length; i++) {
    if (code[i] === open) depth++;
    else if (code[i] === close && !(close === '>' && code[i - 1] === '-') && --depth === 0) return i + 1;
  }
  throw new Error(`${open} jamais fermé : ${code.slice(start, start + 80)}`);
}

/** Découpe aux virgules qui ne sont pas dans un type ou un groupe */
function split(list: string): string[] {
  const parts: string[] = [];
  let depth = 0;
  let last = 0;
  let quoted = false;
  for (let i = 0; i < list.length; i++) {
    const c = list[i];
    if (c === '"') quoted = !quoted;
    if (quoted) continue;
    if ('(<{['.includes(c)) depth++;
    else if (')}]'.includes(c) || (c === '>' && list[i - 1] !== '-')) depth--;
    else if (c === ',' && depth === 0) {
      parts.push(list.slice(last, i));
      last = i + 1;
    }
  }
  parts.push(list.slice(last));
  return parts.map((part) => part.trim()).filter(Boolean);
}

const items: Item[] = [];
const commands: Command[] = [];
let registered = new Set<string>();

const sources = join(root, 'src-tauri/src');
for (const path of rustFiles(sources).sort()) {
  const module = path.slice(sources.length + 1).replaceAll('\\', '/').replace(/(\/mod)?\.rs$/, '').replaceAll('/', '::');
  const code = readRust(path);
  if (module === 'lib') {
    const list = code.split('generate_handler![')[1].split(']')[0];
    registered = new Set([...list.matchAll(/::(\w+)\s*(?:,|$)/g)].map((m) => m[1]));
  }
  for (const m of code.matchAll(/((?:^[ \t]*#\[[^\n]*\]\s*\n)*)^[ \t]*(?:pub(?:\([^)]*\))? )?(struct|enum) (\w+)(<[^>]*>)?\s*([{(;])/gm)) {
    const start = m.index + m[0].length - 1;
    const attrs = m[1];
    if (m[5] === ';' || !attrs.includes('Serialize') && !attrs.includes('Deserialize')) continue;
    const end = closing(code, start);
    const kind = m[2] === 'enum' ? 'enum' : m[5] === '(' ? 'tuple' : 'struct';
    items.push({ name: m[3], module, attrs, kind, body: code.slice(start + 1, end - 1) });
  }
  for (const m of code.matchAll(/^[ \t]*(?:pub(?:\([^)]*\))? )?type (\w+) = ([^;]+);/gm)) {
    items.push({ name: m[1], module, attrs: '', kind: 'alias', body: m[2] });
  }
  for (const m of code.matchAll(/#\[tauri::command[^\]]*\]\s*\n(?:\s*#\[[^\n]*\]\s*\n)*\s*pub(?:\([^)]*\))? (?:async )?fn (\w+)(?:<[^>]*>)?\(/g)) {
    const start = m.index + m[0].length - 1;
    const end = closing(code, start);
    const after = code.slice(end, code.indexOf('{', end));
    const result = after.includes('->') ? after.split('->')[1].trim() : '()';
    commands.push({ name: m[1], module, params: code.slice(start + 1, end - 1), result });
  }
}

/** Le type Rust nommé depuis `module`. Deux modules peuvent avoir un type du même nom */
function find(name: string, module: string): Item {
  const short = name.split('::').at(-1)!;
  const inPath = name.split('::').slice(0, -1).filter((part) => !['crate', 'super', 'self'].includes(part));
  const found = items.filter((item) => item.name === short);
  const near = found.filter((item) => (inPath.length ? item.module.endsWith(inPath.join('::')) : item.module === module));
  const item = near[0] ?? (found.length === 1 ? found[0] : undefined);
  if (!item) throw new Error(`Type Rust ${found.length ? 'ambigu' : 'introuvable'} : ${name} (${module}) ${found.map((f) => f.module).join(', ')}`);
  return item;
}

const pascal = (text: string) => text.split(/[_:]+/).filter(Boolean).map((part) => part[0].toUpperCase() + part.slice(1)).join('');
const camel = (text: string) => text.replace(/_(\w)/g, (_, c: string) => c.toUpperCase());

const written = new Map<Item, string>();
const names = new Map<Item, string>();

function nameOf(item: Item): string {
  const known = names.get(item);
  if (known) return known;
  const base = item.name;
  const name = [...names.values()].includes(base) ? pascal(item.module.split('::').at(-1)!) + base : base;
  names.set(item, name);
  written.set(item, ''); // un type peut se contenir lui-même
  written.set(item, declaration(item, name));
  return name;
}

const NUMBERS = /^(?:[iu](?:8|16|32|64|128|size)|f32|f64)$/;
const TEXTS = /^(?:str|String|PathBuf|Path|char)$/;

function toTs(raw: string, module: string): string {
  const type = raw.trim().replace(/^&\s*(?:'\w+\s+)?(?:mut\s+)?/, '').replace(/^'\w+\s+/, '').trim();
  if (type === '()') return 'null';
  if (type === 'bool') return 'boolean';
  if (NUMBERS.test(type)) return 'number';
  if (TEXTS.test(type)) return 'string';
  if (type.startsWith('(')) return `[${split(type.slice(1, -1)).map((part) => toTs(part, module)).join(', ')}]`;
  if (type.startsWith('[')) return arrayOf(toTs(type.slice(1, -1).split(';')[0], module));
  const generic = type.match(/^([\w:]+)<([\s\S]+)>$/);
  if (generic) {
    const outer = generic[1].split('::').at(-1)!;
    const inner = split(generic[2]);
    if (outer === 'Option') return `${toTs(inner[0], module)} | null`;
    if (['Vec', 'HashSet', 'BTreeSet', 'VecDeque'].includes(outer)) return arrayOf(toTs(inner[0], module));
    if (['HashMap', 'BTreeMap'].includes(outer)) return `Record<string, ${toTs(inner[1], module)}>`;
    if (['Box', 'Arc', 'Cow'].includes(outer)) return toTs(inner.at(-1)!, module);
    if (outer === 'Result') return toTs(inner[0], module);
    throw new Error(`Type Rust inconnu : ${type}`);
  }
  if (type.endsWith('ipc::Response')) return 'ArrayBuffer';
  if (type.endsWith('Value')) return 'unknown';
  return nameOf(find(type, module));
}

const arrayOf = (type: string) => (/[|&]/.test(type) ? `(${type})[]` : `${type}[]`);

function cased(name: string, attrs: string): string {
  const style = attrs.match(/rename_all = "([^"]+)"/)?.[1];
  const snake = name.replace(/([a-z0-9])([A-Z])/g, '$1_$2').toLowerCase();
  if (style === 'camelCase') return camel(snake);
  if (style === 'snake_case') return snake;
  if (style === 'kebab-case') return snake.replaceAll('_', '-');
  if (style === 'lowercase') return name.toLowerCase();
  return name;
}

interface Field {
  attrs: string;
  name: string;
  type: string;
}

function fieldsOf(body: string): Field[] {
  return split(body).map((part) => {
    const m = part.match(/^((?:#\[[\s\S]*?\]\s*)*)(?:pub(?:\([^)]*\))? )?(\w+)\s*:\s*([\s\S]+)$/);
    if (!m) throw new Error(`Champ illisible : ${part}`);
    return { attrs: m[1], name: m[2], type: m[3] };
  });
}

function objectOf(body: string, attrs: string, module: string, indent = ''): { lines: string[]; flat: string[] } {
  const lines: string[] = [];
  const flat: string[] = [];
  for (const field of fieldsOf(body)) {
    if (/serde\([^)]*\bskip\b/.test(field.attrs)) continue;
    if (/skip_serializing\b(?!_if)/.test(field.attrs)) continue;
    if (field.attrs.includes('flatten')) {
      const type = toTs(field.type, module);
      flat.push(type.endsWith(' | null') ? `Partial<${type.slice(0, -7)}>` : type);
      continue;
    }
    const key = field.attrs.match(/rename = "([^"]+)"/)?.[1] ?? cased(field.name, attrs);
    const optional = field.attrs.includes('skip_serializing_if') ? '?' : '';
    lines.push(`${indent}  ${/^\w+$/.test(key) ? key : `'${key}'`}${optional}: ${toTs(field.type, module)};`);
  }
  return { lines, flat };
}

function declaration(item: Item, name: string): string {
  const from = `/** ${item.module.replaceAll('::', '/')}.rs */\n`;
  if (item.kind === 'alias' || item.kind === 'tuple') {
    const type = item.kind === 'alias' ? item.body : item.body.replace(/^\s*pub /, '');
    return `${from}export type ${name} = ${toTs(type, item.module)};`;
  }
  if (item.kind === 'enum') {
    const tag = item.attrs.match(/tag = "([^"]+)"/)?.[1];
    const variants = split(item.body).map((part) => {
      const m = part.match(/^((?:#\[[\s\S]*?\]\s*)*)(\w+)\s*([\s\S]*)$/)!;
      const value = m[1].match(/rename = "([^"]+)"/)?.[1] ?? cased(m[2], item.attrs);
      const inside = m[3].trim();
      if (!inside && !tag) return `'${value}'`;
      if (!tag) throw new Error(`Variante sans tag : ${item.name}::${m[2]}`);
      const fields = inside.startsWith('{') ? objectOf(inside.slice(1, -1), '', item.module).lines.map((line) => ` ${line.trim()}`).join('') : '';
      return `{ ${tag}: '${value}';${fields} }`;
    });
    return `${from}export type ${name} = ${variants.join(' | ')};`;
  }
  const { lines, flat } = objectOf(item.body, item.attrs, item.module);
  const base = flat.length ? ` extends ${flat.join(', ')}` : '';
  return `${from}export interface ${name}${base} {\n${lines.join('\n')}\n}`;
}

/** Ce que Tauri donne lui-même à la commande ne vient pas de l'interface */
const INJECTED = /(?:^|[\s:&])(?:State|AppHandle|WebviewWindow|Window|Webview)\b/;

/** Ce que le moteur complète lui-même (`serde(default)`, `Option`) n'est pas obligatoire à l'envoi */
function sentAs(raw: string, module: string): string {
  const type = toTs(raw, module);
  const item = items.find((other) => names.get(other) === type);
  if (item?.kind !== 'struct') return type;
  if (/serde\([^)]*\bdefault\b/.test(item.attrs)) return `Partial<${type}>`;
  const free = fieldsOf(item.body)
    .filter((field) => /^Option</.test(field.type) || /\bdefault\b/.test(field.attrs))
    .map((field) => `'${field.name}'`);
  return free.length ? `WithDefaults<${type}, ${free.join(' | ')}>` : type;
}

const commandLines = commands
  .filter((command) => registered.has(command.name))
  .sort((a, b) => (a.name < b.name ? -1 : 1))
  .map((command) => {
    const args = split(command.params).flatMap((param) => {
      const at = param.indexOf(':');
      const type = param.slice(at + 1).trim();
      if (INJECTED.test(type)) return [];
      const optional = /^Option</.test(type) ? '?' : '';
      return [`${camel(param.slice(0, at).trim())}${optional}: ${sentAs(type, command.module)}`];
    });
    return `  ${command.name}: { args: ${args.length ? `{ ${args.join('; ')} }` : 'undefined'}; result: ${toTs(command.result, command.module)} };`;
  });

/** Un `Result` envoyé tel quel : { Ok } ou { Err } */
function eventType(type: string): string {
  const result = type.match(/^Result<(.+), (\w+)>$/);
  return result ? `{ Ok?: ${toTs(result[1], '')}; Err?: ${toTs(result[2], '')} }` : toTs(type, '');
}

const eventLines = Object.entries(EVENTS).map(([name, type]) => `  '${name}': ${eventType(type)};`);

const code = [
  '/* Écrit par scripts/rust-types.ts à partir du moteur (src-tauri) : ne pas modifier, relancer « npm run types » */',
  "/** `T`, dont les champs `K` sont complétés par le moteur s'ils manquent */\ntype WithDefaults<T, K extends keyof T> = Omit<T, K> & Partial<Pick<T, K>>;",
  ...[...written.entries()].sort(([a], [b]) => (names.get(a)! < names.get(b)! ? -1 : 1)).map(([, text]) => text),
  `/** Commandes du moteur : ce qu'elles demandent et ce qu'elles répondent */\nexport interface Commands {\n${commandLines.join('\n')}\n}`,
  `/** Événements envoyés par le moteur */\nexport interface BackendEvents {\n${eventLines.join('\n')}\n}`
].join('\n\n') + '\n';

if (process.argv.includes('--check')) {
  const current = readFileSync(OUTPUT, 'utf8').replaceAll('\r\n', '\n');
  if (current !== code) {
    console.error('src/js/backend-types.ts ne correspond plus au moteur : lancer « npm run types »');
    process.exit(1);
  }
} else {
  writeFileSync(OUTPUT, code);
  console.log(`${commandLines.length} commandes sur ${registered.size}, ${written.size} types`);
}

/* Dessine les fonds des thèmes (themes/v1/wallpapers) et note leur empreinte dans le catalogue.
   Edge, présent sur tout Windows, calcule chaque point dans un canvas et rend du WebP : rien à installer.
   npx tsx scripts/theme-wallpapers.ts [thème…] ; pour un nouveau fond, ajouter une fonction à PAINTERS */
import { spawn } from 'node:child_process';
import { createHash } from 'node:crypto';
import { existsSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';

const FOLDER = fileURLToPath(new URL('../themes/v1/', import.meta.url));
const CATALOG = join(FOLDER, 'catalog.json');
const EDGE = ['C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe', 'C:/Program Files/Microsoft/Edge/Application/msedge.exe'].find((p) => existsSync(p));

/* Ce qui suit s'exécute dans la page. Chaque fond donne sa couleur en (x, y) : x de 0 à 1,778, y de 0 (haut) à 1 */
const SHARED = `
const W = 2560, H = 1440;
const clamp = (v, a = 0, b = 1) => Math.max(a, Math.min(b, v));
const mix = (a, b, k) => a + (b - a) * k;
const smooth = (a, b, v) => { const k = clamp((v - a) / (b - a)); return k * k * (3 - 2 * k); };
const hex = (h) => [1, 3, 5].map((i) => parseInt(h.slice(i, i + 2), 16));
const blend = (a, b, k) => [mix(a[0], b[0], k), mix(a[1], b[1], k), mix(a[2], b[2], k)];
const hash = (x, y) => { let h = Math.imul(x, 374761393) + Math.imul(y, 668265263); h = Math.imul(h ^ (h >>> 13), 1274126177); return ((h ^ (h >>> 16)) >>> 0) / 4294967295; };
const noise = (x, y) => { const i = Math.floor(x), j = Math.floor(y); let u = x - i, v = y - j; u = u * u * u * (u * (u * 6 - 15) + 10); v = v * v * v * (v * (v * 6 - 15) + 10);
  return mix(mix(hash(i, j), hash(i + 1, j), u), mix(hash(i, j + 1), hash(i + 1, j + 1), u), v); };
const fbm = (x, y, n) => { let s = 0, a = 0.5; for (let k = 0; k < n; k++) { s += a * noise(x, y); x = x * 2.03 + 17.3; y = y * 2.01 + 9.1; a *= 0.5; } return s; };
`;

const PAINTERS: Record<string, string> = {
  // Des vagues de papier découpé, l'ombre de chacune sur la suivante
  corail: `
    const night = hex('#1a0d11'), coral = hex('#f0785f'), deep = hex('#5a2229');
    return (x, y) => {
      let c = blend(hex('#c25a4c'), hex('#4a1c24'), clamp(Math.hypot(x - 1.32, y - 0.04) / 1.15));
      for (let i = 0; i < 6; i++) {
        const top = 0.2 + i * 0.145 + 0.075 * Math.sin(x * (1.9 + i * 0.21) + i * 1.75) + 0.035 * Math.sin(x * 3.7 - i * 0.9);
        const inside = y - top, k = i / 5;
        const paper = blend(blend(coral, deep, smooth(0, 0.72, k)), night, smooth(0.35, 1, k) * 0.86);
        const lit = blend(paper, coral, 0.2 * (1 - k) * Math.exp(-Math.max(0, inside) * 26));
        const shaded = blend(lit, night, clamp(inside * 1.35) * 0.62 + 0.1 * smooth(1.2, 0, x));
        if (inside < 0) c = blend(c, night, 0.42 * Math.exp(inside * 30));
        c = blend(c, shaded, smooth(-0.0007, 0.0007, inside));
      }
      return c;
    };`,
  // Des dunes qui se suivent, la lumière basse à droite
  dune: `
    const night = hex('#120d08');
    return (x, y) => {
      let c = blend(hex('#b98549'), hex('#1b130b'), smooth(0, 0.78, Math.hypot((x - 1.34) * 0.62, y - 0.36)));
      [[0.4, 0.035, 2.1, 0.5], [0.49, 0.06, 1.75, 2.9], [0.6, 0.075, 1.5, 5.3], [0.76, 0.1, 1.2, 1.5]].forEach(([base, high, wide, at], i) => {
        const turn = x * wide * 1.9 + at, k = i / 3;
        const top = base - high * Math.sin(turn) - high * 0.32 * Math.sin(turn * 1.9 + 1.1);
        const slope = -Math.cos(turn) - 0.6 * Math.cos(turn * 1.9 + 1.1);
        const inside = y - top;
        // Le versant tourné vers la lumière ; plus bas, le sable suit sa pente et retombe dans l'ombre
        const face = smooth(-1.15, 1.25, slope + inside * 2.4 * Math.sin(turn * 0.8));
        const near = smooth(-0.1, 1.5, x);
        const sand = blend(night, blend(hex('#d29a5b'), hex('#7a5130'), k), mix(0.1, 0.72, face) * mix(0.55, 1, near));
        const ripple = 1 + 0.03 * Math.sin(inside * 210 + 7 * fbm(x * 2.2, y * 5 + i, 2)) * smooth(0.015, 0.08, inside) * face;
        const edge = blend(sand, hex('#f0c07c'), 0.26 * face * near * Math.exp(-Math.max(0, inside) * 120));
        const down = blend(edge, night, smooth(0, 0.34, inside) * 0.78);
        c = blend(c, down.map((v) => v * ripple), smooth(-0.0009, 0.0009, inside));
      });
      return c;
    };`,
  // Des rideaux de lumière, sans une étoile
  aurore: `
    const night = hex('#050d14');
    return (x, y) => {
      let c = blend(hex('#0a1c28'), night, smooth(0, 0.9, y));
      [[0.34, 0.0, '#3fe0ae', 0.62], [0.47, 5.2, '#39a9c9', 0.44], [0.27, 11.4, '#7a7be0', 0.3]].forEach(([base, seed, tone, force]) => {
        const fold = base + 0.17 * (fbm(x * 1.15 + seed, seed, 3) - 0.45) * 2 + 0.05 * Math.sin(x * 2.6 + seed);
        const up = fold - y;
        const rays = 0.5 + 0.5 * fbm(x * 15 + seed + up * 1.1, seed + 3, 3) * 1.7;
        const curtain = up < 0 ? Math.exp(up * 34) : Math.exp(-up * mix(4.2, 8.5, noise(x * 3 + seed, 2)));
        const spread = smooth(-0.1, 0.5, x) * smooth(1.95, 1.2, x);
        c = blend(c, hex(tone), clamp(curtain * rays * force * mix(0.35, 1, spread)));
      });
      const hills = 0.86 + 0.05 * Math.sin(x * 2.1 + 0.6) + 0.045 * (fbm(x * 3.2, 4, 4) - 0.5);
      return blend(c, hex('#03080c'), smooth(-0.001, 0.001, y - hills) * 0.92);
    };`,
  // Les courbes d'une carte, à peine posées sur l'encre
  encre: `
    const high = (x, y) => { const u = x * 0.8 + y * 0.6, v = y * 0.8 - x * 0.6; return noise(u * 1.5 + 3.1, v * 1.5 + 7.7) + 0.34 * noise(u * 3.1 + 11, v * 3.1 + 4) + 0.1 * noise(u * 6.3, v * 6.3 + 2); };
    return (x, y) => {
      const h = high(x, y) * 21, e = 0.0011;
      const steep = Math.hypot(high(x + e, y) - high(x - e, y), high(x, y + e) - high(x, y - e)) * 21 / (2 * e) + 0.4;
      const from = Math.abs(h - Math.round(h)) / steep;
      const strong = Math.round(h) % 5 === 0;
      const line = smooth(strong ? 0.0015 : 0.00105, 0.00025, from);
      const light = smooth(1.25, 0.05, Math.hypot(x - 1.28, y - 0.2));
      const paper = blend(hex('#0a0c12'), hex('#262d42'), light * 0.8 + 0.1 * (h / 30));
      return blend(paper, hex('#b9c8ee'), line * (strong ? 0.5 : 0.22) * mix(0.28, 1, light));
    };`,
  // De grands arcs qui se croisent, un liseré de lumière sur chacun
  neon: `
    const night = hex('#0b0816');
    return (x, y) => {
      let c = blend(hex('#2a1545'), night, smooth(0, 1.1, Math.hypot(x - 1.35, y - 0.15)));
      [[1.42, 0.2, 0.86, '#7a4dff'], [1.42, 0.2, 0.63, '#c45cf0'], [1.42, 0.2, 0.4, '#ff7ad9'], [0.18, 1.12, 0.52, '#5a55e8'], [0.18, 1.12, 0.34, '#a85cf0']].forEach(([cx, cy, r, tone]) => {
        const d = Math.hypot(x - cx, y - cy) - r, t = hex(tone);
        const around = 0.5 + 0.5 * Math.cos(Math.atan2(y - cy, x - cx) - 2.35);
        if (d < 0) c = blend(c, t, 0.05 + 0.13 * Math.exp(d * 9) * mix(0.3, 1, around));
        else c = blend(c, t, 0.2 * Math.exp(-d * 24) * mix(0.15, 1, around));
        c = blend(c, blend(t, [255, 255, 255], 0.25), smooth(0.0021, 0.0006, Math.abs(d)) * mix(0.12, 0.9, around ** 1.6));
      });
      return c;
    };`
};

/** Un grain d'un point : les longs dégradés ne font pas de marches sur une télé */
const page = (painter: string) => `<!doctype html><meta charset="utf-8"><body><script>
${SHARED}
const paint = (() => { ${painter} })();
const canvas = Object.assign(document.createElement('canvas'), { width: W, height: H });
const ctx = canvas.getContext('2d');
const image = ctx.createImageData(W, H);
for (let j = 0, i = 0; j < H; j++) for (let k = 0; k < W; k++, i += 4) {
  const c = paint((k + 0.5) / H, (j + 0.5) / H);
  const grain = (hash(k, j) + hash(k + 9973, j + 7919) - 1) * 1.6;
  for (let n = 0; n < 3; n++) image.data[i + n] = c[n] + grain;
  image.data[i + 3] = 255;
}
ctx.putImageData(image, 0, 0);
document.body.textContent = 'IMAGE' + canvas.toDataURL('image/webp', 0.9).split(',')[1] + 'FIN';
</script>`;

async function draw(id: string): Promise<Buffer> {
  const dir = mkdtempSync(join(tmpdir(), 'vesper-fond-'));
  try {
    const file = join(dir, 'page.html');
    writeFileSync(file, page(PAINTERS[id]));
    const out = await new Promise<string>((resolve, reject) => {
      const edge = spawn(EDGE!, ['--headless=new', '--disable-gpu', '--no-first-run', `--user-data-dir=${join(dir, 'edge')}`, '--dump-dom', pathToFileURL(file).href]);
      const parts: Buffer[] = [];
      edge.stdout.on('data', (part) => parts.push(part));
      edge.on('error', reject);
      edge.on('close', () => resolve(Buffer.concat(parts).toString('latin1')));
    });
    const [, image] = out.match(/IMAGE([A-Za-z0-9+/=]+)FIN/) || [];
    if (!image) throw new Error(`${id} : Edge n'a rien dessiné`);
    return Buffer.from(image, 'base64');
  } finally {
    rmSync(dir, { recursive: true, force: true, maxRetries: 10, retryDelay: 200 });
  }
}

if (!EDGE) throw new Error('Microsoft Edge est introuvable');
const catalog = JSON.parse(readFileSync(CATALOG, 'utf8'));
const asked = process.argv.slice(2);
const wanted = Object.keys(PAINTERS).filter((id) => !asked.length || asked.includes(id));
mkdirSync(join(FOLDER, 'wallpapers'), { recursive: true });
await Promise.all(
  wanted.map(async (id) => {
    const image = await draw(id);
    const name = createHash('sha256').update(image).digest('hex');
    writeFileSync(join(FOLDER, 'wallpapers', `${name}.webp`), image);
    const theme = catalog.themes.find((entry: { id: string }) => entry.id === id);
    if (theme) theme.wallpaper = name;
    console.log(`${id} : ${Math.round(image.length / 1024)} Ko, ${name}`);
  })
);
writeFileSync(CATALOG, `${JSON.stringify(catalog, null, 2)}\n`);
const used = new Set(catalog.themes.map((entry: { wallpaper?: string }) => `${entry.wallpaper}.webp`));
for (const name of readdirSync(join(FOLDER, 'wallpapers')).filter((file) => !used.has(file))) {
  console.log(`Plus dans le catalogue, à garder si une version publiée l'a montré : ${name}`);
}

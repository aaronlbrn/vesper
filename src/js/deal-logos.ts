/* Le logo des offres montrées en grand (deals.ts), à la place de leur nom écrit. Le moteur dit où le chercher ; ici, on
   vérifie qu'il se lit : certains sont vides, noirs, ou une image entière */
import { invokeBackend } from './backend.js';
import type { Deal } from './backend-types.js';

export interface Logo {
  src: string;
  /** Ses bords vides, à couper : en haut, à droite, en bas et à gauche, comme `inset()` */
  crop: string;
}

/** null : pas de logo lisible, le nom reste écrit */
const known = new Map<string, Logo | null>();
const asked = new Set<string>();

/** undefined : on ne sait pas encore */
export const logoOf = ({ id }: Deal) => known.get(id);

/** px : assez pour juger */
const SAMPLE = 160;
/** En dessous, un point est vide */
const SEEN = 64;
/** Un point clair, sur 255 */
const BRIGHT = 110;
/** Part de points clairs qu'il faut pour se lire sur le fond sombre */
const LEAST_BRIGHT = 0.1;
/** Au-delà, c'est une image et non un logo : il n'y a pas de vide entre les lettres */
const MOST_FULL = 0.97;

/** Ce qu'il faut couper autour du logo, ou null s'il ne se lit pas */
export function cropOf(pixels: Uint8ClampedArray, width: number, height: number): string | null {
  let [top, right, bottom, left] = [height, -1, -1, width];
  let seen = 0;
  let bright = 0;
  for (let i = 0; i < width * height; i++) {
    const [r, g, b, alpha] = pixels.subarray(i * 4, i * 4 + 4);
    if (alpha < SEEN) continue;
    const x = i % width;
    const y = Math.floor(i / width);
    top = Math.min(top, y);
    bottom = Math.max(bottom, y);
    left = Math.min(left, x);
    right = Math.max(right, x);
    seen++;
    if (Math.max(r, g, b) > BRIGHT) bright++;
  }
  if (!seen || bright / seen < LEAST_BRIGHT || seen / ((right - left + 1) * (bottom - top + 1)) > MOST_FULL) return null;
  const part = (px: number, of: number) => `${((px / of) * 100).toFixed(1)}%`;
  return [part(top, height), part(width - 1 - right, width), part(height - 1 - bottom, height), part(left, width)].join(' ');
}

/** null : elle manque, ou elle ne convient pas */
async function read(src: string): Promise<Logo | null> {
  const image = new Image();
  image.crossOrigin = 'anonymous';
  image.src = src;
  try {
    await image.decode();
    const scale = Math.min(1, SAMPLE / image.naturalWidth);
    const width = Math.max(1, Math.round(image.naturalWidth * scale));
    const height = Math.max(1, Math.round(image.naturalHeight * scale));
    const context = Object.assign(document.createElement('canvas'), { width, height }).getContext('2d', { willReadFrequently: true })!;
    context.drawImage(image, 0, 0, width, height);
    const crop = cropOf(context.getImageData(0, 0, width, height).data, width, height);
    return crop ? { src, crop } : null;
  } catch {
    return null;
  }
}

/** Cherche une fois ceux qu'on ne connaît pas. `changed` : à chaque réponse */
export function findLogos(deals: Deal[], changed: () => void) {
  deals.filter(({ id }) => !asked.has(id)).forEach(async ({ id }) => {
    asked.add(id);
    let found: Logo | null = null;
    try {
      for (const src of (await invokeBackend('deal_logos', { gameId: id })) || []) if ((found = await read(src))) break;
    } catch {
      // Sans réponse, le nom écrit suffit
    }
    known.set(id, found);
    changed();
  });
}

/* Couleur d'accent : dix couleurs choisies, ou une teinte sur mesure. Toujours assez claire pour le thème derrière */
export const ACCENTS = [
  { id: 'ruby', color: '#ff6b7d' },
  { id: 'tangerine', color: '#ffa14f' },
  { id: 'gold', color: '#f5cb5c' },
  { id: 'lime', color: '#b9e067' },
  { id: 'mint', color: '#6fdcae' },
  { id: 'lagoon', color: '#4fd3d6' },
  { id: 'azure', color: '#74b3ff' },
  { id: 'lavender', color: '#b09bff' },
  { id: 'pink', color: '#f78fd0' },
  { id: 'pearl', color: '#e6e9ef' }
];

export const HUE_STEP = 5;
const MIN_CONTRAST = 4.5; // celui d'un texte normal, d'après les règles d'accessibilité du web

export const isAccent = (value: string) => /^#[0-9a-f]{6}$/i.test(value);
export const rgbOf = (hex: string): [number, number, number] =>
  [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16)) as [number, number, number];
const hexOf = (rgb: number[]) => `#${rgb.map((v) => Math.round(v).toString(16).padStart(2, '0')).join('')}`;

function luminance(hex: string) {
  const [r, g, b] = rgbOf(hex).map((v) => (v / 255 <= 0.04045 ? v / 255 / 12.92 : ((v / 255 + 0.055) / 1.055) ** 2.4));
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
}

export function contrast(a: string, b: string) {
  const [light, dark] = [luminance(a), luminance(b)].sort((x, y) => y - x);
  return (light + 0.05) / (dark + 0.05);
}

/** La couleur choisie, éclaircie s'il le faut : tous les thèmes sont sombres, et `surface` est leur fond le plus clair */
export function readableAccent(hex: string, { surface }: { surface: string }) {
  let color = hex;
  for (let white = 0.05; contrast(color, surface) < MIN_CONTRAST && white <= 1; white += 0.05) {
    color = hexOf(rgbOf(hex).map((v) => v + (255 - v) * white));
  }
  return color;
}

/** Une teinte, de 0 à 359, avec la même vivacité pour toutes */
export function accentOfHue(hue: number) {
  const [s, l] = [0.9, 0.7];
  return hexOf(
    [0, 8, 4].map((n) => {
      const k = (n + hue / 30) % 12;
      return 255 * (l - s * Math.min(l, 1 - l) * Math.max(-1, Math.min(k - 3, 9 - k, 1)));
    })
  );
}

export function hueOf(hex: string) {
  const [r, g, b] = rgbOf(hex);
  const max = Math.max(r, g, b);
  const range = max - Math.min(r, g, b);
  if (!range) return 0;
  const sixth = max === r ? (g - b) / range : max === g ? (b - r) / range + 2 : (r - g) / range + 4;
  return (Math.round((sixth * 60) / HUE_STEP) * HUE_STEP + 360) % 360;
}

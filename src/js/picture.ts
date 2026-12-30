/* Vos images : une photo de profil, la jaquette d'un site. Choisies dans Windows, dessinées ici à la bonne taille */
import { invokeBackend } from './backend.js';
import { t } from './i18n.js';

/** Le numéro d'un fond choisi pendant l'essai d'un thème, tant qu'il n'est pas enregistré */
export const DRAFT = 'draft';
let draft: { poster: string; wide: string } | null = null;

/** Une image gardée par Vesper. `wide` : son fond plein écran */
export const ownPicture = (id: string, wide = false) =>
  id === DRAFT && draft
    ? `data:image/webp;base64,${wide ? draft.wide : draft.poster}`
    : `http://vesper-art.localhost/mine/${id}${wide ? '-wide' : ''}?v=1`;

/** Ouvre le sélecteur de Windows. Rien si on renonce */
async function pickPicture() {
  const bytes = await invokeBackend('pick_picture');
  if (!bytes || !bytes.byteLength) return null;
  try {
    return await createImageBitmap(new Blob([bytes]));
  } catch (_) {
    throw t('picture.unreadable');
  }
}

interface Box {
  x?: number;
  y?: number;
  width: number;
  height: number;
}

/** L'image choisie, ou une déjà dessinée */
type CanvasImage = ImageBitmap | HTMLCanvasElement;
type LogoTone = 'dark' | 'light';

function canvasOf(width: number, height: number) {
  const canvas = Object.assign(document.createElement('canvas'), { width, height });
  const ctx = canvas.getContext('2d');
  ctx!.imageSmoothingQuality = 'high';
  return { canvas, ctx };
}

const toBase64 = (canvas: HTMLCanvasElement, quality = 0.88) => canvas.toDataURL('image/webp', quality).split(',')[1];
// Le moteur refuse une image de plus de 3 Mo (pictures.rs) : quatre lettres pour trois octets
const MAX_BASE64 = 4 * 1024 * 1024;

/** Remplit (`fill`) ou tient dans une boîte : place et taille de l'image, centrée */
export function fitted(image: { width: number; height: number }, box: Box, fill?: boolean): [x: number, y: number, width: number, height: number] {
  const scale = Math[fill ? 'max' : 'min'](box.width / image.width, box.height / image.height);
  const [width, height] = [image.width * scale, image.height * scale];
  return [(box.x || 0) + (box.width - width) / 2, (box.y || 0) + (box.height - height) / 2, width, height];
}

/** Un logo détouré : clair ou sombre, pour choisir ce qu'on met derrière. Null pour une photo */
function cutOut(image: CanvasImage): LogoTone | null {
  const { ctx } = canvasOf(48, 48);
  ctx!.drawImage(image, 0, 0, 48, 48);
  const { data } = ctx!.getImageData(0, 0, 48, 48);
  let [clear, light, seen] = [0, 0, 0];
  for (let i = 0; i < data.length; i += 4) {
    const alpha = data[i + 3] / 255;
    if (alpha < 0.5) clear++;
    light += alpha * (0.3 * data[i] + 0.59 * data[i + 1] + 0.11 * data[i + 2]);
    seen += alpha;
  }
  if (clear < 48 * 48 * 0.03) return null;
  return light / (seen || 1) < 90 ? 'dark' : 'light';
}

function blurred(ctx: CanvasRenderingContext2D, image: CanvasImage, box: Box, blur: number, brightness: number) {
  // Plus grand que la boîte : le flou rendrait les bords transparents
  const larger = { x: -blur * 2, y: -blur * 2, width: box.width + blur * 4, height: box.height + blur * 4 };
  ctx.filter = `blur(${blur}px) brightness(${brightness})`;
  ctx.drawImage(image, ...fitted(image, larger, true));
  ctx.filter = 'none';
}

/** Jaquette 2:3. Une image d'une autre forme reste entière, devant elle-même en flou */
function drawPoster(image: CanvasImage, logo: LogoTone | null) {
  const box = { width: 600, height: 900 };
  const { canvas, ctx } = canvasOf(box.width, box.height);
  const shape = image.width / image.height;
  if (logo) {
    const paint = ctx!.createLinearGradient(0, 0, 0, box.height);
    // Le nom du site s'écrit en blanc tout en bas : même un fond clair y devient sombre
    const [from, middle, to] = logo === 'dark' ? ['#f4f6fa', '#d3dae6', '#3d465a'] : ['#27304a', '#171d2c', '#0b0d11'];
    paint.addColorStop(0, from);
    paint.addColorStop(0.68, middle);
    paint.addColorStop(1, to);
    ctx!.fillStyle = paint;
    ctx!.fillRect(0, 0, box.width, box.height);
    ctx!.drawImage(image, ...fitted(image, { x: 84, y: 150, width: 432, height: 500 }));
  } else if (shape > 0.55 && shape < 0.85) {
    ctx!.drawImage(image, ...fitted(image, box, true));
  } else {
    blurred(ctx!, image, box, 40, 0.6);
    ctx!.drawImage(image, ...fitted(image, box));
  }
  return canvas;
}

/** Fond plein écran : l'image si elle est assez grande, sinon la jaquette en flou */
function drawWide(image: CanvasImage, poster: HTMLCanvasElement, logo: LogoTone | null) {
  const box = { width: 1920, height: 1080 };
  const { canvas, ctx } = canvasOf(box.width, box.height);
  if (!logo && image.width >= 1000 && image.width / image.height > 1.3) ctx!.drawImage(image, ...fitted(image, box, true));
  else blurred(ctx!, poster, box, 70, 0.6);
  return canvas;
}

/** Choisit la jaquette d'un site : ses deux dessins, à enregistrer avec lui. Null si on renonce */
export async function pickCover() {
  const image = await pickPicture();
  if (!image) return null;
  const logo = cutOut(image);
  const poster = drawPoster(image, logo);
  return { poster: toBase64(poster), wide: toBase64(drawWide(image, poster, logo)) };
}

/** L'image remplit cette taille, assez légère pour le moteur */
function drawn(image: CanvasImage, width: number, height: number) {
  const { canvas, ctx } = canvasOf(width, height);
  ctx!.drawImage(image, ...fitted(image, { width, height }, true));
  let drawing = '';
  for (const quality of [0.88, 0.75, 0.6, 0.4]) {
    drawing = toBase64(canvas, quality);
    if (drawing.length <= MAX_BASE64) break;
  }
  return drawing;
}

/** Un fond d'écran : l'image entière, et une petite pour les menus. Null si on renonce */
async function pickWallpaper() {
  const image = await pickPicture();
  if (!image) return null;
  // Une image plus petite que l'écran n'est pas agrandie ici : Windows le fait aussi bien, sans rien peser
  const wide = Math.min(2560, Math.max(960, Math.round(Math.min(image.width, (image.height * 16) / 9))));
  return { poster: drawn(image, 480, 270), wide: drawn(image, wide, Math.round((wide * 9) / 16)) };
}

/** Choisit et enregistre un fond d'écran. Renvoie son numéro, ou null si on renonce */
export async function importWallpaper() {
  const picture = await pickWallpaper();
  return picture && invokeBackend('save_wallpaper_picture', { picture });
}

/** Choisit un fond sans l'enregistrer : `DRAFT` le montre. Faux si on renonce */
export async function draftWallpaper() {
  const picture = await pickWallpaper();
  if (picture) draft = picture;
  return Boolean(picture);
}

/** Enregistre le fond choisi pendant l'essai. Renvoie son numéro */
export const saveDraft = () => invokeBackend('save_wallpaper_picture', { picture: draft! });

export function forgetDraft() {
  draft = null;
}

/** Choisit et enregistre une photo de profil, carrée. Renvoie son numéro, ou null si on renonce */
export async function importAvatar() {
  const image = await pickPicture();
  if (!image) return null;
  const side = Math.min(512, Math.max(image.width, image.height));
  const { canvas, ctx } = canvasOf(side, side);
  const [x, y, width, height] = fitted(image, { width: side, height: side }, true);
  // Sur une photo en hauteur, le visage est rarement au milieu
  ctx!.drawImage(image, x, y * 0.6, width, height);
  return invokeBackend('save_avatar_picture', { picture: { poster: toBase64(canvas) } });
}

const BANNER_SIDE = 2560;

/** Choisit et enregistre une bannière : une jaquette pour les menus, et l'image jamais recadrée, pour choisir ce
    qu'on en voit. Renvoie son numéro, ou null si on renonce */
export async function importBanner() {
  const image = await pickPicture();
  if (!image) return null;
  const scale = Math.min(1, BANNER_SIDE / image.width, BANNER_SIDE / image.height);
  const side = (length: number) => Math.max(1, Math.round(length * scale));
  return invokeBackend('save_banner_picture', {
    picture: { poster: drawn(image, 400, 600), wide: drawn(image, side(image.width), side(image.height)) }
  });
}

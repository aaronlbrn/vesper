/* Jaquettes et fonds des applications multimédia, dessinés à partir de leur logo.
   Tracés : Simple Icons (CC0). Les logos restent la propriété de leurs marques. */
const LOGOS: Record<string, string> = {
  youtube:
    'M23.498 6.186a3.016 3.016 0 0 0-2.122-2.136C19.505 3.545 12 3.545 12 3.545s-7.505 0-9.377.505A3.017 3.017 0 0 0 .502 6.186C0 8.07 0 12 0 12s0 3.93.502 5.814a3.016 3.016 0 0 0 2.122 2.136c1.871.505 9.376.505 9.376.505s7.505 0 9.377-.505a3.015 3.015 0 0 0 2.122-2.136C24 15.93 24 12 24 12s0-3.93-.502-5.814zM9.545 15.568V8.432L15.818 12l-6.273 3.568z',
  stremio:
    'M12 0a1.2 1.2 0 0 0-.85.354L.353 11.15c-.47.47-.47 1.227 0 1.697L11.15 23.647a1.2 1.2 0 0 0 1.7 0l10.797-10.8c.47-.47.47-1.226 0-1.696L12.85.354A1.2 1.2 0 0 0 12 0zm-1.674 7.586a.2.2 0 0 1 .002 0 .2.2 0 0 1 .129.04l5.729 4.214a.2.2 0 0 1 0 .323l-5.73 4.213a.2.2 0 0 1-.317-.16v-8.43a.2.2 0 0 1 .187-.2z',
  jellyfin:
    'M12 .002C8.826.002-1.398 18.537.16 21.666c1.56 3.129 22.14 3.094 23.682 0C25.384 18.573 15.177 0 12 0zm7.76 18.949c-1.008 2.028-14.493 2.05-15.514 0C3.224 16.9 9.92 4.755 12.003 4.755c2.081 0 8.77 12.166 7.759 14.196zM12 9.198c-1.054 0-4.446 6.15-3.93 7.189.518 1.04 7.348 1.027 7.86 0 .511-1.027-2.874-7.19-3.93-7.19z',
  twitch:
    'M11.571 4.714h1.715v5.143H11.57zm4.715 0H18v5.143h-1.714zM6 0L1.714 4.286v15.428h5.143V24l4.286-4.286h3.428L22.286 12V0zm14.571 11.143l-3.428 3.428h-3.429l-3 3v-3H6.857V1.714h13.714Z',
  crunchyroll:
    'M2.909 13.436C2.914 7.61 7.642 2.893 13.468 2.898c5.576.005 10.137 4.339 10.51 9.819q.021-.351.022-.706C24.007 5.385 18.64.006 12.012 0S.007 5.36 0 11.988 5.36 23.994 11.988 24q.412 0 .815-.027c-5.526-.338-9.9-4.928-9.894-10.538Zm16.284.155a4.1 4.1 0 0 1-4.095-4.103 4.1 4.1 0 0 1 2.712-3.855 8.95 8.95 0 0 0-4.187-1.037 9.007 9.007 0 1 0 8.997 9.016q-.001-.847-.15-1.651a4.1 4.1 0 0 1-3.278 1.63Z'
};

// Repère du logo : un carré de 24, comme les tracés
const NETFLIX = `<path fill="#b1060f" d="M5.398 1.5V24c1.873-.225 2.81-.312 4.715-.398V14.83zM13.887 0v9.172l4.715 13.33V0z"/><path fill="#e50914" d="M5.398 0l8.348 23.602c2.346.059 4.856.398 4.856.398L10.113 0z"/>`;
const PLEX_CHEVRON = '<path fill="url(#ink)" d="M6 0h7l8 12-8 12H6l8-12z"/>';
// Son côté gauche est droit : il s'efface, sinon il coupe l'écran en deux
const PLAY = '<path fill="url(#fade)" d="M4 1.5L23 12 4 22.5z"/>';
const DIAMOND = '<path fill="#a88bff" d="M12 0l12 12-12 12L0 12z"/>';
const logo = (name: string, fill: string) => `<path fill="${fill}" d="${LOGOS[name]}"/>`;

/* from → to : le fond ; ink : le dégradé du logo ; mark : le logo ; echo : le même en très grand, coupé par le bord */
/** De quoi dessiner une application : son numéro, sa couleur, et l'initiale d'un site ajouté */
export interface MediaLook {
  id: string;
  accent: string;
  letter?: string;
}

interface Art {
  from: string;
  to: string;
  ink?: string[];
  mark: string;
  echo: string;
  veil: number;
  tilt: number;
}

const ART: Record<string, Art> = {
  youtube_tv: { from: '#ff3024', to: '#8c0a04', mark: logo('youtube', '#fff'), echo: PLAY, veil: 0.13, tilt: 0 },
  stremio: { from: '#4a2fa8', to: '#120a2e', ink: ['#c9b8ff', '#7b5bf5'], mark: logo('stremio', 'url(#ink)'), echo: DIAMOND, veil: 0.16, tilt: 0 },
  plex: { from: '#3a3222', to: '#0e0f11', ink: ['#ffc63a', '#d98a00'], mark: '', echo: PLEX_CHEVRON, veil: 1, tilt: 0 },
  jellyfin: { from: '#1a2a5c', to: '#050817', ink: ['#aa5cc3', '#00a4dc'], mark: logo('jellyfin', 'url(#ink)'), echo: logo('jellyfin', 'url(#ink)'), veil: 0.2, tilt: 0 },
  twitch: { from: '#a66bff', to: '#4a1a9e', mark: logo('twitch', '#fff'), echo: logo('twitch', '#fff'), veil: 0.13, tilt: 12 },
  netflix: { from: '#3b0508', to: '#050505', mark: '', echo: NETFLIX, veil: 1, tilt: 0 },
  crunchyroll: { from: '#ff8a2b', to: '#b83a00', mark: logo('crunchyroll', '#fff'), echo: logo('crunchyroll', '#fff'), veil: 0.15, tilt: -20 }
};

/** Une application sans logo : l'initiale de son nom, en petit et en très grand */
function letterArt(letter: string, accent: string): Art {
  const safe = letter.replace(/[<>&"']/g, '');
  const mark = `<text x="12" y="19.4" text-anchor="middle" font-family="Segoe UI, sans-serif" font-weight="700" font-size="21" fill="#fff">${safe}</text>`;
  return { from: accent, to: '#0b0d11', mark, echo: mark, veil: 0.1, tilt: -12 };
}

const at = (shape: string, x: number, y: number, size: number, tilt = 0) =>
  `<g transform="translate(${x} ${y}) rotate(${tilt}) scale(${size / 24}) translate(-12 -12)">${shape}</g>`;

function scene({ id, accent, letter = '' }: { id: string; accent: string; letter?: string }, width: number, height: number, shapes: (art: Art) => string) {
  const art = ART[id] || letterArt(letter, accent);
  const [ink, inkEnd] = art.ink || ['#fff', '#fff'];
  const svg = `<svg xmlns="http://www.w3.org/2000/svg" width="${width}" height="${height}" viewBox="0 0 ${width} ${height}">
    <defs>
      <radialGradient id="bg" cx="0.3" cy="0.12" r="1.05"><stop offset="0" stop-color="${art.from}"/><stop offset="1" stop-color="${art.to}"/></radialGradient>
      <linearGradient id="ink" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="${ink}"/><stop offset="1" stop-color="${inkEnd}"/></linearGradient>
      <linearGradient id="fade"><stop offset="0" stop-color="#fff" stop-opacity="0"/><stop offset="0.8" stop-color="#fff"/></linearGradient>
    </defs>
    <rect width="${width}" height="${height}" fill="url(#bg)"/>${shapes(art)}
  </svg>`;
  return `data:image/svg+xml,${encodeURIComponent(svg)}`;
}

const cache = new Map<string, string>();
function once(key: string, draw: () => string) {
  if (!cache.has(key)) cache.set(key, draw());
  return cache.get(key);
}

const POSTER_ECHO: Record<string, number[]> = {
  youtube_tv: [250, 400, 620],
  plex: [200, 250, 300],
  netflix: [200, 250, 340],
  jellyfin: [200, 330, 900],
  stremio: [200, 250, 640]
};

/** Jaquette 2:3 */
export function mediaPoster(app: MediaLook) {
  return once(`poster:${app.id}:${app.accent}:${app.letter}`, () =>
    scene(app, 400, 600, (art) => {
      const [x, y, size] = POSTER_ECHO[app.id] || [310, 470, 620];
      return `<g opacity="${art.veil}">${at(art.echo, x, y, size, art.tilt)}</g>${at(art.mark, 200, 250, 200)}`;
    })
  );
}

/** Fond plein écran 16:9 : le logo à droite, le titre se lit à gauche */
export function mediaBackdrop(app: MediaLook) {
  return once(`fond:${app.id}:${app.accent}:${app.letter}`, () =>
    scene(app, 1920, 1080, (art) => `<g opacity="${Math.max(art.veil, 0.22)}">${at(art.echo, 1420, 600, 1250, art.tilt)}</g>`)
  );
}

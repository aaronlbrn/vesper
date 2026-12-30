/* Goûts gardés par la page, enregistrés dans settings.json avec le reste (page_store.rs).
   localStorage n'en est que la copie : elle se lit sans attendre le moteur, et les autres fenêtres la voient */

const KEYS = ['vesper.prefs', 'vesper.library.sort', 'vesper.music.lyrics', 'vesper.night', 'vesper.searches', 'vesper.planets', 'vesper.arrivals', 'vesper.gifts.told'] as const;
type Key = (typeof KEYS)[number];

const RESTORED_KEY = 'vesper.page_restored';
const SAVE_AFTER_MS = 300;

let timer: ReturnType<typeof setTimeout> | null = null;

const readAll = () =>
  Object.fromEntries(KEYS.map((key) => [key, localStorage.getItem(key)] as const).filter((entry): entry is [Key, string] => entry[1] !== null));

function save() {
  if (!timer) return;
  clearTimeout(timer);
  timer = null;
  const page = readAll();
  // Chargé ici seulement : ce module passe avant tous les autres.
  // Un échec est déjà dans le journal ; la copie de la page reste, et repart au prochain changement
  import('./backend.js').then(({ invokeBackend }) => invokeBackend('save_page', { page })).catch(() => {});
}

function saveSoon() {
  if (typeof window === 'undefined' || !window.__TAURI__) return;
  clearTimeout(timer!);
  timer = setTimeout(save, SAVE_AFTER_MS);
}

/** `null` l'oublie */
export function keepInPage(key: Key, value: string | null) {
  try {
    if (value === null) localStorage.removeItem(key);
    else localStorage.setItem(key, value);
  } catch (_) {}
  saveSoon();
}

/** Une fois par ouverture de Vesper : après un rechargement, la copie de la page est la plus récente */
export function restorePage() {
  const kept = window.__VESPER_PAGE__;
  try {
    if (!kept || sessionStorage.getItem(RESTORED_KEY)) return;
    sessionStorage.setItem(RESTORED_KEY, '1');
    // Rien dans le fichier : la version d'avant ne gardait ces goûts que dans la page
    if (!Object.keys(kept).length) {
      saveSoon();
      return;
    }
    for (const key of KEYS) {
      if (typeof kept[key] === 'string') localStorage.setItem(key, kept[key]);
      else localStorage.removeItem(key);
    }
  } catch (_) {}
}

// Les textes se lisent aussi sans aucune page, dans les tests
if (typeof window !== 'undefined') {
  restorePage();
  window.addEventListener('pagehide', save);
}

/* Internationalisation (i18n) : 9 langues (fr, en, es, de, it, pt, ru, ja, zh) */
import de from '../locales/de.js';
import en from '../locales/en.js';
import es from '../locales/es.js';
import fr from '../locales/fr.js';
import it from '../locales/it.js';
import ja from '../locales/ja.js';
import pt from '../locales/pt.js';
import ru from '../locales/ru.js';
import zh from '../locales/zh.js';
import { prefs, setPref } from './prefs.js';
import type { TextVars } from './types.js';

export const DICTIONARIES: Record<string, Record<string, string>> = { fr, en, es, de, it, pt, ru, ja, zh };

export const SUPPORTED_LOCALES = [
  { code: 'fr', label: 'Français', intl: 'fr-FR' },
  { code: 'en', label: 'English', intl: 'en-US' },
  { code: 'es', label: 'Español', intl: 'es-ES' },
  { code: 'de', label: 'Deutsch', intl: 'de-DE' },
  { code: 'it', label: 'Italiano', intl: 'it-IT' },
  { code: 'pt', label: 'Português', intl: 'pt-BR' },
  { code: 'ru', label: 'Русский', intl: 'ru-RU' },
  { code: 'ja', label: '日本語', intl: 'ja-JP' },
  { code: 'zh', label: '中文', intl: 'zh-CN' }
];

const SUPPORTED_SET = new Set(SUPPORTED_LOCALES.map((l) => l.code));

export function normalizeLocaleCode(raw: unknown) {
  const base = String(raw || '')
    .trim()
    .toLowerCase()
    .split(/[-_]/)[0];
  return SUPPORTED_SET.has(base) ? base : null;
}

// Demandée à chaque texte et à chaque comparaison du tri : la relire coûtait presque tout le temps d'un déplacement
let systemLocale: string | null = null;
if (typeof window !== 'undefined') window.addEventListener('languagechange', () => (systemLocale = null));

export function detectSystemLocale() {
  return (systemLocale ??= readSystemLocale());
}

function readSystemLocale() {
  if (typeof navigator !== 'undefined' && /jsdom/i.test(navigator.userAgent || '')) {
    return 'fr';
  }
  const candidates =
    typeof navigator !== 'undefined'
      ? [...(Array.isArray(navigator.languages) ? navigator.languages : []), navigator.language]
      : [];
  return localeFrom(candidates);
}

/** La première langue que Vesper connaît, sinon l'anglais */
export function localeFrom(candidates: readonly string[]) {
  for (const cand of candidates) {
    const code = normalizeLocaleCode(cand);
    if (code) return code;
  }
  return 'en';
}

export function getLocalePref() {
  return prefs.locale === 'auto' || SUPPORTED_SET.has(prefs.locale) ? prefs.locale : 'auto';
}

export function getLocale() {
  const pref = getLocalePref();
  return pref === 'auto' ? detectSystemLocale() : pref;
}

export function getIntlLocale() {
  const code = getLocale();
  const entry = SUPPORTED_LOCALES.find((l) => l.code === code);
  return entry ? entry.intl : 'fr-FR';
}

export function setLocale(code: string) {
  const next = code === 'auto' ? 'auto' : normalizeLocaleCode(code) || 'auto';
  setPref('locale', next);
  applyDocumentLocale();
  return getLocale();
}

export function t(key: string, vars?: TextVars): string {
  const loc = getLocale();
  const dict: Record<string, string> = DICTIONARIES[loc] || fr;
  let str = dict[key];
  if (str === undefined) str = DICTIONARIES.en[key];
  if (str === undefined) str = DICTIONARIES.fr[key];
  if (str === undefined) return key;
  if (!vars) return str;
  return str.replace(/\{(\w+)\}/g, (_, k: string) => (vars[k] !== undefined ? String(vars[k]) : `{${k}}`));
}

/** Une phrase avec un nombre : 0 jeu en français, 0 games en anglais, 21 игра en russe */
export function tCount(n: number, oneKey: string, manyKey: string, vars?: TextVars) {
  const key = new Intl.PluralRules(getLocale()).select(n) === 'one' ? oneKey : manyKey;
  return t(key, { count: n.toLocaleString(getIntlLocale()), ...vars });
}

export function applyDomTranslations(root: ParentNode | null = typeof document !== 'undefined' ? document : null) {
  if (!root || typeof root.querySelectorAll !== 'function') return;
  for (const el of root.querySelectorAll<HTMLElement>('[data-i18n]')) {
    const key = el.getAttribute('data-i18n');
    if (key) el.textContent = t(key);
  }
  for (const el of root.querySelectorAll<HTMLElement>('[data-i18n-placeholder]')) {
    const key = el.getAttribute('data-i18n-placeholder');
    if (key) el.setAttribute('placeholder', t(key));
  }
  for (const el of root.querySelectorAll<HTMLElement>('[data-i18n-aria]')) {
    const key = el.getAttribute('data-i18n-aria');
    if (key) el.setAttribute('aria-label', t(key));
  }
  for (const el of root.querySelectorAll<HTMLElement>('[data-i18n-title]')) {
    const key = el.getAttribute('data-i18n-title');
    if (key) el.setAttribute('title', t(key));
  }
}

export function applyDocumentLocale() {
  const locale = getLocale();
  if (typeof document !== 'undefined' && document.documentElement) {
    document.documentElement.lang = locale;
  }
  if (typeof window !== 'undefined' && window.__TAURI__?.core?.invoke) {
    window.__TAURI__.core.invoke('set_app_locale', { locale }).catch(() => {});
  }
  applyDomTranslations();
}

export function getLocaleOptions() {
  return [
    { value: 'auto', label: t('lang.auto') },
    ...SUPPORTED_LOCALES.map((l) => ({ value: l.code, label: l.label }))
  ];
}

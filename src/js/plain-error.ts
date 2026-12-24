/* Une erreur écrite pour un développeur ne se lit pas sur la télé : une phrase simple la remplace, le détail va au journal */
import { getLocale, t } from './i18n.js';

// Ce qu'écrivent JavaScript, Windows et les bibliothèques du moteur
const TECHNICAL = [
  /\b[A-Za-z]*(?:Error|Exception)\b ?:/,
  /^(?:undefined|null|NaN|\[object \w+\])?$/,
  /\b0x[0-9a-f]{4,}\b|\b(?:os )?error -?\d+\b|\bH?RESULT\b|\bNTSTATUS\b|\bE(?:RROR)?_[A-Z_]{3,}\b/i,
  /\bat line \d+|\bline \d+ column \d+|\.(?:js|rs):\d+/,
  /\bis not (?:a function|defined|iterable|an object)\b|\bCannot (?:read|set) propert/,
  /\bfailed to \w+|\berror (?:sending|decoding|trying)\b|\bdns error\b|\bchannel closed\b|\bpanicked\b|\bpoisoned\b/i,
  /\binvalid (?:args?|type|value|length|digit|utf-?8)\b|\bmissing (?:field|required)\b|\bunknown (?:field|variant)\b|\bexpected (?:value|one of|ident)\b|\bEOF while\b/i,
  /\bnot allowed by ACL\b|\bcommand \S+ not found\b|(?:^|:\s*)connection (?:refused|reset|closed)\b|\bconnection (?:reset|closed) by peer\b|\boperation timed out\b|\bno such file\b|\bunspecified error\b/i
];

// Une phrase anglaise dans une interface qui ne l'est pas. Un titre de jeu a rarement un de ces verbes en plus de ces mots
const ENGLISH_VERBS = /\b(?:is|are|could|cannot|can't|failed|unable|must|occurred|does)\b/i;
const ENGLISH_WORDS = /\b(?:the|this|not|to|denied|found|invalid|closed|refused|missing|already|required|specified|registered|unavailable|available|unexpected)\b/i;

function isTechnical(text: string) {
  if (TECHNICAL.some((sign) => sign.test(text))) return true;
  return getLocale() !== 'en' && /^[\x20-\x7e\s]+$/.test(text) && ENGLISH_VERBS.test(text) && ENGLISH_WORDS.test(text);
}

const JAPANESE_OR_CHINESE = /[\u3040-\u30ff\u4e00-\u9fff]/;

/** `text` : ce que lit le joueur. `detail` : ce qui part au journal, `null` si la phrase était déjà claire */
export function plainError(raw: unknown): { text: string; detail: string | null } {
  const text = String(raw == null ? '' : raw).trim();
  if (!isTechnical(text)) return { text, detail: null };
  // « Impossible d'ouvrir Spotify : Accès refusé. (os error 5) » : la phrase du moteur reste, sans son détail
  const [, phrase] = text.match(/^(.{6,}?)(?: ?: |：)/) || [];
  if (phrase && /^[^a-z]/.test(phrase) && /[ \u3040-\u9fff]/.test(phrase) && !isTechnical(phrase) && !isTechnical(`${phrase}:`)) {
    return { text: phrase + (JAPANESE_OR_CHINESE.test(phrase) ? '。' : '.'), detail: text };
  }
  return { text: t('error.generic'), detail: text };
}

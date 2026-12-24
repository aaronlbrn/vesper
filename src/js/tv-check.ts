/* « Garder cette image ? » : sans réponse, le Bureau revient tout seul (le compte à rebours est tenu par tv_check.rs) */
import { invokeBackend } from './backend.js';
import { refreshGlyphs, showToast } from './feedback.js';
import { escapeHtml } from './format.js';
import { t } from './i18n.js';
import { state } from './state.js';
import type { TvCheckEvent } from './backend-types.js';

let ticking: ReturnType<typeof setTimeout> | null = null;

const CHOICES = [
  { get label() { return t('header.switch_desk'); }, run: refuse },
  { get label() { return t('tvcheck.keep'); }, run: keep }
];

/** seconds à 0 : la question ne se pose plus */
export function applyTvCheck({ seconds }: TvCheckEvent) {
  clearInterval(ticking!);
  if (!seconds) {
    state.tvCheck = null;
    render();
    return;
  }
  // Comme Windows : sur un écran noir, un appui au hasard ramène le Bureau
  state.tvCheck = { end: Date.now() + seconds * 1000, focus: 0 };
  ticking = setInterval(showSeconds, 250);
  if (typeof ticking.unref === 'function') ticking.unref();
  render();
}

function showSeconds() {
  const left = document.getElementById('tvCheckSeconds');
  if (left && state.tvCheck) left.textContent = String(Math.max(0, Math.ceil((state.tvCheck.end - Date.now()) / 1000)));
}

type TvAnswer = 'keep_tv_settings' | 'restore_desktop_now';

async function answer(cmd: TvAnswer) {
  applyTvCheck({ seconds: 0 });
  try {
    await invokeBackend(cmd);
  } catch (err) {
    showToast(String(err), true);
  }
}

function keep() {
  return answer('keep_tv_settings');
}

function refuse() {
  return answer('restore_desktop_now');
}

export function tvCheckAction(action: string) {
  const check = state.tvCheck;
  if (action === 'cancel') refuse();
  else if (action === 'confirm') CHOICES[check!.focus].run();
  else if (['left', 'right', 'up', 'down'].includes(action)) {
    check!.focus = action === 'left' || action === 'up' ? 0 : 1;
    render();
  }
}

function render() {
  const el = document.getElementById('tvCheck');
  const check = state.tvCheck;
  el!.classList.toggle('open', Boolean(check));
  if (!check) {
    el!.innerHTML = '';
    return;
  }
  const checkTextHtml = escapeHtml(t('tvcheck.text', { seconds: '__SEC__' })).replace(
    '__SEC__',
    '<strong id="tvCheckSeconds" class="mono"></strong>'
  );
  el!.innerHTML = `
    <div class="setup-panel confirm-panel">
      <div>
        <h2 class="setup-title" id="tvCheckTitle">${escapeHtml(t('tvcheck.title'))}</h2>
        <p class="setup-sub" id="tvCheckText">${checkTextHtml}</p>
      </div>
      <div class="tv-check-actions">
        ${CHOICES.map(
          ({ label }, i) =>
            `<button type="button" class="btn-secondary ${i === check.focus ? 'focused-row' : ''}" data-tv-check="${i}">${escapeHtml(label)}</button>`
        ).join('')}
      </div>
    </div>`;
  el!.querySelectorAll<HTMLElement>('[data-tv-check]').forEach((btn) => {
    btn.onclick = () => CHOICES[Number(btn.getAttribute('data-tv-check'))].run();
  });
  showSeconds();
  refreshGlyphs();
}

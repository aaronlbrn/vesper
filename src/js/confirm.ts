/* Fenêtre de confirmation */
import { refreshGlyphs } from './feedback.js';
import { escapeHtml } from './format.js';
import { t } from './i18n.js';
import { state } from './state.js';
import type { ConfirmOptions } from './types.js';

/** `isSafe` : rien ne sera perdu, le bouton n'est pas rouge. `items` : une liste à la place du texte */
export function openConfirmModal({ title, message, items = null, confirmLabel, cancelLabel, isSafe = false, onConfirm, onCancel }: ConfirmOptions) {
  state.confirmModal = {
    open: true,
    title,
    message,
    items,
    confirmLabel: confirmLabel || t('common.confirm'),
    cancelLabel: cancelLabel || t('common.cancel'),
    isSafe,
    focusIndex: 0,
    onConfirm,
    onCancel
  };
  renderConfirmModal();
  document.getElementById('confirmModal')!.classList.add('open');
}

export function closeConfirmModal() {
  const { onCancel } = state.confirmModal;
  state.confirmModal.open = false;
  state.confirmModal.onConfirm = null;
  state.confirmModal.onCancel = null;
  document.getElementById('confirmModal')!.classList.remove('open');
  if (onCancel) onCancel();
}

export function renderConfirmModal() {
  const body = document.getElementById('confirmModalBody');
  const cm = state.confirmModal;
  body!.innerHTML = `
    <div>
      <h2 class="setup-title" style="margin-top: 0;">${escapeHtml(cm.title)}</h2>
      ${
        cm.items
          ? `<ul class="news-list">${cm.items.map((item) => `<li>${escapeHtml(item)}</li>`).join('')}</ul>`
          : `<p class="setup-sub">${escapeHtml(cm.message)}</p>`
      }
    </div>
    <div class="modal-footer" style="margin-top: 1rem; justify-content: flex-end;">
      <div class="modal-footer-actions">
        <button type="button" class="btn-secondary btn-compact ${cm.focusIndex === 0 ? 'focused-row' : ''}" id="btnConfirmCancel"><span class="pad-glyph pad-only" data-pad-btn="cancel"></span>${escapeHtml(cm.cancelLabel)}</button>
        <button type="button" class="${cm.isSafe ? 'btn-secondary btn-compact' : 'btn-danger'} ${cm.focusIndex === 1 ? 'focused-row' : ''}" id="btnConfirmOk">${escapeHtml(cm.confirmLabel)}</button>
      </div>
    </div>
  `;
  (document.getElementById('btnConfirmCancel') as HTMLButtonElement).onclick = closeConfirmModal;
  (document.getElementById('btnConfirmOk') as HTMLButtonElement).onclick = async () => {
    const fn = cm.onConfirm;
    cm.onCancel = null;
    closeConfirmModal();
    if (fn) await fn();
  };
  refreshGlyphs();
}

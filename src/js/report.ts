/* Signaler un problème : Vesper prépare le rapport (report.rs), la personne le relit et l'envoie */
import { invokeBackend } from './backend.js';
import { openConfirmModal } from './confirm.js';
import { showToast } from './feedback.js';
import { t } from './i18n.js';

async function prepareReport() {
  try {
    const report = await invokeBackend('problem_report');
    const isCopied = await navigator.clipboard.writeText(report!).then(
      () => true,
      () => false
    );
    if (!isCopied) await invokeBackend('open_logs');
    await invokeBackend('open_report_page');
    if (isCopied) showToast(t('settings.report_copied'), false, { kind: 'success' });
    else showToast(t('settings.report_in_logs'), true);
  } catch (err) {
    showToast(String(err), true);
  }
}

export const askReport = () =>
  openConfirmModal({
    title: t('settings.report'),
    message: t('settings.report_text'),
    confirmLabel: t('settings.report_confirm'),
    isSafe: true,
    onConfirm: prepareReport
  });

// Signaler un problème : un rapport à relire, et rien qui parte tout seul
import assert from 'node:assert/strict';
import { after, beforeEach, test } from 'node:test';
import { calls, press, replies, settle, state } from './helpers.js';
const { getGlobalSettings } = await import('../src/js/settings-global.js');

after(() => setTimeout(() => process.exit(), 50));

const copied: any[] = [];
let refuse = false;
Object.defineProperty(navigator, 'clipboard', {
  value: { writeText: async (text: string) => (refuse ? Promise.reject(new Error('refusé')) : copied.push(text)) }
});
const asked = () => calls.map((c) => c.cmd).filter((cmd) => ['problem_report', 'open_report_page', 'open_logs'].includes(cmd));
const row = () => getGlobalSettings().flatMap((p) => p.rows).find((r) => r.id === 'report');
const toast = () => document.getElementById('toast')!.textContent;

beforeEach(() => {
  calls.length = 0;
  copied.length = 0;
  refuse = false;
  replies.problem_report = 'Vesper 0.12.0';
});

test('rien n’est préparé avant d’avoir dit oui', async () => {
  row()!.run!();
  assert.equal(state.confirmModal.open, true);
  assert.match(document.getElementById('confirmModalBody')!.textContent, /Rien ne part sans vous/);
  await press('cancel');
  assert.deepEqual(asked(), []);
});

test('le rapport est copié, puis la page s’ouvre', async () => {
  row()!.run!();
  await press('right', 'confirm');
  await settle();
  assert.deepEqual(copied, ['Vesper 0.12.0']);
  assert.deepEqual(asked(), ['problem_report', 'open_report_page']);
  assert.match(toast(), /copié/);
});

test('copie impossible : le rapport reste à côté des journaux, qui s’ouvrent', async () => {
  refuse = true;
  row()!.run!();
  await press('right', 'confirm');
  await settle();
  assert.deepEqual(asked(), ['problem_report', 'open_logs', 'open_report_page']);
  assert.match(toast(), /rapport\.txt/);
});

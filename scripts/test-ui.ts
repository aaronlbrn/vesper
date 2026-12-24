// Lance les tests de l'interface : tous, ou ceux nommés (« npm run test:ui -- media screens »)
import { spawnSync } from 'node:child_process';
import { readdirSync } from 'node:fs';

const names = process.argv.slice(2);
const files = readdirSync('tests').filter((f) => f.endsWith('.test.ts') && (!names.length || names.includes(f.slice(0, -'.test.ts'.length))));
if (!files.length) {
  console.error(`Aucun test à lancer : ${names.join(', ')}`);
  process.exit(1);
}
process.exit(spawnSync(process.execPath, ['--import', 'tsx', '--test', ...files.map((f) => `tests/${f}`)], { stdio: 'inherit' }).status ?? 1);

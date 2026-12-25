// Outil hors ligne pour générer la paire de clés Ed25519 Vesper Pro et signer des clés de licence.
// Usage :
//   npx tsx scripts/gen-pro-key.ts keygen
//   npx tsx scripts/gen-pro-key.ts sign <private.pem> <id> [YYYY-MM-DD]
import { createPrivateKey, generateKeyPairSync, sign } from 'node:crypto';
import { readFileSync } from 'node:fs';

const [cmd, arg1, arg2, arg3] = process.argv.slice(2);

if (cmd === 'keygen') {
  const { publicKey, privateKey } = generateKeyPairSync('ed25519');
  const spki = publicKey.export({ type: 'spki', format: 'der' }) as Buffer;
  const rawPub = spki.subarray(spki.length - 32);
  const rustBytes = [...rawPub].map((b) => `0x${b.toString(16).padStart(2, '0')}`).join(', ');
  console.log('=== PUBLIC KEY (coller dans src-tauri/src/pro.rs -> PUBLIC_KEY) ===');
  console.log(`[${rustBytes}]`);
  console.log('\n=== PRIVATE KEY PEM (GARDER HORS GIT, EN LIEU SÛR) ===');
  console.log(privateKey.export({ type: 'pkcs8', format: 'pem' }));
} else if (cmd === 'sign' && arg1 && arg2) {
  const pem = readFileSync(arg1, 'utf8');
  const key = createPrivateKey(pem);
  const issued = arg3 || new Date().toISOString().slice(0, 10);
  const payload = JSON.stringify({ edition: 'pro', id: arg2, issued });
  const sig = sign(null, Buffer.from(payload, 'utf8'), key);
  const b64 = (buf: Buffer) => buf.toString('base64url');
  console.log(`VESPER-PRO-${b64(Buffer.from(payload, 'utf8'))}.${b64(sig)}`);
} else {
  console.error('Usage:\n  npx tsx scripts/gen-pro-key.ts keygen\n  npx tsx scripts/gen-pro-key.ts sign <private.pem> <id> [YYYY-MM-DD]');
  process.exit(1);
}

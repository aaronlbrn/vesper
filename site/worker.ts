// playvesper.app : les pages, et /download qui mène toujours au dernier installateur
const RELEASES = 'https://github.com/aaronlbrn/vesper/releases';

type Get = (url: string, init?: RequestInit) => Promise<Response>;

/** L'installateur de la dernière version. Si GitHub ne répond pas, la page des versions */
export async function installerUrl(get: Get = fetch): Promise<string> {
  try {
    // `cf` : Cloudflare garde la réponse cinq minutes
    const init = { signal: AbortSignal.timeout(4000), cf: { cacheTtl: 300, cacheEverything: true } } as RequestInit;
    const response = await get(`${RELEASES}/latest/download/latest.json`, init);
    const { version } = (await response.json()) as { version?: unknown };
    if (response.ok && typeof version === 'string' && /^\d+\.\d+\.\d+$/.test(version)) {
      return `${RELEASES}/download/v${version}/Vesper_${version}_x64-setup.exe`;
    }
  } catch {
    // La page des versions convient toujours
  }
  return `${RELEASES}/latest`;
}

export default {
  async fetch(request: Request, env: { ASSETS: { fetch(request: Request): Promise<Response> } }): Promise<Response> {
    if (new URL(request.url).pathname !== '/download') return env.ASSETS.fetch(request);
    return new Response(null, { status: 302, headers: { Location: await installerUrl(), 'Cache-Control': 'no-store' } });
  }
};

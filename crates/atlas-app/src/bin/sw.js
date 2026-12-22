// Leonida Atlas's service worker (written to dist/sw.js by atlas-shell).
//
// A repeat visit to the app's page (/ and /3d/, any query) is answered from the copy kept on the
// last visit, without waiting on the network, while the current page is fetched and kept for the
// next visit. The kept copy is served only when every content-hashed file it loads (the app's
// script and its snippets, the wasm, the data packs) is still in the browser's HTTP cache, so a
// kept page never points at files a deploy has removed: it runs as it did last time, and the
// visit after a deploy picks up the new page. Everything else goes to the network untouched.
const CACHE = 'atlas-shell-1';
const PAGES = ['/', '/3d/'];
// The page names every hashed file it loads: the app's script, the snippets it imports (in a
// comment), the wasm and the data packs.
const HASHED =
  /\/(?:app|data)\/(?:snippets\/[\w-]+-[0-9a-f]{16}\/[\w./-]+\.js|[\w-]+\.[0-9a-f]{16}\.(?:js|wasm|bin))/g;

self.addEventListener('install', (event) => {
  self.skipWaiting();
  // The page that registered this worker is kept now, so the very next visit is answered here.
  event.waitUntil(
    caches
      .open(CACHE)
      .then((cache) => cache.addAll(PAGES.map((p) => new Request(p, { cache: 'no-cache' }))))
      .catch(() => {}),
  );
});

self.addEventListener('activate', (event) => {
  event.waitUntil(
    (async () => {
      for (const name of await caches.keys()) {
        if (name.startsWith('atlas-shell-') && name !== CACHE) await caches.delete(name);
      }
      if (self.registration.navigationPreload) await self.registration.navigationPreload.enable();
      await self.clients.claim();
    })(),
  );
});

self.addEventListener('fetch', (event) => {
  const request = event.request;
  if (request.mode !== 'navigate' || request.method !== 'GET') return;
  const url = new URL(request.url);
  if (url.origin !== location.origin) return;
  const network = (async () => (await event.preloadResponse) || fetch(request))();
  if (!PAGES.includes(url.pathname)) {
    event.respondWith(network);
    return;
  }
  const kept = network.then(async (response) => {
    const html = (response.headers.get('content-type') || '').includes('text/html');
    if (response.ok && html && !response.redirected) {
      await (await caches.open(CACHE)).put(url.pathname, response.clone());
    }
    return response;
  });
  event.waitUntil(kept.catch(() => {}));
  event.respondWith(
    (async () => {
      try {
        const copy = await (await caches.open(CACHE)).match(url.pathname);
        if (copy && (await loadable(await copy.clone().text()))) return copy;
      } catch {}
      return kept;
    })(),
  );
});

// Whether the page's hashed files are all in the HTTP cache (no network request is made).
async function loadable(html) {
  const files = [...new Set(html.match(HASHED) || [])];
  if (!files.some((f) => f.endsWith('.wasm'))) return false;
  const found = await Promise.all(
    files.map((path) =>
      fetch(path, { cache: 'only-if-cached', mode: 'same-origin' })
        .then((r) => {
          if (r.body) r.body.cancel();
          return r.ok;
        })
        .catch(() => false),
    ),
  );
  return found.every(Boolean);
}

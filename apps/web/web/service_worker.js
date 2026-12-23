// Opens the web app without a connection. Flutter has no such worker of its own any more.
//
// It only ever saves the files of the build, which are the same for everybody. Requests to the
// server's own paths are left alone, so no answer that belongs to an account is stored here and
// signing out has nothing to clear. What the app keeps for offline use is in its own database.
//
// Flutter names its files without a content hash, so the server always comes first and each file
// it sends replaces the saved one.

const CACHE = 'app-files';
const HOME = self.registration.scope;
const SERVER = ['api', 'mcp', 'push'];

const isFile = (url) => {
  if (!url.startsWith(HOME)) return false;
  const path = new URL(url).pathname.slice(new URL(HOME).pathname.length);
  return !SERVER.includes(path.split('/')[0]) && /\.\w+$/.test(path);
};

// The app's page, not the sign-in page of a proxy.
const isPage = async (response) =>
  response.status === 200 && (await response.clone().text()).includes('flutter_bootstrap.js');

async function save(key, response) {
  const cache = await caches.open(CACHE);
  await cache.put(key, response);
}

async function answer(request, key, isGood) {
  let response;
  try {
    response = await fetch(request);
    if (response.status < 500) {
      // A full disk only costs the offline copy.
      if (await isGood(response)) await save(key, response.clone()).catch(() => {});
      return response;
    }
  } catch (_) {
    // Offline: the saved copy below.
  }
  const saved = await caches.match(key, { cacheName: CACHE, ignoreVary: true });
  return saved || response || Response.error();
}

self.addEventListener('install', () => self.skipWaiting());
self.addEventListener('activate', (event) => event.waitUntil(self.clients.claim()));

self.addEventListener('fetch', (event) => {
  const { request } = event;
  if (request.method !== 'GET' || request.headers.has('Range')) return;
  const url = request.url.split(/[?#]/)[0];
  const path = url.startsWith(HOME) ? url.slice(HOME.length) : null;
  if (path === null || SERVER.includes(path.split('/')[0])) return;
  if (request.destination === 'document') event.respondWith(answer(request, HOME, isPage));
  else if (isFile(url)) event.respondWith(answer(request, url, (response) => response.status === 200));
});

// The files that the first visit loaded before this worker was there (offline.js).
self.addEventListener('message', (event) => {
  if (event.data?.type !== 'loaded') return;
  const files = event.data.files.map((file) => file.split(/[?#]/)[0]).filter(isFile);
  event.waitUntil(
    Promise.all([
      answer(new Request(HOME), HOME, isPage),
      ...files.map((file) => answer(new Request(file), file, (response) => response.status === 200)),
    ]),
  );
});

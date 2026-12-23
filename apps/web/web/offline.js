// Starts the worker that opens the app without a connection (service_worker.js). It waits for the
// first frame, so that it never slows the start.
window.addEventListener('flutter-first-frame', async function () {
  if (!('serviceWorker' in navigator)) return;
  const first = !navigator.serviceWorker.controller;
  try {
    await navigator.serviceWorker.register('service_worker.js', { updateViaCache: 'none' });
    if (!first) return;
    const { active } = await navigator.serviceWorker.ready;
    const files = performance.getEntriesByType('resource').map((entry) => entry.name);
    active.postMessage({ type: 'loaded', files });
  } catch (_) {
    // The app works without it, but only with a connection.
  }
});

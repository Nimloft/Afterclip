import { latestRelease } from '../release.mjs';

const json = (release, seconds) => Response.json(release, {
  headers: { 'Cache-Control': `public, max-age=${seconds}` },
});

export async function onRequestGet({ request, waitUntil }) {
  const cache = caches.default;
  const key = new Request(new URL('/release', request.url));
  const cached = await cache.match(key);
  if (cached) return cached;

  // Kept for a week, and used only when neither source answers.
  const lastGood = new Request(new URL('/release?last-good', request.url));
  try {
    const release = await latestRelease();
    waitUntil(Promise.all([cache.put(key, json(release, 120)), cache.put(lastGood, json(release, 604800))]));
    return json(release, 120);
  } catch {
    const saved = await cache.match(lastGood);
    if (saved) return json(await saved.json(), 60);
    return Response.json({ error: 'Release information is temporarily unavailable' }, {
      status: 503,
      headers: { 'Cache-Control': 'no-store' },
    });
  }
}

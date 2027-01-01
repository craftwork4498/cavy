// Lets the site open without a connection, by keeping a copy of its files. It only ever
// handles those: documents are in the page's own storage, and never come through here.
//
// scripts/post-build.sh fills in the next three lines, so each release has a new version
// of this file. Browsers notice that, and fetch the new files beside the old ones.
const VERSION = "";
const FILES = []; // Everything needed to open and edit a document.
const EXTRAS = []; // Kept once they have been used.

// Other projects share this address, and their caches aren't ours.
const PREFIX = "cavy-files-";
const CACHE = PREFIX + VERSION;

const address = (file) => new URL(file, self.registration.scope).href;
// These names change with their contents, so a copy is never out of date.
const isFixed = (file) => /-[0-9a-f]{16}(_bg)?\.\w+$/.test(file);

self.addEventListener("install", (e) => e.waitUntil(install()));
self.addEventListener("activate", (e) => e.waitUntil(removeOld()));
self.addEventListener("fetch", (e) => {
  const url = new URL(e.request.url);
  const file = [...FILES, ...EXTRAS].find((f) => address(f) === url.origin + url.pathname);
  if (e.request.method === "GET" && file !== undefined) e.respondWith(answer(e, file));
});

async function install() {
  const cache = await caches.open(CACHE);
  const add = async (file) => {
    // The engine rarely changes, and is most of the download.
    const kept = isFixed(file) && (await caches.match(address(file)));
    const response = kept || (await fetch(address(file), { cache: isFixed(file) ? "default" : "no-cache" }));
    if (!response.ok) throw new Error(`${response.status} for ${file}`);
    await cache.put(address(file), response);
  };
  await Promise.all(FILES.map(add));
  // Just after a release, the host may still give out the old page. Without its own
  // files it wouldn't open, so give up and try again on the next visit.
  const page = await (await cache.match(address("./"))).text();
  if (!FILES.filter((f) => /^cavy-web-.*js$/.test(f)).every((f) => page.includes(f))) {
    await caches.delete(CACHE);
    throw new Error("the page is from another version");
  }
  for (const file of EXTRAS) {
    const kept = await caches.match(address(file));
    if (kept) await cache.put(address(file), kept);
  }
}

// Runs once no page is using the version before.
async function removeOld() {
  const old = (await caches.keys()).filter((key) => key.startsWith(PREFIX) && key !== CACHE);
  await Promise.all(old.map((key) => caches.delete(key)));
}

async function answer(e, file) {
  const cache = await caches.open(CACHE);
  const kept = () => cache.match(address(file));
  if (isFixed(file)) {
    const copy = await kept();
    if (copy) return copy;
  }
  try {
    // So that a new release is seen straight away.
    const response = await fetch(e.request);
    if (response.ok && EXTRAS.includes(file)) e.waitUntil(cache.put(address(file), response.clone()));
    return response;
  } catch (error) {
    const copy = await kept();
    if (copy) return copy;
    throw error;
  }
}

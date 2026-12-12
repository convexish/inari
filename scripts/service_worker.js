// Built as app/web/sw.js. The scope keeps caches separate on shared Pages origins.
const version = "__VERSION__";
const root = self.registration.scope;
const prefix = `inari:${root}:`;
const cacheName = prefix + version;
const assets = [
  "index.html", "manifest.webmanifest", "icon-192.png", "icon-512.png",
  `pkg/inari.js?v=${version}`, `pkg/inari_bg.wasm?v=${version}`,
].map((path) => root + path);

async function install() {
  const cache = await caches.open(cacheName);
  const requests = assets.map((url) =>
    new Request(url, { cache: url.includes("?v=") ? "default" : "reload" }),
  );
  // addAll commits only if every file downloads successfully.
  await cache.addAll(requests);
}

async function removeOldCaches() {
  for (const key of await caches.keys()) {
    if (key.startsWith(prefix) && key !== cacheName) await caches.delete(key);
  }
}

self.addEventListener("install", (event) => event.waitUntil(install()));
self.addEventListener("activate", (event) => event.waitUntil(removeOldCaches()));

self.addEventListener("fetch", (event) => {
  const { method, url } = event.request;
  if (method !== "GET") return;
  // Pin the loader to this worker's JS and wasm, including during updates.
  if (url === root + "pkg/version.txt") {
    event.respondWith(new Response(version));
    return;
  }
  // A bookmarked game may include a query string. Keep bundle versions exact.
  const path = event.request.mode === "navigate" ? url.split("?")[0] : url;
  const key = path === root ? root + "index.html" : path;
  if (assets.includes(key)) {
    event.respondWith(caches.match(key, { cacheName }).then((hit) => hit ?? fetch(event.request)));
  }
});

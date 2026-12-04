/* Only the same-origin built application is cached. User data is not cached. */
importScripts("./build/offline-assets.js");
const root = new URL(self.registration.scope);
const base = "kalker-toolkit-" + encodeURIComponent(root.pathname) + ":";
const cacheName = base + self.KALKER_OFFLINE.tag;
const known = new Set(
    ["./", "./index.html", "./favicon.png", "./offline-register.js", ...self.KALKER_OFFLINE.list.map(name => "./build/" + name)]
        .map(path => new URL(path, root).href)
);
self.addEventListener("install", event => {
    event.waitUntil(caches.open(cacheName).then(cache => cache.addAll(
        [...known].map(url => new Request(url, { cache: "reload", credentials: "same-origin" }))
    )));
    // Keep serving old tabs with their compatible version until they close.
});
self.addEventListener("activate", event => {
    event.waitUntil((async () => {
        for (const name of await caches.keys()) {
            if (name.startsWith(base) && name !== cacheName) await caches.delete(name);
        }
        await self.clients.claim();
    })());
});
self.addEventListener("fetch", event => {
    if (event.request.method !== "GET") return;
    const url = new URL(event.request.url);
    if (url.origin !== root.origin) return;
    // Standard entry points may carry a query string; never cache that query.
    if (event.request.mode === "navigate" &&
        (url.pathname === root.pathname || url.pathname === new URL("index.html", root).pathname)) {
        event.respondWith((async () => {
            // The active worker must serve a matching HTML/bundle generation.
            const cache = await caches.open(cacheName);
            return (await cache.match(new URL("./", root).href)) || fetch(event.request);
        })());
        return;
    }
    if (known.has(url.href)) {
        event.respondWith((async () => (await (await caches.open(cacheName)).match(url.href)) || fetch(event.request))());
    }
});

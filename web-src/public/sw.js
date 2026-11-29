// 앱 껍데기(index.html, 해시가 붙은 js/css, 아이콘, 지도 엔진(/vendor)과 간단한 세계 지도(/maps))만 보관한다. 외부 지도 타일은 보관하지 않는다. /api 는 건드리지 않는다 (사진과 권한은 항상 서버에서 확인).
const CACHE = "gallery-shell-v152";
const MIDC = "gallery-mid"; // 뷰어용 mid(1080)는 따로 둔다: 개수 정리 때 수만 장짜리 썸네일 목록을 훑지 않게 하려는 것.
const SHARE = "gallery-share"; // 다른 앱(갤러리 등)에서 공유로 넘어온 파일을 앱이 올리기 창을 열 때까지 잠깐 둔다.
const THUMBS = "gallery-thumbs"; // 그리드 썸네일(160/480)만 오래 보관한다. 직접 로그아웃하거나 "캐시 비우기"를 누를 때만 앱이 지운다.
// 오래된 것부터 지운다. 사진이 수만 장이어도 되도록 개수 한도를 넉넉히 두고, 기기 저장 공간이 부족해질 때만 더 지운다.
const MAX_THUMBS = 60000;
// 일반 사진 경로만 캐시한다. 공유 앨범 경로는 멤버십 철회가 즉시 반영되도록 캐시하지 않는다.
const IMG_RE = /^\/api\/(?:albums\/[0-9a-f-]+\/)?assets\/([0-9a-f-]+)\/(thumbnail|mid)$/;
const MAX_MID = 500;
async function trimMid(c) {
  try {
    const ks = await c.keys();
    if (ks.length > MAX_MID) await Promise.all(ks.slice(0, ks.length - MAX_MID + 100).map((k) => c.delete(k)));
  } catch (e) {}
}
// 0.57.2: 정리는 10분에 한 번까지, 한 번에 하나만. 예전에는 새로 받은 썸네일 100장에 한 번꼴로 수만 개짜리 목록(c.keys())을 읽어서,
// 그동안 같은 저장소의 꺼내기(c.match)가 줄줄이 기다려 썸네일이 한동안 멈출 수 있었다. 목록은 저장 공간이 넘칠 때나 3000장마다만 읽는다.
let trimAt = 0, trimBusy = false, putsSince = 0;
async function trim(c) {
  if (trimBusy || Date.now() - trimAt < 600000) return;
  trimBusy = true; trimAt = Date.now();
  try {
    let over = false;
    if (self.navigator && navigator.storage && navigator.storage.estimate) {
      const e = await navigator.storage.estimate();
      over = !!e.quota && e.usage / e.quota > 0.7;
    }
    if (!over && putsSince < 3000) return;
    putsSince = 0;
    const ks = await c.keys();
    over = over || ks.length > MAX_THUMBS;
    if (over) await Promise.all(ks.slice(0, Math.max(500, Math.floor(ks.length * 0.1))).map((k) => c.delete(k)));
  } catch (e) {} finally { trimBusy = false; }
}
self.addEventListener("install", (e) => {
  e.waitUntil(caches.open(CACHE).then((c) => c.add("/")).catch(() => {}).then(() => self.skipWaiting()));
});
self.addEventListener("activate", (e) => {
  // 이전 앱 셸이 있었다면 업데이트다. 이전 버전은 앨범 썸네일을 일반 썸네일 키로 저장했으므로 기존 이미지 캐시도 한 번 비운다.
  const keysP = caches.keys();
  const shellChanged = keysP.then((ks) => ks.some((k) => /^gallery-shell-v\d+$/.test(k) && k !== CACHE)).catch(() => false);
  // v88 already stopped caching shared-album media. Purge media caches only when upgrading from a pre-v88 shell;
  // deleting every v=1 thumbnail on every activation caused a cold-cache stall after ordinary UI updates.
  const purgeLegacyMedia = keysP.then((ks) => ks.some((k) => { const m = k.match(/^gallery-shell-v(\d+)$/); return !!m && Number(m[1]) < 88; })).catch(() => false);
  const reloadClients = () => self.clients.matchAll({ type: "window" }).then((cs) => Promise.all(cs.map((c) => c.navigate(c.url).catch(() => {}))));
  e.waitUntil(keysP
    .then((ks) => Promise.all(ks.filter((k) => k !== CACHE && k !== THUMBS && k !== MIDC && k !== SHARE).map((k) => caches.delete(k))))
    .then(() => purgeLegacyMedia)
    .then((purge) => purge ? Promise.all([caches.delete(THUMBS), caches.delete(MIDC)]) : null)
    // 0.63.0: 서비스 워커가 깨어나는 동안 서버 요청을 미리 시작한다 (앱 시작 속도)
    .then(() => (self.registration.navigationPreload ? self.registration.navigationPreload.enable().catch(() => {}) : null))
    .then(() => self.clients.claim())
    .then(() => shellChanged)
    .then((changed) => changed ? reloadClients() : null));
});
self.addEventListener("fetch", (e) => {
  const r = e.request, u = new URL(r.url);
  if (r.method === "POST" && u.origin === self.location.origin && u.pathname === "/share-target") {
    // 웹 공유 대상: 공유된 사진·영상을 보관하고 앱을 열면 올리기 창이 이어받는다 (파일은 서버로 보내지 않는다).
    e.respondWith((async () => {
      try {
        const fd = await r.formData(), files = fd.getAll("media").filter((f) => f && f.name);
        const c = await caches.open(SHARE);
        await Promise.all((await c.keys()).map((k) => c.delete(k)));
        await Promise.all(files.map((f, i) => c.put("/__share/" + i, new Response(f, { headers: { "x-name": encodeURIComponent(f.name), "content-type": f.type || "application/octet-stream" } }))));
      } catch (err) {}
      return Response.redirect("/?share=1", 303);
    })());
    return;
  }
  const im = r.method === "GET" && u.origin === self.location.origin ? IMG_RE.exec(u.pathname) : null;
  if (im && u.pathname.startsWith("/api/albums/")) {
    // 공유 앨범 미디어는 권한 철회가 즉시 반영되어야 한다. 앨범 경로는 영구 썸네일 캐시에 넣지 않는다.
    e.respondWith(fetch(r));
    return;
  }
  if (im) {
    // 일반 사진 썸네일만 캐시한다. 앨범 URL은 위에서 별도 처리해 권한 우회 캐시를 막는다.
    e.respondWith(caches.open(im[2] === "mid" ? MIDC : THUMBS).then(async (c) => {
      const key = new Request(u.origin + "/api/assets/" + im[1] + "/" + im[2] + u.search);
      const hit = await c.match(key, { ignoreVary: true });
      if (hit) return hit;
      const res = await fetch(r);
      if (res.status === 200) {
        c.put(key, res.clone()).catch(() => {});
        if (im[2] === "mid") { if (Math.random() < 0.05) trimMid(c); } else { putsSince++; trim(c); }
      }
      return res;
    }).catch(() => fetch(r)));
    return;
  }
  if (r.method !== "GET" || u.origin !== self.location.origin || u.pathname.startsWith("/api/") || u.pathname.startsWith("/s/") || u.pathname === "/healthz") return;
  if (u.pathname === "/reset.html" || u.pathname === "/reset.js") return;
  if (r.mode === "navigate") {
    // 0.63.0: 서버가 3초 안에 답하지 않으면(느린 데이터망·NAS 깨우는 중) 보관해 둔 껍데기로 먼저 연다. 예전에는 서버를 끝까지 기다렸다.
    const net = (async () => {
      const pre = e.preloadResponse ? await e.preloadResponse : null;
      const res = pre || (await fetch(r));
      if (res.ok && !res.redirected && (u.pathname === "/" || !u.pathname.includes("."))) { const c = res.clone(); caches.open(CACHE).then((x) => x.put("/", c)); }
      return res;
    })();
    net.catch(() => {});
    const fb = () => caches.match("/").then((m) => m || net);
    e.respondWith(Promise.race([net, new Promise((res) => setTimeout(() => res(null), 3000))]).then((res) => res || fb()).catch(() => fb()).then((res) => res || Response.error()));
  } else if (u.pathname === "/grid-anchor.js" || u.pathname.startsWith("/assets/") || u.pathname.startsWith("/icons/") || u.pathname.startsWith("/fonts/") || u.pathname.startsWith("/maps/") || u.pathname.startsWith("/vendor/")) {
    e.respondWith(caches.match(r).then((m) => m || fetch(r).then((res) => { if (res.ok) { const c = res.clone(); caches.open(CACHE).then((x) => x.put(r, c)); } return res; })));
  }
});

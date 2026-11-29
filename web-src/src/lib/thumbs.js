// 썸네일 묶음 받기: 같은 프레임에 화면에 들어온 칸들을 모아 /api/thumbs 한 번으로 받고,
// 받은 것을 서비스 워커의 썸네일 저장소(gallery-thumbs)에 그 칸의 주소로 넣는다.
// 그러면 <img src> 는 예전 주소 그대로 쓰고, 서비스 워커가 기기 저장소에서 바로 꺼내 준다.
// 서비스 워커가 없거나 실패하면 예전처럼 칸마다 받는다.
const STORE = "gallery-thumbs";
const CHUNK = 60;
const MAX_THUMBS = 60000;
// 실제 NAS(tailscale, HTTP/2)에서 재 보니 묶음 248ms, 한 장씩 212ms: 한 장씩이 이미 한꺼번에 나가므로 묶음은 끈다 (0.53.1)
export const BATCH = false;

let storeP = null;
const pending = new Map(); // url -> { id, size, n: 기다리는 칸 수, done: [resolve], batch }
let queued = [];
let raf = 0;
let puts = 0;

const usable = () =>
  typeof caches !== "undefined" && !!(navigator.serviceWorker && navigator.serviceWorker.controller);

function store() {
  return storeP || (storeP = caches.open(STORE).catch(() => null));
}

const keyOf = (url) => new Request(location.origin + url);

function settle(url, ok) {
  const p = pending.get(url);
  if (!p) return;
  pending.delete(url);
  p.done.forEach((f) => f(ok));
}

async function trim(c) {
  try {
    const ks = await c.keys();
    if (ks.length > MAX_THUMBS) await Promise.all(ks.slice(0, ks.length - MAX_THUMBS + 1000).map((k) => c.delete(k)));
  } catch { /* 의도: 캐시 저장소를 못 쓰면 네트워크로 받는다 */ }
}

async function run(size, urls) {
  const c = await store();
  if (!c) return urls.forEach((u) => settle(u, false));
  // 이미 기기에 있는 것은 받지 않는다
  const miss = [];
  await Promise.all(
    urls.map(async (u) => {
      let hit = null;
      try {
        hit = await c.match(keyOf(u), { ignoreVary: true });
      } catch { /* 의도: 캐시 저장소를 못 쓰면 네트워크로 받는다 */ }
      hit ? settle(u, true) : miss.push(u);
    }),
  );
  for (let i = 0; i < miss.length; i += CHUNK) fetchChunk(c, size, miss.slice(i, i + CHUNK));
}

async function fetchChunk(c, size, urls) {
  const live = urls.filter((u) => pending.has(u));
  if (!live.length) return;
  const byId = new Map();
  for (const u of live) byId.set(pending.get(u).id, u);
  const ac = new AbortController();
  const batch = { ac, left: new Set(live) };
  for (const u of live) pending.get(u).batch = batch;
  try {
    const r = await fetch(`/api/thumbs?size=${size}&ids=${[...byId.keys()].join(",")}`, {
      credentials: "same-origin",
      signal: ac.signal,
      priority: "high",
    });
    if (!r.ok || !r.body) throw new Error(String(r.status));
    const rd = r.body.getReader();
    let buf = new Uint8Array(0);
    for (;;) {
      const { done, value } = await rd.read();
      if (done) break;
      const nb = new Uint8Array(buf.length + value.length);
      nb.set(buf);
      nb.set(value, buf.length);
      buf = nb;
      let o = 0;
      while (buf.length - o >= 22) {
        const len = ((buf[o + 18] << 24) | (buf[o + 19] << 16) | (buf[o + 20] << 8) | buf[o + 21]) >>> 0;
        if (buf.length - o < 22 + len) break;
        const id = uuidOf(buf.subarray(o, o + 16));
        const st = buf[o + 16],
          webp = buf[o + 17] === 1;
        const data = buf.slice(o + 22, o + 22 + len);
        o += 22 + len;
        const u = byId.get(id);
        if (!u) continue;
        batch.left.delete(u);
        if (st !== 0) {
          settle(u, false);
          continue;
        }
        const type = webp ? "image/webp" : "image/jpeg";
        settle(u, URL.createObjectURL(new Blob([data], { type })));
        c.put(keyOf(u), new Response(data, { headers: { "content-type": type, "cache-control": "private, max-age=2592000, immutable" } })).catch(() => { /* 의도: 캐시 저장소에 못 써도 네트워크로 받는다 */ });
        if (++puts % 3000 === 0) trim(c);
      }
      if (o) buf = buf.slice(o);
    }
  } catch { /* 의도: 브라우저가 그 기능을 지원하지 않거나 허용하지 않으면 건너뜀 */ }
  // 못 받은 칸은 예전 방식으로
  for (const u of batch.left) settle(u, false);
}

function uuidOf(b) {
  let h = "";
  for (let i = 0; i < 16; i++) h += b[i].toString(16).padStart(2, "0");
  return `${h.slice(0, 8)}-${h.slice(8, 12)}-${h.slice(12, 16)}-${h.slice(16, 20)}-${h.slice(20)}`;
}

function flush() {
  raf = 0;
  const q = queued;
  queued = [];
  const bySize = new Map();
  for (const u of q) {
    const p = pending.get(u);
    if (!p || p.batch) continue;
    (bySize.get(p.size) || bySize.set(p.size, []).get(p.size)).push(u);
  }
  for (const [size, urls] of bySize) run(size, urls);
}

/**
 * 칸 하나가 썸네일을 원한다. 돌려주는 p 는 <img> 에 넣을 주소가 정해지면 끝난다:
 * 문자열 = 방금 받은 사진(blob 주소, 다 쓰면 URL.revokeObjectURL), true = 기기 저장소에 있음, false = 예전처럼 칸마다 받기.
 * cancel() 은 칸이 사라질 때: 묶음의 칸이 모두 사라지면 그 요청을 끊는다 (멀리 뛰었을 때 이전 화면 받기를 멈춤).
 */
export function thumbWant(url, id, size) {
  if (!BATCH || !usable() || !url.startsWith("/api/assets/")) return { p: Promise.resolve(false), cancel() {} };
  let f;
  const p = new Promise((r) => (f = r));
  let e = pending.get(url);
  if (!e) {
    e = { id, size, n: 0, done: [], batch: null };
    pending.set(url, e);
    queued.push(url);
    raf || ((raf = 1), queueMicrotask(flush));
  }
  e.n++;
  e.done.push(f);
  let gone = false;
  return {
    p,
    cancel() {
      if (gone) return;
      gone = true;
      const x = pending.get(url);
      if (!x) return;
      x.done = x.done.filter((g) => g !== f);
      if (--x.n > 0) return;
      pending.delete(url);
      const b = x.batch;
      if (b) {
        b.left.delete(url);
        if (!b.left.size) b.ac.abort();
      }
    },
  };
}

import { noted } from "./safe.js";
import { MX } from "./map-core.js";
import { apiFetch, HttpError } from "./net.js";
import { gxEp, gxReg } from "./registry.js";

export let mxSc = "all";

export function mxSetScope(v) {
  v = v === "personal" || v === "shared" || (typeof v === "string" && v.indexOf("keys:") === 0) ? v : "all";
  if (v !== mxSc) {
    mxSc = v;
    mxMem.list = null;
    mxMem.cellsData = null;
  }
}

export class MxDataClient {
  constructor(path, scope) {
    this.path = path;
    this.scope = scope;
    this.cache = new Map();
    this.cur = null;
    this.seq = 0;
    this.st = {
      req: 0,
      aborted: 0,
      stale: 0,
      dedup: 0,
      cache: 0,
      ms: [],
      bytes: 0,
    };
  }
  key(q, sc2) {
    return (
      this.scope +
      "|" +
      (sc2 || mxSc) +
      "|" +
      Object.keys(q)
        .sort()
        .map((k) => k + "=" + q[k])
        .join("&")
    );
  }
  peek(q, sc2) {
    const k = this.key(q, sc2),
      h = this.cache.get(k);
    if (!h) return null;
    if (Date.now() - h.t > MX.cacheTtl) {
      this.cache.delete(k);
      return null;
    }
    this.cache.delete(k);
    this.cache.set(k, h);
    return h.d;
  }
  run(q, sc2) {
    const k = this.key(q, sc2),
      id = ++this.seq,
      hit = this.peek(q, sc2);
    if (hit) {
      this.st.cache++;
      return { id, k, p: Promise.resolve(hit), cached: true };
    }
    if (this.cur && this.cur.k === k) {
      this.st.dedup++;
      return { id, k, p: this.cur.p };
    }
    if (this.cur) {
      this.cur.c.abort();
      this.st.aborted++;
    }
    const c = new AbortController(),
      t0 = performance.now(),
      cur = { k, c, t0 };
    this.st.req++;
    const qq = { ...q },
      s = sc2 || mxSc;
    if (s !== "all") qq.scope = s;
    cur.p = fetch(this.path + "?" + new URLSearchParams(qq), {
      credentials: "same-origin",
      signal: c.signal,
    })
      .then(async (r) => {
        if (!r.ok) {
          const ra = Number(r.headers.get("retry-after"));
          throw new HttpError(r.status, Number.isFinite(ra) && ra > 0 ? ra : void 0);
        }
        const t = await r.text();
        this.st.bytes += t.length;
        return gxReg(JSON.parse(t));
      })
      .then((d) => {
        this.st.ms.push(performance.now() - t0);
        this.st.ms.length > 400 && this.st.ms.shift();
        this.cache.set(k, { t: Date.now(), d });
        this.cache.size > MX.cacheSize &&
          this.cache.delete(this.cache.keys().next().value);
        return d;
      })
      .finally(() => {
        this.cur === cur && (this.cur = null);
      });
    this.cur = cur;
    return { id, k, p: cur.p };
  }
  latest(id) {
    const ok = id === this.seq;
    ok || this.st.stale++;
    return ok;
  }
  age() {
    return this.cur ? performance.now() - this.cur.t0 : 0;
  }
  abort() {
    if (this.cur) {
      this.cur.c.abort();
      this.st.aborted++;
      this.cur = null;
    }
  }
  clear() {
    this.cache.clear();
  }
}

export class MxFeed {
  constructor(client, interval, build, apply, fail) {
    Object.assign(this, { client, interval, build, apply, fail });
    this.timer = 0;
    this.moving = false;
    this.trail = false;
    this.applied = "";
    this.lag = [];
    this.dead = false;
  }
  move() {
    this.moving = true;
    if (!this.timer) this.timer = setTimeout(() => this.tick(), this.interval);
  }
  tick() {
    this.timer = 0;
    if (!this.moving || this.dead) return;
    this.fire(false);
    this.timer = setTimeout(() => this.tick(), this.interval);
  }
  end() {
    this.moving = false;
    clearTimeout(this.timer);
    this.timer = 0;
    this.fire(true);
  }
  reset() {
    this.applied = "";
  }
  stop() {
    this.dead = true;
    clearTimeout(this.timer);
    this.client.abort();
  }
  fire(final, force) {
    if (this.dead) return;
    const r = this.build(final, force);
    if (!r) return;
    const k = this.client.key(r.q);
    if (k === this.applied && !force) return;
    const cur = this.client.cur;
    if (cur && cur.k === k) return;
    if (cur && !final && this.client.age() < MX.stuckMs) {
      this.trail = true;
      return;
    }
    this.trail = false;
    const t0 = performance.now(),
      { id, p } = this.client.run(r.q);
    p.then((d) => {
      if (this.dead || !this.client.latest(id)) return;
      this.applied = k;
      this.lag.push(performance.now() - t0);
      this.lag.length > 200 && this.lag.shift();
      this.apply(d, r);
    })
      .catch((e) => {
        if (this.dead || (e && e.name === "AbortError")) return;
        if (this.client.latest(id)) this.fail(e, r);
      })
      .finally(() => {
        if (this.trail && !this.dead && !this.moving) {
          this.trail = false;
          this.fire(true);
        }
      });
  }
}

export function mxQ(a, q) {
  if (!a.length) return 0;
  const s = [...a].sort((x, y) => x - y);
  return Math.round(s[Math.min(s.length - 1, Math.floor(q * s.length))]);
}

export const mxMem = {
  acct: null,
  photos: null,
  more: null,
  cells: null,
  world: null,
  view: null,
  sheet: 1,
  list: null,
  cellsData: null,
  tc: null,
};

export function mxScope(acct) {
  if (mxMem.acct !== acct) {
    Object.assign(mxMem, {
      acct,
      view: null,
      sheet: 1,
      list: null,
      cellsData: null,
      world: null,
      tc: null,
    });
    const sc2 = (acct || "") + ":" + gxEp();
    mxMem.photos = new MxDataClient("/api/map/photos", sc2);
    mxMem.more = new MxDataClient("/api/map/photos", sc2);
    mxMem.cells = new MxDataClient("/api/map/clusters", sc2);
    mxMem.world = new MxDataClient("/api/map/clusters", sc2);
    try {
      const s = JSON.parse(localStorage.getItem(MX.store) || "null");
      if (s && s.a === acct && s.view) {
        mxMem.view = s.view;
        mxMem.sheet = s.sheet ?? 1;
      }
    } catch { /* 의도: 저장소를 쓸 수 없는 환경(사생활 보호 모드 등)이면 건너뜀 */ }
    {
      const cd = mxPLoad().cd;
      if (cd && cd.cells && cd.sc === mxSc)
        mxMem.cellsData = { ...cd, persisted: true };
    }
  }
  return mxMem;
}

export function mxSave() {
  try {
    mxMem.view &&
      localStorage.setItem(
        MX.store,
        JSON.stringify({ a: mxMem.acct, view: mxMem.view, sheet: mxMem.sheet }),
      );
  } catch { /* 의도: 저장소를 쓸 수 없는 환경(사생활 보호 모드 등)이면 건너뜀 */ }
}

export function mxReset() {
  for (const k of ["photos", "more", "cells", "world"])
    mxMem[k] && mxMem[k].clear();
  Object.assign(mxMem, { list: null, cellsData: null });
  for (const k of Object.keys(mxTr)) delete mxTr[k];
  try {
    localStorage.removeItem(MX.store);
    localStorage.removeItem("gx.map");
  } catch { /* 의도: 저장소를 쓸 수 없는 환경(사생활 보호 모드 등)이면 건너뜀 */ }
}

export const mxTr = {};

export function mxPLoad() {
  try {
    const o = JSON.parse(localStorage.getItem("gx.mx2") || "{}") || {};
    return o.a === mxMem.acct ? o : {};
  } catch {
    return {};
  }
}

export function mxPSave(fn2) {
  try {
    const o = mxPLoad();
    o.a = mxMem.acct;
    fn2(o);
    localStorage.setItem("gx.mx2", JSON.stringify(o));
  } catch { /* 의도: 저장소를 쓸 수 없는 환경(사생활 보호 모드 등)이면 건너뜀 */ }
}

export function mxTimeCached(sc2) {
  const c = mxTr[sc2];
  if (c && c.d && c.d.count) return c.d;
  const old = (mxPLoad().tr || {})[sc2];
  return old && old.count ? old : null;
}

export function mxTimeRange(sc2) {
  const c = mxTr[sc2];
  if (c && c.d && c.d.count) {
    if (Date.now() - c.t >= 3e5 && !c.busy) {
      c.busy = true;
      apiFetch("/api/map/time-range" + (sc2 === "all" ? "" : "?scope=" + encodeURIComponent(sc2)))
        .then((d) => {
          if (d && !d.pending) {
            mxTr[sc2] = { t: Date.now(), d };
            mxPSave((o) => {
              (o.tr || (o.tr = {}))[sc2] = d;
            });
          }
        })
        .catch((e) => noted("지도 시간 범위 저장", e))
        .finally(() => {
          c.busy = false;
        });
    }
    return Promise.resolve(c.d);
  }
  const get = () =>
    apiFetch("/api/map/time-range" + (sc2 === "all" ? "" : "?scope=" + encodeURIComponent(sc2))).then(
      (d) => {
        if (d && !d.pending) {
          mxTr[sc2] = { t: Date.now(), d };
          mxPSave((o) => {
            (o.tr || (o.tr = {}))[sc2] = d;
          });
        }
        return d;
      },
    );
  if (!c) {
    const old = (mxPLoad().tr || {})[sc2];
    if (old && old.count) {
      mxTr[sc2] = { t: 0, d: old };
      get().catch(() => { /* 의도: 미리 받기 실패는 다음 기회에 다시 한다 */ });
      return Promise.resolve(old);
    }
  }
  return get();
}

export let mxCsT = 0;

export function mxCellsSave(cd) {
  clearTimeout(mxCsT);
  mxCsT = setTimeout(() => {
    if (cd.cells.length > 2500) return;
    mxPSave((o) => {
      o.cd = { sc: mxSc, cells: cd.cells, lv: cd.lv, bx: cd.bx };
    });
  }, 1500);
}

export let mxWarmed = "";

export async function mxWarm(acct, sc) {
  if (mxWarmed === acct) return;
  mxWarmed = acct;
  const mem = mxScope(acct);
  // 0.81.0: 지금 보는 범위만 미리 받는다 (범위 고르기가 설정으로 옮겨 자주 바뀌지 않는다)
  for (const sc2 of [sc || "all"]) {
    try {
      await mxTimeRange(sc2);
    } catch (e) { noted("지도 시간 범위 미리 받기", e); }
    if (mem.world.cur) continue;
    try {
      await mem.world.run(
        { west: -180, south: -85, east: 180, north: 85, zoom: 3, limit: 4e3 },
        sc2,
      ).p;
    } catch (e) { noted("지도 세계 보기 미리 받기", e); }
  }
}

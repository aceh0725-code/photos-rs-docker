import { noted } from "./safe.js";
import { gxEp, gxVer } from "./registry.js";
import { apiFetch } from "./net.js";

export const fxMem = {
  stack: [],
  scroll: new Map(),
  cache: new Map(),
  stats: new Map(),
  names: new Map(),
  pf: new Set(),
  q: "",
  prefs: null,
  acct: null,
  jump: false,
};

export const FX_PREFS = {
  fsort: "name",
  forder: "asc",
  sort: "name",
  order: "asc",
  kind: "all",
  // 0.88.9 (앱 0.21.22): 사진 범위. "1" 이면 하위 폴더의 사진까지 (서버가 can_deep 을 줄 때만 고를 수 있다)
  deep: "0",
  view: "grid",
  fc: 0,
  fg: 0,
};

// 0.72.0: 카드(폴더·앨범) 격자도 타임라인과 같은 단계·같은 간격(2px)·각 없는 칸
export const FX_GC = [3, 4, 5, 7],
  FX_CC = FX_GC;

export function fxPrefsLoad() {
  if (fxMem.prefs) return fxMem.prefs;
  let p = {};
  try {
    p = JSON.parse(localStorage.getItem("gx.fv") || "{}") || {};
  } catch {
    p = {};
  }
  const ok = (k, v) =>
    (
      ({
        fsort: [
          "name",
          "direct_size",
          "total_size",
          "direct_count",
          "total_count",
          "mtime",
        ],
        sort: ["name", "taken", "size", "mtime", "type"],
        kind: ["all", "folder", "photo", "video"],
        deep: ["0", "1"],
        view: ["grid", "list"],
        forder: ["asc", "desc"],
        order: ["asc", "desc"],
        fc: FX_CC,
        fg: FX_GC,
      })[k] || []
    ).includes(v);
  fxMem.prefs = { ...FX_PREFS };
  for (const k of Object.keys(FX_PREFS)) if (ok(k, p[k])) fxMem.prefs[k] = p[k];
  return fxMem.prefs;
}

export function fxPrefsSave(p) {
  fxMem.prefs = p;
  try {
    localStorage.setItem("gx.fv", JSON.stringify(p));
  } catch { /* 의도: 저장소를 쓸 수 없는 환경(사생활 보호 모드 등)이면 건너뜀 */ }
}

export function fxBytes(n) {
  if (n == null) return "";
  if (n < 1024) return n + "B";
  const u = ["KB", "MB", "GB", "TB"];
  let i = -1,
    v = n;
  do {
    v /= 1024;
    i++;
  } while (v >= 1024 && i < 3);
  return (
    (v >= 100
      ? Math.round(v)
      : v >= 10
        ? v.toFixed(1)
        : v.toFixed(2).replace(/0$/, "")) + u[i]
  );
}

export const fxN = (n) => (n || 0).toLocaleString("ko-KR");

export function fxDate(iso, tz) {
  if (!iso) return "";
  try {
    return new Intl.DateTimeFormat("ko-KR", {
      timeZone: tz,
      year: "numeric",
      month: "numeric",
      day: "numeric",
    }).format(new Date(iso));
  } catch {
    return "";
  }
}

export function fxCount(s) {
  const p = [];
  if (s.photos) p.push("사진 " + fxN(s.photos));
  if (s.videos) p.push("동영상 " + fxN(s.videos));
  return p.length ? p.join(" \xB7 ") : "미디어 없음";
}

export function fxReg(items, covers) {
  try {
    for (const t of items || []) t.ver && gxVer.set(t.id, t.ver);
    for (const c of covers || []) c && c.ver && gxVer.set(c.id, c.ver);
  } catch { /* 의도: 버전 표시를 못 채워도 목록은 그대로 */ }
}

export const FX_FSORT = [
  ["name", "이름"],
  ["direct_size", "직접 용량"],
  ["total_size", "전체 용량"],
  ["direct_count", "직접 개수"],
  ["total_count", "전체 개수"],
  ["mtime", "수정 시각"],
];

export const FX_SORT = [
  ["name", "파일명"],
  ["taken", "촬영 시각"],
  ["size", "크기"],
  ["mtime", "수정 시각"],
  ["type", "유형"],
];

export const FX_KIND = [
  ["all", "전체"],
  ["folder", "폴더만"],
  ["photo", "사진만"],
  ["video", "동영상만"],
];

/* 0.80.5 (사용자 요청): 사진 폴더 맨 위 이름·설명·아이콘을 폴더 탭과 올릴 폴더 고르기에서 똑같이. 시놀로지 폴더(homes, photo)는 같은 DB 아이콘 */
const FX_DB = "M4 5h16v6H4z M4 13h16v6H4z M8 8h.01 M8 16h.01";
export const FX_PLACE = {
  nas: { icon: FX_DB, sub: "시놀로지의 내 개인 폴더" },
  shared: { icon: FX_DB, sub: "시놀로지의 공유 폴더" },
  app: { icon: "M7 2h10a2 2 0 0 1 2 2v16a2 2 0 0 1-2 2H7a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2z M11 18h2", sub: "현재 앱의 개인 폴더" },
};
export function fxPlace(sec) { return FX_PLACE[sec && sec.place] || FX_PLACE[sec && sec.kind === "shared" ? "shared" : "nas"]; }
export const FX_ICON = {
  pin: "M12 2a7 7 0 0 0-7 7c0 5 7 13 7 13s7-8 7-13a7 7 0 0 0-7-7z M12 6.5a2.5 2.5 0 1 1 0 5 2.5 2.5 0 0 1 0-5z",
  folder:
    "M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z",
  up: "M15 18l-6-6 6-6",
  search: "M11 4a7 7 0 1 0 0 14 7 7 0 1 0 0-14z M21 21l-4.3-4.3",
  sort: "M7 4v16M7 20l-3-3M7 20l3-3M17 20V4M17 4l-3 3M17 4l3 3",
  grid: "M4 4h6v6H4z M14 4h6v6h-6z M4 14h6v6H4z M14 14h6v6h-6z",
  list: "M4 6h16M4 12h16M4 18h16",
  info: "M12 3a9 9 0 1 0 0 18 9 9 0 1 0 0-18z M12 11v5 M12 8h.01",
  more: "M12 4.6a.9.9 0 1 0 0 1.8.9.9 0 0 0 0-1.8z M12 11.1a.9.9 0 1 0 0 1.8.9.9 0 0 0 0-1.8z M12 17.6a.9.9 0 1 0 0 1.8.9.9 0 0 0 0-1.8z",
  tune: "M4 7h9M17 7h3M15 5v4M4 17h3M11 17h9M9 15v4M4 12h14",
  x: "M6 6l12 12M18 6L6 18",
  play: "M8 5v14l11-7z",
  chev: "M9 6l6 6-6 6",
};

export const fxKey = (scope, p) =>
  `${scope || ""}|${p.fsort}|${p.forder}|${p.sort}|${p.order}|${p.kind}|${p.deep}`;

export const fxNear = (steps, v) =>
  steps.reduce((a, c) => (Math.abs(c - v) < Math.abs(a - v) ? c : a), steps[0]);

export const fxAutoG = (W) => fxNear(FX_GC, Math.max(3, Math.floor(W / 128)));

export const fxAutoC = (W) => fxNear(FX_CC, Math.max(3, Math.floor(W / 128)));

export function fxUrl(prefs, scope, fid, cursor) {
  const p = new URLSearchParams();
  if (fid == null) {
    if (scope && scope !== "all") p.set("scope", scope);
    return "/api/folders?" + p;
  }
  p.set("limit", "100");
  p.set("sort", prefs.sort);
  p.set("order", prefs.order);
  p.set("fsort", prefs.fsort);
  p.set("forder", prefs.forder);
  if (prefs.kind === "photo" || prefs.kind === "video")
    p.set("kind", prefs.kind);
  if (prefs.kind === "folder") p.set("show", "folders");
  else if (prefs.deep === "1") p.set("deep", "1");
  if (cursor) p.set("cursor", cursor);
  return `/api/folders/${fid}/contents?` + p;
}

export function fxMake(fid, key, r) {
  fxReg(r.files && r.files.items);
  for (const f of r.folders || []) fxMem.names.set(f.id, f.name);
  for (const s of r.sections || [])
    for (const f of s.folders) fxMem.names.set(f.id, f.name);
  return {
    fid,
    key,
    at: Date.now(),
    folder: r.folder,
    crumbs: r.breadcrumbs || [],
    folders: r.folders || [],
    sections: r.sections || null,
    items: (r.files && r.files.items) || [],
    next: r.files ? r.files.next_cursor : null,
    canRead: !!(r.files && r.files.can_read),
    complete: r.complete !== false,
    statsAt: r.stats_updated_at,
  };
}

export function fxPut(nd) {
  if (nd.complete) {
    fxMem.cache.delete(nd.key);
    fxMem.cache.set(nd.key, nd);
    fxPersist();
  }
  while (fxMem.cache.size > 80)
    fxMem.cache.delete(fxMem.cache.keys().next().value);
}

export const FX_STORE = "gx.fx1";

export let fxSaveT = 0;

export function fxPersist() {
  clearTimeout(fxSaveT);
  fxSaveT = setTimeout(() => {
    try {
      if (!fxMem.acct) return;
      const c = [...fxMem.cache].slice(-24),
        st = [...fxMem.stats]
          .filter(([, r]) => (r.v ? r.v.complete : r.hidden))
          .slice(-500);
      let s = JSON.stringify({ a: fxMem.acct, ep: gxEp(), c, st });
      if (s.length > 15e5)
        s = JSON.stringify({ a: fxMem.acct, ep: gxEp(), c: c.slice(-8), st });
      localStorage.setItem(FX_STORE, s);
    } catch { /* 의도: 저장소를 쓸 수 없는 환경(사생활 보호 모드 등)이면 건너뜀 */ }
  }, 4e3);
}

export function fxRestore(acct) {
  if (!acct || fxMem.acct === acct) return;
  if (fxMem.acct) {
    fxMem.cache.clear();
    fxMem.stats.clear();
    fxMem.names.clear();
  }
  fxMem.acct = acct;
  try {
    const s = JSON.parse(localStorage.getItem(FX_STORE) || "null");
    if (!s) return;
    if (s.a !== acct || s.ep !== gxEp()) {
      localStorage.removeItem(FX_STORE);
      return;
    }
    for (const [id, r] of s.st || []) {
      if (!fxMem.stats.has(id)) fxMem.stats.set(id, r);
      r.v &&
        r.v.cover &&
        r.v.cover.ver &&
        gxVer.set(r.v.cover.id, r.v.cover.ver);
    }
    for (const [k, nd] of s.c || []) {
      if (fxMem.cache.has(k)) continue;
      fxReg(nd.items);
      for (const f of nd.folders || []) fxMem.names.set(f.id, f.name);
      for (const sc2 of nd.sections || [])
        for (const f of sc2.folders) fxMem.names.set(f.id, f.name);
      fxMem.cache.set(k, nd);
    }
  } catch { /* 의도: 저장소를 쓸 수 없는 환경(사생활 보호 모드 등)이면 건너뜀 */ }
}

export function fxStatIds(nd) {
  const ids = [];
  if (nd.fid != null) ids.push(nd.fid);
  if (nd.sections)
    for (const s of nd.sections) {
      ids.push(s.id);
      for (const f of s.folders) ids.push(f.id);
    }
  for (const f of nd.folders || []) ids.push(f.id);
  return ids;
}

export let fxSq = Promise.resolve();

export function fxQ(fn2) {
  const p = fxSq.then(fn2);
  fxSq = p.catch(() => { /* 의도: 앞 작업이 실패해도 대기열의 다음 작업은 이어서 한다 */ });
  return p;
}

export function fxFetchStats(ids, tries, notify) {
  const now = Date.now(),
    want = ids.filter((i) => {
      const r = fxMem.stats.get(i);
      return !(r && now - r.at < 12e4 && (r.hidden || (r.v && r.v.complete)));
    });
  for (let i = 0; i < want.length; i += 20) {
    const part = want.slice(i, i + 20);
    fxQ(() => apiFetch("/api/folders/stats?ids=" + part.join(",")))
      .then((r) => {
        let again = false;
        for (const id of part) {
          const v = r.stats[String(id)];
          if (v) {
            fxMem.stats.set(id, { v, at: Date.now() });
            v.cover && v.cover.ver && gxVer.set(v.cover.id, v.cover.ver);
            if (!v.complete) again = true;
          } else fxMem.stats.set(id, { hidden: true, at: Date.now() });
        }
        if (fxMem.stats.size > 2e3)
          fxMem.stats.delete(fxMem.stats.keys().next().value);
        fxPersist();
        notify && notify();
        if (again && (tries || 0) < 5)
          setTimeout(() => fxFetchStats(part, (tries || 0) + 1, notify), 3e3);
      })
      .catch(() => {
        if ((tries || 0) < 2)
          setTimeout(() => fxFetchStats(part, (tries || 0) + 1, notify), 2500);
      });
  }
}

export function fxWarm(scope) {
  const prefs = fxPrefsLoad(),
    key = "root|" + fxKey(scope, prefs),
    hit = fxMem.cache.get(key);
  if ((hit && Date.now() - hit.at < 6e4) || fxMem.pf.has(key)) return;
  fxMem.pf.add(key);
  apiFetch(fxUrl(prefs, scope, null))
    .then((r) => {
      const nd = fxMake(null, key, r);
      fxPut(nd);
      fxFetchStats(fxStatIds(nd));
    })
    .catch((e) => noted("폴더 처음 목록 불러오기", e))
    .then(() => fxMem.pf.delete(key));
}

import { sh } from "./shared.js";
import { noted } from "./safe.js";
import { HttpError, csrfToken, scoped } from "./net.js";
import { gxAlbOf, gxEp, gxReg, gxVer } from "./registry.js";
import { gxScrubIndex, gxScrubMonth } from "./scrub.js";

export const axMem = { sel: null, list: null, det: new Map(), acct: null, pf: false };

export const axNT = { n: 0 };

if (typeof document !== "undefined" && !sh.axNT) {
  sh.axNT = 1;
  ["touchstart", "touchend", "touchcancel"].forEach((t) =>
    document.addEventListener(
      t,
      (e) => {
        axNT.n = e.touches.length;
      },
      { capture: true, passive: true },
    ),
  );
}

export const AX_ICON = {
  link: "M10 13a5 5 0 0 0 7.5.5l3-3a5 5 0 0 0-7-7l-1.7 1.7M14 11a5 5 0 0 0-7.5-.5l-3 3a5 5 0 0 0 7 7l1.7-1.7",
  plus: "M12 5v14M5 12h14",
  more: "M5 12h.01M12 12h.01M19 12h.01",
  users:
    "M9 11a3.5 3.5 0 1 0 0-7 3.5 3.5 0 0 0 0 7zM2 20a7 7 0 0 1 14 0M16 4.2a3.5 3.5 0 0 1 0 6.6M18 14.5a7 7 0 0 1 4 5.5",
  check: "M5 12l5 5 9-10",
  back: "M19 12H5M12 19l-7-7 7-7",
  folder:
    "M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z",
  x: "M6 6l12 12M18 6L6 18",
  album:
    "M8 3h11a2 2 0 0 1 2 2v11a2 2 0 0 1-2 2H8a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2z M3 7v12a2 2 0 0 0 2 2h12",
};

export const AX_ROLE = {
  owner: "소유자",
  editor: "편집자",
  viewer: "보기만",
};

export async function axApi(url, method, body) {
  const hd = {};
  if (body) hd["content-type"] = "application/json";
  if (method && method !== "GET" && csrfToken) hd["X-CSRF-Token"] = csrfToken;
  const r = await fetch(scoped(url), {
    method: method || "GET",
    headers: hd,
    credentials: "same-origin",
    body: body ? JSON.stringify(body) : void 0,
  });
  let j = null;
  if (r.status !== 204) {
    try {
      j = await r.json();
    } catch { /* 의도: 응답이 JSON 이 아니면 빈 값 */ }
  }
  if (!r.ok) {
    const e = new HttpError(r.status);
    e.body = j;
    throw e;
  }
  if (j) gxReg(j);
  return j;
}

export const AX_STORE = "gx.ax1";

export let axSaveT = 0;

export function axPersist() {
  clearTimeout(axSaveT);
  axSaveT = setTimeout(() => {
    try {
      if (!axMem.acct || !axMem.list) return;
      const det = [...axMem.det]
        .slice(-8)
        .map(([k, v]) => [
          k,
          { d: v.d, items: v.items, next: v.next, total: v.total, at: v.at },
        ]);
      localStorage.setItem(
        AX_STORE,
        JSON.stringify({ a: axMem.acct, ep: gxEp(), list: axMem.list, det }),
      );
    } catch { /* 의도: 저장소를 쓸 수 없는 환경(사생활 보호 모드 등)이면 건너뜀 */ }
  }, 3e3);
}

export function axRestore() {
  const acct = sh.gxA;
  if (!acct || axMem.acct === acct) return;
  if (axMem.acct) {
    axMem.list = null;
    axMem.det.clear();
  }
  axMem.acct = acct;
  try {
    const s = JSON.parse(localStorage.getItem(AX_STORE) || "null");
    if (!s) return;
    if (s.a !== acct || s.ep !== gxEp()) {
      localStorage.removeItem(AX_STORE);
      return;
    }
    if (!axMem.list) axMem.list = s.list;
    for (const [k, v] of s.det || []) axMem.det.has(k) || axMem.det.set(k, v);
    for (const a of (s.list && s.list.albums) || [])
      a.cover && a.cover.ver && gxVer.set(a.cover.id, a.cover.ver);
  } catch { /* 의도: 저장소를 쓸 수 없는 환경(사생활 보호 모드 등)이면 건너뜀 */ }
}

export function axWarm() {
  axRestore();
  if (axMem.pf) return;
  axMem.pf = true;
  axApi("/api/albums")
    .then(async (r) => {
      axMem.list = r;
      axPersist();
      r.albums.forEach(
        (a) => a.cover && a.cover.ver && gxVer.set(a.cover.id, a.cover.ver),
      );
      for (const a of r.albums.slice(0, 8)) {
        const c = axMem.det.get(a.id);
        if (c && Date.now() - c.at < 6e4) continue;
        try {
          const [d, it] = await Promise.all([
            axApi(`/api/albums/${a.id}`),
            axApi(`/api/albums/${a.id}/items?limit=120`),
          ]);
          if (it.complete)
            axMem.det.set(a.id, {
              d,
              items: it.items,
              next: it.next_cursor,
              total: it.total,
              at: Date.now(),
            });
        } catch (e) { noted("앨범 미리 받기", e); }
      }
      axPersist();
    })
    .catch((e) => noted("앨범 미리 받기 마무리", e))
    .then(() => {
      axMem.pf = false;
    });
}

export function axReg(items, aid) {
  for (const it of items || []) {
    it.ver && gxVer.set(it.id, it.ver);
    gxAlbOf.set(it.id, aid);
  }
}

export function axUnreg(items) {
  for (const it of items || []) gxAlbOf.delete(it.id);
}

export const axN = (n) => (n || 0).toLocaleString("ko-KR");

export function axErr(e) {
  const s = e && e.status;
  return s === 403
    ? "권한이 없어요"
    : s === 404
      ? "찾을 수 없어요. 삭제되었거나 볼 수 있는 권한이 없어요"
      : s === 409
        ? "지금은 할 수 없어요 (한도 초과 또는 상태가 바뀜)"
        : s === 401
          ? "로그인이 만료되었어요"
          : `불러오지 못했어요 (${s ? "서버 오류 " + s : "연결 끊김"}). 서버가 바쁠 때 생길 수 있어요. 다시 시도해 주세요`;
}

export const axBk = { e: null, t: 0, r: null };

export function axScrubLabel(bodyR, itemsR, tz) {
  return () => {
    const el = bodyR.current,
      g = el && el.querySelectorAll(".fx-files>*"),
      it = itemsR.current;
    if (!g || !it || !it.length) return "";
    const ix = gxScrubIndex(g, el.getBoundingClientRect().top + 4);
    const f = it[Math.max(0, Math.min(ix, it.length - 1))];
    return gxScrubMonth(f && f.taken_at, tz);
  };
}

// 0.59.0: 가상 스크롤 사진 격자(즐겨찾기·최근추가·태그·기록 사진)의 일자 스크롤 글자: 맨 위에 보이는 칸의 달
export function gxGridScrubLabel(scRef, itemsRef, tz) {
  return () => {
    const el = scRef.current,
      it = itemsRef.current;
    if (!el || !it || !it.length) return "";
    const top = el.getBoundingClientRect().top + 4;
    let id = null,
      bt = 1e9;
    el.querySelectorAll("[data-gxid]").forEach((n) => {
      const r = n.getBoundingClientRect();
      if (r.bottom > top && r.top < bt - 1) {
        bt = r.top;
        id = n.getAttribute("data-gxid");
      }
    });
    const f = id == null ? null : it.find((x) => String(x.id) === id);
    return gxScrubMonth(f && f.taken_at, tz);
  };
}

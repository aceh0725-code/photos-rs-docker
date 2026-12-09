import { sh } from "./shared.js";
import { axApi } from "./albums.js";
import { thumbUrl } from "./media.js";

export const rcMem = { seed: Math.random(), cards: null, key: "", at: 0 };

export const RC_MSG = [
  "가장 추웠던 순간을 찾는 중…",
  "가장 높이 올라간 곳을 찾는 중…",
  "가장 바빴던 하루를 세는 중…",
  "멀리 다녀온 길을 이어 보는 중…",
  "오래된 사진을 털어 내는 중…",
  "기록을 섞는 중…",
  "가장 더웠던 날을 불러오는 중…",
  "새벽의 사진을 깨우는 중…",
];

export const RC_ANI = [
  "rc-pop",
  "rc-up",
  "rc-left",
  "rc-right",
  "rc-tilt",
  "rc-zoom",
  "rc-drop",
];

export function rcRng(seed) {
  let a = Math.floor(seed * 4294967296) >>> 0;
  return () => {
    a = (a + 1831565813) >>> 0;
    let t = a;
    t = Math.imul(t ^ (t >>> 15), t | 1);
    t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

export function rcLoad(scope) {
  try {
    const s = JSON.parse(localStorage.getItem("gx.rc." + scope) || "null");
    return s && s.cards ? s : null;
  } catch {
    return null;
  }
}

export function rcSave(scope, r) {
  try {
    localStorage.setItem(
      "gx.rc." + scope,
      JSON.stringify({
        cards: r.cards,
        summary: r.summary,
        note: r.note,
        at: Date.now(),
      }),
    );
  } catch { /* 의도: 저장소를 쓸 수 없는 환경(사생활 보호 모드 등)이면 건너뜀 */ }
}

export const rcScope = (s) => (s === "shared" || s === "personal" || (typeof s === "string" && s.indexOf("keys:") === 0) ? s : "all");

export function rcPlan(cards, seed) {
  const R = rcRng(seed),
    a = cards.slice();
  for (let i = a.length - 1; i > 0; i--) {
    const j = Math.floor(R() * (i + 1));
    const t = a[i];
    a[i] = a[j];
    a[j] = t;
  }
  // "N년 전 오늘" 카드는 해마다 따로 있다 (0.71.0). 가까운 해부터 이어서 맨 앞쪽에 둔다
  const isToday = (c) => typeof c.kind === "string" && (c.kind === "today" || c.kind.startsWith("today-"));
  const tds = a.filter(isToday).sort((x, y) => (x.v || 0) - (y.v || 0));
  if (tds.length) {
    const rest = a.filter((c) => !isToday(c));
    a.length = 0;
    a.push(...rest);
    a.splice(Math.floor(R() * 2), 0, ...tds);
  }
  // 0.57.2 (사용자 요청): 맨 위에는 화면을 크게 차지하는 히어로 카드. 표지 사진이 있는 카드 중 맨 앞(오늘 카드가 앞이면 그것)을 쓴다
  const hi = a.findIndex((c) => !!c.cover);
  if (hi > 0) {
    const [t] = a.splice(hi, 1);
    a.unshift(t);
  }
  let wide = 0;
  return a.map((c, i) => {
    const r = R();
    let v = r < 0.22 && wide < 4 ? "w" : r < 0.5 ? "t" : "n";
    if (i === 0 && hi >= 0) v = "h";
    else if (v === "w") wide++;
    return {
      c,
      v,
      ani: RC_ANI[Math.floor(R() * RC_ANI.length)],
      d: Math.floor(R() * 90),
    };
  });
}

// ---- 0.82.0 발견 탭 홈 요약 (즐겨찾기·최근추가·태그·종류별·연도별·장소) 받기와 미리 받기 ----
// 지난번 요약을 기기에 기억해 두었다가 들어오자마자 보여 주고, 뒤에서 새로 고친다 (0.63.0 부터의 방식).
// 첫 목록이 뜬 뒤 쉬는 시간에 한 번 미리 받아 두면(dxWarm), 발견 탭을 처음 열 때도 기다리지 않는다.
const SUMK = "gx.dsum.";
export function dsumLoad(k) {
  try {
    const v = JSON.parse(localStorage.getItem(SUMK + k) || "null");
    return v && typeof v === "object" ? v : null;
  } catch {
    return null;
  }
}
function dsumSave(k, v) {
  try {
    localStorage.setItem(SUMK + k, JSON.stringify(v));
  } catch { /* 저장 못 해도 화면은 그대로 */ }
}
/** 지금 기억하고 있는 요약 (없으면 빈 요약) */
export function dsumNow(k) {
  return (sh.dsum && sh.dsum.key === k ? sh.dsum.v : dsumLoad(k)) || { fav: null, rec: null, tags: null, home: null };
}
/** 요약을 새로 받는다. 조각이 올 때마다 cb(새 요약). 돌려주는 함수를 부르면 그 뒤 조각은 버린다 */
export function dsumFetch(k, cb) {
  let dead = false;
  const put = (patch) => {
    if (dead) return;
    const v = { ...dsumNow(k), ...patch };
    sh.dsum = { key: k, v };
    dsumSave(k, v);
    cb && cb(v);
  };
  const q = "scope=" + encodeURIComponent(k);
  const one = (u) => axApi(u).then((r) => ({ cover: (r.items && r.items[0]) || null, total: r.total != null ? r.total : (r.items || []).length })).catch(() => null);
  one("/api/favorites?limit=1&" + q).then((v) => v && put({ fav: v }));
  one("/api/recent?limit=1&" + q).then((v) => v && put({ rec: v }));
  axApi("/api/tags?" + q).then((r) => put({ tags: r.tags || [] }), () => {});
  axApi("/api/discover/home?" + q).then((r) => put({ home: r }), () => {});
  return () => (dead = true);
}
/** 쉬는 시간에 한 번: 기록 카드와 홈 요약, 앞쪽 대표 사진 몇 장을 미리 받아 둔다 (DB 만 읽는 요청 + 썸네일 12장 이하) */
export function dxWarm(scope) {
  const k = rcScope(scope);
  if (dxWarm.done === k) return;
  dxWarm.done = k;
  const pics = [];
  const pre = () => {
    for (const id of pics.splice(0, 12)) new Image().src = thumbUrl(id, 480);
  };
  const recs = rcMem.cards && rcMem.key === k ? Promise.resolve() : axApi("/api/discover/records?scope=" + encodeURIComponent(k)).then((r) => {
    rcMem.cards = r.cards;
    rcMem.key = k;
    rcMem.at = Date.now();
    rcSave(k, r);
  }, () => {});
  let n = 0;
  dsumFetch(k, (v) => {
    if (++n < 4) return; // 즐겨찾기·최근추가·태그·모음 네 조각이 다 오면
    recs.then(() => {
      [v.fav, v.rec].forEach((x) => x && x.cover && pics.push(x.cover.id));
      (rcMem.cards || []).slice(0, 4).forEach((c) => c.cover && pics.push(c.cover.id));
      const h = v.home || {};
      [...(h.kinds || []), ...(h.places || []).slice(0, 3)].forEach((x) => x.cover && pics.push(x.cover.id));
      pre();
    });
  });
}

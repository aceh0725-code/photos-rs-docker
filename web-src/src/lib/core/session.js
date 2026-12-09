import { sh } from "./shared.js";
import { gxReg } from "./registry.js";
import { gxFavS } from "./backstack.js";
import { axMem } from "./albums.js";
import { fxMem } from "./folders.js";
import { mxReset } from "./map-data.js";
import { mxHeatLv } from "./map-heat.js";
import { mxCqYf } from "./map-cq.js";

export function gxNbOk() {
  try {
    return !(
      (navigator.deviceMemory && navigator.deviceMemory <= 2) ||
      (navigator.connection && navigator.connection.saveData)
    );
  } catch {
    return true;
  }
}

export function gxInit(a) {
  try {
    const c = JSON.parse(localStorage.getItem("gx.tl"));
    if (
      c &&
      c.a === a &&
      c.s === gxScope() &&
      c.p &&
      c.p.items &&
      c.p.items.length
    )
      return { pages: [gxReg(c.p)], pageParams: [null] };
  } catch { /* 의도: 저장소를 쓸 수 없는 환경(사생활 보호 모드 등)이면 건너뜀 */ }
}

export function gxScope() {
  try {
    // 개인 폴더가 없는 설치(자체 계정 방식에서 공용 폴더만 연결)는 고를 것이 없다: 언제나 전체
    const v = localStorage.getItem("gx.scope");
    // 0.81.0: 설정 > 보이는 폴더에서 고른 폴더만 (keys:키,키)
    if (v && v.indexOf("keys:") === 0) return v;
    if (localStorage.getItem("gx.noscope") === "1") return "all";
    // 0.88.10 (앱과 같게): 고른 적이 없으면 전체
    return v === "all" || v === "personal" || v === "shared" ? v : "all";
  } catch {
    return "all";
  }
}

export function gxScopeSet(v) {
  try {
    localStorage.setItem("gx.scope", v);
    localStorage.removeItem("gx.tl");
    localStorage.removeItem("gx.map");
  } catch { /* 의도: 저장소를 쓸 수 없는 환경(사생활 보호 모드 등)이면 건너뜀 */ }
  location.reload();
}

export const GX_SEC = [
  [
    "look",
    "화면",
    "테마, 시작할 때 위치 알림, 영상 미리 재생",
    "이 기기",
    "M12 3v2M12 19v2M3 12h2M19 12h2M5.6 5.6L7 7M17 17l1.4 1.4M5.6 18.4L7 17M17 7l1.4-1.4M12 8a4 4 0 100 8 4 4 0 000-8z",
  ],
  [
    "lang",
    "언어",
    "표시 언어",
    "이 기기",
    "M12 21a9 9 0 100-18 9 9 0 000 18zM3.6 9h16.8M3.6 15h16.8M12 3a14 14 0 010 18M12 3a14 14 0 000 18",
  ],
  [
    "device",
    "캐시 관리",
    "저장된 썸네일 캐시 확인·비우기",
    "이 기기",
    "M8 2h8a2 2 0 012 2v16a2 2 0 01-2 2H8a2 2 0 01-2-2V4a2 2 0 012-2zM11 18h2",
  ],
  [
    "show",
    "보이는 폴더",
    "연결된 폴더마다 보일지 끌지 정하기",
    "내 사진",
    "M2 12s3.6-7 10-7 10 7 10 7-3.6 7-10 7S2 12 2 12zM12 9a3 3 0 100 6 3 3 0 000-6z",
  ],
  [
    "status",
    "저장공간",
    "사진 수, 썸네일 만들기 진행, 폴더별 용량",
    "내 사진",
    "M4 7c0-1.7 3.6-3 8-3s8 1.3 8 3-3.6 3-8 3-8-1.3-8-3zM4 7v5c0 1.7 3.6 3 8 3s8-1.3 8-3V7M4 12v5c0 1.7 3.6 3 8 3s8-1.3 8-3v-5",
  ],
  [
    "saver",
    "저장공간 절약",
    "중복 의심 사진, 큰 파일, RAW 찾아 정리하기",
    "내 사진",
    "M3 6h18M8 6V4h8v2M6 6l1 14h10l1-14M10 10v6M14 10v6",
  ],
  [
    "linkaddr",
    "공유 링크 주소",
    "링크 앞부분(예: 테일넷 주소) 바꾸기",
    "내 사진",
    "M10 13a5 5 0 007.5.5l3-3a5 5 0 00-7-7l-1.7 1.7M14 11a5 5 0 00-7.5-.5l-3 3a5 5 0 007 7l1.7-1.7",
  ],
  [
    "account",
    "로그인된 기기",
    "이 계정으로 로그인한 기기 확인, 원격 로그아웃",
    "계정",
    "M4 5h16v11H4zM2 19h20",
  ],
  [
    "diag",
    "문제 해결",
    "진단 정보 저장, 화면 성능 측정",
    "도움말",
    "M14.7 6.3a4 4 0 00-5.4 5.4L3 18l3 3 6.3-6.3a4 4 0 005.4-5.4l-2.6 2.6-2.4-.6-.6-2.4 2.6-2.6z",
  ],
  [
    "about",
    "앱 정보",
    "버전과 지도 출처",
    "도움말",
    "M12 22a10 10 0 100-20 10 10 0 000 20zM12 16v-4M12 8h.01",
  ],
];

export function gxLoginOut() {
  try {
    if (matchMedia("(prefers-reduced-motion: reduce)").matches) return null;
    const el = document.querySelector(".lg-root");
    if (!el || !el.animate) return null;
    const r = (document.querySelector(".lg-btn") || el).getBoundingClientRect(),
      cx = r.left + r.width / 2,
      cy = r.top + r.height / 2,
      W = innerWidth,
      H = innerHeight,
      R0 = Math.hypot(Math.max(cx, W - cx), Math.max(cy, H - cy)) + 8,
      g = el.cloneNode(true);
    g.removeAttribute("id");
    g.setAttribute("aria-hidden", "true");
    g.inert = true;
    g.querySelectorAll("input,button").forEach((x) => {
      x.tabIndex = -1;
      x.disabled = true;
    });
    g.querySelectorAll('input[type="password"]').forEach((x) => {
      x.value = "";
    });
    Object.assign(g.style, {
      position: "fixed",
      inset: "0",
      width: "100%",
      height: "100%",
      zIndex: "2147483000",
      pointerEvents: "none",
      margin: "0",
    });
    document.body.appendChild(g);
    const N = 48,
      w = (2 * Math.PI) / 0.62,
      z = 0.56,
      wd = w * Math.sqrt(1 - z * z),
      kf = [];
    for (let k = 0; k <= N; k++) {
      const t = (k / N) * 0.9,
        x =
          Math.exp(-z * w * t) *
          (Math.cos(wd * t) + ((z * w) / wd) * Math.sin(wd * t)),
        rad = Math.abs(x) * R0 * (k === N ? 0 : 1);
      kf.push({
        clipPath: `circle(${rad.toFixed(1)}px at ${cx}px ${cy}px)`,
        offset: k / N,
      });
    }
    return () => {
      requestAnimationFrame(() =>
        requestAnimationFrame(() => {
          const a = g.animate(kf, {
            duration: 900,
            easing: "linear",
            fill: "forwards",
          });
          const done = () => g.remove();
          a.onfinish = done;
          a.oncancel = done;
          setTimeout(done, 1600);
        }),
      );
    };
  } catch {
    return null;
  }
}

export let gxLastAcct = null;

export function resetGxLastAcct() { gxLastAcct = null; }

/* 0.88.10 (앱과 같게): 같은 계정의 로그아웃은 보이는 폴더(gx.scope)를 남긴다(keepScope). 다른 계정으로 바뀔 때만 지운다(폴더 키가 계정마다 다르다). */
export function gxWipe(keepScope) {
  gxFavS.ids = new Set();
  gxFavS.loaded = false;
  try {
    for (const k of [
      "gx.tl",
      "gx.map",
      "gx.map3",
      "gx.mx2",
      "gx.fx1",
      "gx.ax1",
      "mx.me",
      "gx.s",
    ])
      localStorage.removeItem(k);
    if (!keepScope) localStorage.removeItem("gx.scope");
    localStorage.setItem("gx.ep", String(Date.now()));
  } catch { /* 의도: 저장소를 쓸 수 없는 환경(사생활 보호 모드 등)이면 건너뜀 */ }
  try {
    axMem.list = null;
    axMem.det.clear();
    axMem.acct = null;
    fxMem.cache.clear();
    fxMem.stats.clear();
    fxMem.names.clear();
    fxMem.acct = null;
    mxReset();
  } catch { /* 의도: 이미 정리됐거나 정리 중 오류는 무시 */ }
  try {
    sh.gxGen = (sh.gxGen || 0) + 1;
    sh.gxCS = null;
    window.__gxTl = null;
    window.caches &&
      Promise.all([
        caches.delete("gallery-thumbs"),
        caches.delete("gallery-mid"),
      ]);
  } catch { /* 의도: 저장소를 쓸 수 없는 환경(사생활 보호 모드 등)이면 건너뜀 */ }
}

export function gxAcctCheck(m) {
  try {
    const a = m && m.account;
    if (!a) return;
    const p = localStorage.getItem("gx.acct");
    if (p && p !== a) gxWipe();
    localStorage.setItem("gx.acct", a);
    gxLastAcct = a;
  } catch { /* 의도: 저장소를 쓸 수 없는 환경(사생활 보호 모드 등)이면 건너뜀 */ }
}

export function gxAcctSwitch(m) {
  try {
    const a = m && m.account,
      p = localStorage.getItem("gx.acct");
    if (a && ((p && p !== a) || (gxLastAcct && gxLastAcct !== a))) {
      gxWipe();
      localStorage.setItem("gx.acct", a);
      location.reload();
      return true;
    }
    a && (localStorage.setItem("gx.acct", a), (gxLastAcct = a));
  } catch { /* 의도: 저장소를 쓸 수 없는 환경(사생활 보호 모드 등)이면 건너뜀 */ }
  return false;
}
// 상세 화면을 닫을 때 머리글·화면 위 여백을 움직임 없이 바로 되돌린다 (닫고 나서 화면이 머리글만큼 밀려 내려오지 않게)
export function gxUnhideNow() {
  const de = document.documentElement;
  if (!de.classList.contains("gx-hidden")) return;
  const els = [...document.querySelectorAll(".fx-root,.gx-header")];
  for (const e of els) e.style.transition = "none";
  de.classList.remove("gx-hidden");
  void de.offsetHeight;
  requestAnimationFrame(() => requestAnimationFrame(() => els.forEach((e) => (e.style.transition = ""))));
}


// 메뉴(탭) 전환은 전부 이 함수 하나로 한다. 이전 화면은 바로 사라지고 새 화면이 아래에서 떠오르며 나타난다.
// (CSS: ::view-transition-new(root) 의 gx-menu-in). 지원하지 않거나 움직임 줄이기면 바로 바꾼다.
export function gxTabSwitch(go, flush) {
  let vt = false;
  try {
    vt = !!document.startViewTransition && !matchMedia("(prefers-reduced-motion: reduce)").matches;
  } catch { /* 의도: 브라우저가 그 기능을 지원하지 않거나 허용하지 않으면 건너뜀 */ }
  if (vt) document.startViewTransition(() => (flush ? flush(go) : go()));
  else go();
}

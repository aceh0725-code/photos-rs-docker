import { gxReg } from "./registry.js";

export class HttpError extends Error {
  constructor(u, l) {
    super(`HTTP ${u}`), (this.status = u), (this.retryAfter = l);
  }
}

export let csrfToken = null;

/**
 * 0.72.11: 개인/공유 보기 범위(gx.scope)를 받는 목록 API 에 범위를 붙인다.
 * 즐겨찾기·최근 추가·태그·EXIF·새 사진 수·파일 이름 검색이 범위를 무시하고 공유 사진을 섞어 보여 주던 것을 막는다.
 * 이미 scope= 가 있으면 그대로 두고, "전체"면 아무것도 붙이지 않는다.
 */
export function scoped(url) {
  try {
    if (typeof url !== "string" || url.charAt(0) !== "/") return url;
    const q = url.indexOf("?");
    const path = q < 0 ? url : url.slice(0, q);
    const key = path === "/api/folders/search" ? "sc" : /^\/api\/(favorites|recent|tags|tags\/items|exif\/suggest|exif\/items|timeline\/head)$/.test(path) ? "scope" : null;
    if (!key) return url;
    const rest = q < 0 ? "" : url.slice(q + 1);
    if (new RegExp("(^|&)" + key + "=").test(rest)) return url;
    const v = localStorage.getItem("gx.scope") || "personal";
    if (v !== "personal" && v !== "shared" && v.indexOf("keys:") !== 0) return url;
    return path + "?" + (rest ? rest.replace(/&$/, "") + "&" : "") + key + "=" + encodeURIComponent(v);
  } catch {
    return url;
  }
}

export async function apiFetch(i, u = {}) {
  const l = u.method ?? "GET",
    a = new Headers(u.headers);
  u.body && a.set("content-type", "application/json"),
    l !== "GET" && csrfToken && a.set("X-CSRF-Token", csrfToken);
  const f = await fetch(scoped(i), {
    ...u,
    method: l,
    headers: a,
    credentials: "same-origin",
  });
  if (!f.ok) {
    const d = Number(f.headers.get("retry-after"));
    throw new HttpError(f.status, Number.isFinite(d) && d > 0 ? d : void 0);
  }
  return f.status === 204 ? void 0 : gxReg(await f.json());
}

// 전체/개인/공유 고르기가 뜻이 없는 설치인지 기억해 둔다 (pwa.js 와 gxScope 가 읽는다).
export function gxNoScope(on) {
  try {
    const was = localStorage.getItem("gx.noscope") === "1";
    if (on) localStorage.setItem("gx.noscope", "1");
    else localStorage.removeItem("gx.noscope");
    // 미리 받아 둔 첫 화면 목록이 다른 범위의 것이면 버린다
    if (was !== !!on) window.__gxTl = null;
  } catch {
    /* 의도: 저장소를 못 쓰면 기본 동작 그대로 */
  }
}

export function rememberSession(i) {
  gxNoScope(i.scopes === false);
  return (csrfToken = i.csrf), i;
}

export const authApi = {
  session: () => apiFetch("/api/auth/session").then(rememberSession),
  login: (i, u, o, p) =>
    apiFetch("/api/auth/login", {
      method: "POST",
      body: JSON.stringify({ account: i, password: u, ...(o ? { otp: o } : {}), ...(p ? { provider: p } : {}) }),
    }).then((r) => {
      try {
        if (
          !window.__gxTl &&
          localStorage.getItem("gx.noscope") !== "1" &&
          (localStorage.getItem("gx.scope") || "personal") === "personal"
        )
          window.__gxTl = fetch("/api/timeline?limit=200", {
            credentials: "same-origin",
          })
            .then((x) => (x.ok ? x.json() : null))
            .catch(() => null);
      } catch { /* 의도: 저장소를 쓸 수 없는 환경(사생활 보호 모드 등)이면 건너뜀 */ }
      return rememberSession(r);
    }),
  // 로그인 방식 (dsm | local) 과 첫 관리자를 만들어야 하는지
  mode: () => apiFetch("/api/auth/mode"),
  setup: (account, password) => apiFetch("/api/auth/setup", { method: "POST", body: JSON.stringify({ account, password }) }),
  logout: () => {
    const p = apiFetch("/api/auth/logout", { method: "POST" }).catch(() => { /* 의도: 로그아웃 요청이 실패해도 화면은 로그인으로 돌아간다 */ });
    csrfToken = null;
    return p;
  },
  timeline: (i, u = 200, gxr, gxsc) => {
    if (!gxr && !i && u === 200 && window.__gxTl) {
      const p = window.__gxTl;
      window.__gxTl = null;
      return p.then((d) => (d ? gxReg(d) : authApi.timeline(i, u, true)));
    }
    const l = new URLSearchParams({ limit: String(u) });
    gxsc && l.set("scope", gxsc);
    return i && l.set("cursor", i), apiFetch(`/api/timeline?${l}`);
  },
};

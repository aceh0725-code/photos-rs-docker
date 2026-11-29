import { sh } from "./shared.js";
import { noted } from "./safe.js";
import { axApi } from "./albums.js";

export const gxLy = {
  s: [],
  ign: 0,
  pend: 0,
  push(e) {
    if (gxLy.pend > 0) {
      gxLy.pend--;
      try {
        history.replaceState({ gxl: 1 }, "");
      } catch { /* 의도: 브라우저가 그 기능을 지원하지 않거나 허용하지 않으면 건너뜀 */ }
    } else {
      try {
        history.pushState({ gxl: 1 }, "");
      } catch { /* 의도: 브라우저가 그 기능을 지원하지 않거나 허용하지 않으면 건너뜀 */ }
    }
    gxLy.s.push(e);
  },
  drop(e) {
    const k = gxLy.s.indexOf(e);
    if (k >= 0) {
      gxLy.s.splice(k, 1);
      gxLy.pend++;
      setTimeout(() => {
        if (gxLy.pend > 0) {
          gxLy.pend--;
          gxLy.ign++;
          history.back();
        }
      }, 0);
    }
  },
};

sh.gxLy = gxLy;

export const gxBase = { need: 1, armed: 0, t: 0 };

export function gxBasePush() {
  if (!gxBase.need) return;
  try {
    if (history.state && history.state.gxbase) gxBase.need = 0;
    else {
      history.pushState({ gxbase: 1 }, "");
      gxBase.need = 0;
    }
  } catch { /* 의도: 브라우저가 그 기능을 지원하지 않거나 허용하지 않으면 건너뜀 */ }
}

for (const ev of ["pointerdown", "touchstart", "keydown"])
  window.addEventListener(ev, gxBasePush, { capture: true, passive: true });

export function gxExitToast() {
  try {
    sh.gxNavLog && sh.gxNavLog("exitToast");
  } catch { /* 의도: 진단 기록·미리 받기 실패는 화면에 영향 없음 */ }
  const old = document.querySelector(".gx-exit-toast");
  old && old.remove();
  const e = document.createElement("div");
  e.className = "gx-exit-toast";
  e.setAttribute("role", "status");
  e.textContent =
    "한 번 더 누르면 앱이 종료됩니다";
  document.body.appendChild(e);
  setTimeout(() => e.remove(), 2400);
}

export function gxRootBack() {
  const st = history.state;
  if (st && (st.gxbase || st.gxl || st.galleryViewer)) return;
  if (gxBase.armed) {
    gxBase.armed = 0;
    clearTimeout(gxBase.t);
    try {
      history.back();
    } catch { /* 의도: 뒤로가기를 할 수 없는 환경(기록 없음·막힘)이면 건너뜀 */ }
    return;
  }
  gxBase.armed = 1;
  gxBase.need = 1;
  gxExitToast();
  clearTimeout(gxBase.t);
  gxBase.t = setTimeout(() => {
    gxBase.armed = 0;
  }, 2400);
}

window.addEventListener("popstate", () => {
  if (gxLy.ign) {
    gxLy.ign--;
    gxLy.hit = 1;
    return;
  }
  const t = gxLy.s.pop();
  gxLy.hit = t && t.ax ? 1 : 0;
  t ? t.f() : gxRootBack();
});

export const gxFavS = { ids: new Set(), loaded: false, subs: new Set(), busy: false };

export function gxFavN() {
  gxFavS.subs.forEach((f) => f());
}

export function gxFavLoad() {
  if (gxFavS.busy) return;
  gxFavS.busy = true;
  axApi("/api/favorites/ids")
    .then((r) => {
      gxFavS.ids = new Set(r.ids || []);
      gxFavS.loaded = true;
      gxFavN();
    })
    .catch((e) => noted("즐겨찾기 목록", e))
    .finally(() => {
      gxFavS.busy = false;
    });
}

export function gxFavToggle(id) {
  const on = gxFavS.ids.has(id);
  on ? gxFavS.ids.delete(id) : gxFavS.ids.add(id);
  gxFavN();
  return axApi("/api/favorites/" + id, on ? "DELETE" : "PUT")
    .then(() => !on)
    .catch((e) => {
      on ? gxFavS.ids.add(id) : gxFavS.ids.delete(id);
      gxFavN();
      throw e;
    });
}

/**
 * 뒤로가기 공통 규칙 (0.78.0). 화면 안에서 "한 단계 들어가는" 동작은 모두 여기에 한 단계씩 쌓는다.
 *  - 뒤로가기(기기 버튼·제스처·화면의 뒤로 화살표)는 쌓은 단계를 들어간 역순으로 하나씩 되돌린다.
 *  - 쌓은 단계가 없으면 그 화면을 연 쪽(gxBack 으로 등록한 닫기)이 닫힌다.
 *  - 화면 안의 "위로/뒤로" 버튼은 직접 상태를 바꾸지 말고 history.back() 을 불러 같은 길로 간다.
 * 쓰는 법: const st = gxSteps(); 들어갈 때 st.push(되돌리는 함수); 화면을 닫을 때 st.clear().
 * 폴더 화면(fxUseBack)과 올릴 폴더 고르기(tools.js pickFolder)가 이 모듈을 쓴다.
 */
export function gxSteps() {
  const ents = [];
  return {
    get length() {
      return ents.length;
    },
    // 한 단계 들어갔다: undo 는 뒤로가기 때 그 단계를 되돌린다
    push(undo) {
      const e = {
        f: () => {
          const k = ents.indexOf(e);
          if (k >= 0) ents.splice(k, 1);
          undo();
        },
      };
      gxLy.push(e);
      ents.push(e);
    },
    // 되돌리는 함수는 부르지 않고 마지막 n 단계의 기록만 걷어 낸다 (화면이 스스로 n 단계 위로 갔을 때)
    up(n) {
      n = Math.min(n, ents.length);
      if (n <= 0) return;
      for (const e of ents.splice(ents.length - n, n)) {
        const k = gxLy.s.indexOf(e);
        if (k >= 0) gxLy.s.splice(k, 1);
      }
      gxLy.ign++;
      history.go(-n);
    },
    // 화면을 닫을 때: 남은 단계를 모두 걷어 낸다
    clear() {
      this.up(ents.length);
    },
  };
}

sh.gxSteps = gxSteps;

export function gxBack(f) {
  const e = { f, ax: 1 };
  gxLy.push(e);
  return () => gxLy.drop(e);
}

sh.gxBack = gxBack;

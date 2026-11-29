// Helpers shared by several screens (back-button handling, effects with explicit dependencies, pinch).
import { sh } from "./core/shared.js";
import { gxLy, gxSteps } from "./core/backstack.js";

// Registers a back-button handler while on() is true.
export function closeOnBack(on, f, ax) {
  $effect(() => {
    if (!on()) return;
    const e = { f: () => f() };
    ax && (e.ax = 1);
    gxLy.push(e);
    return () => gxLy.drop(e);
  });
}

// Element width that follows resizes.
export function observeWidth(el, set) {
  set(el.clientWidth);
  const ro = new ResizeObserver(([d]) => d && set(Math.floor(d.contentRect.width)));
  ro.observe(el);
  return () => ro.disconnect();
}

// Effect with explicit dependencies:
// runs on mount and again only when a value returned by deps() changes.
export function watch(deps, fn) {
  $effect(() => {
    deps();
    return untrack(fn);
  });
}
import { untrack } from "svelte";

// If v is a function, call it once for the first value
export const _init = (v) => (typeof v === "function" ? v() : v);

import { fxMem, FX_GC, FX_CC } from "./core/folders.js";
import { axBk } from "./core/albums.js";
import { gxFavS, gxFavLoad } from "./core/backstack.js";

// Folder screen: one history entry per opened folder 
export function fxUseBack({ setStack }) {
  // 공통 모듈(gxSteps): 폴더 하나에 들어갈 때마다 한 단계, 뒤로가기는 역순으로 한 폴더씩
  const steps = gxSteps();
  const api = {
    push() {
      steps.push(() => setStack((s) => s.slice(0, -1)));
    },
    up(n) {
      steps.up(n);
    },
  };
  watch(
    () => [],
    () => {
      const n = fxMem.jump ? 0 : fxMem.stack.length;
      fxMem.jump = false;
      const t = setTimeout(() => {
        for (let i = 0; i < n; i++) api.push();
      }, 0);
      return () => {
        clearTimeout(t);
        steps.clear();
      };
    },
  );
  return api;
}

// Albums: one shared history entry for nested album sheets.
export function sheetCloseOnBack(f) {
  watch(
    () => [],
    () => {
      clearTimeout(axBk.t);
      let e = axBk.e;
      if (!e) {
        e = { ax: 1, f: () => axBk.r && axBk.r() };
        gxLy.push(e);
        axBk.e = e;
      }
      axBk.r = () => f();
      return () => {
        axBk.t = setTimeout(() => {
          const k = gxLy.s.indexOf(e);
          if (k >= 0) {
            gxLy.s.splice(k, 1);
            gxLy.ign++;
            history.back();
          }
          if (axBk.e === e) axBk.e = null;
        }, 0);
      };
    },
  );
}

// Re-render on favourite changes. Returns a getter.
export function gxUseFav() {
  let t = $state(0);
  $effect(() => {
    const f = () => t++;
    gxFavS.subs.add(f);
    gxFavS.loaded || gxFavLoad();
    return () => gxFavS.subs.delete(f);
  });
  return () => t;
}

// Folder grids: pinch to change columns. live / prefs are getters.
export function pinchColumns(bodyR, pzR, setLive, anchR, live, prefs) {
const E = { current: null };
watch(() => [], () => {
    const el = bodyR.current;
    if (!el || !sh.gxPinch) return;
    let k = null,
      GW = 0,
      gap = 2;
    const attr = () => (k === "f" ? "data-gxid" : "data-fxid");
    E.current = sh.gxPinch(el, {
      detect(e) {
        if (pzR.current.prefs.view === "list") return false;
        const inF =
          e.target && e.target.closest && e.target.closest(".fx-files");
        k = inF
          ? "f"
          : el.querySelector(".fx-folders")
            ? "c"
            : el.querySelector(".fx-files")
              ? "f"
              : null;
        if (!k) return false;
        const g = el.querySelector(k === "f" ? ".fx-files" : ".fx-folders");
        GW = k === "f" ? el.clientWidth : g.clientWidth;
        gap = 2;
        return true;
      },
      cols: () => (k === "f" ? pzR.current.gcols : pzR.current.ccols),
      steps: () => (k === "f" ? FX_GC : FX_CC),
      wOf: (c) => (GW - gap * (c - 1)) / c,
      gap: () => gap,
      tiles: () => "[" + attr() + "]",
      key: (n) => n.getAttribute(attr()),
      anchor() {
        const top = el.getBoundingClientRect().top;
        let best = null,
          bt = 0;
        el.querySelectorAll("[" + attr() + "]").forEach((n) => {
          const r = n.getBoundingClientRect();
          if (r.bottom <= top + 4) return;
          if (!best || r.top < bt - 1) {
            best = n;
            bt = r.top;
          }
        });
        return best
          ? { k, id: best.getAttribute(attr()), off: bt - top }
          : null;
      },
      set(c, info) {
        anchR.current = info;
        const P = pzR.current;
        P.setPrefs({ ...P.prefs, [k === "f" ? "fg" : "fc"]: c });
      },
      pin(on) {
        el.style.overflowX = on ? "hidden" : "";
      },
    });
    return () => {
      E.current && E.current.dispose();
      E.current = null;
    };
  });
watch(() => [live(), prefs().fg, prefs().fc], () => {
    const a = anchR.current,
      el = bodyR.current;
    if (!a || !el) return;
    const n = el.querySelector(
      `[${a.k === "f" ? "data-gxid" : "data-fxid"}="${a.id}"]`,
    );
    if (!n) return;
    el.scrollTop +=
      n.getBoundingClientRect().top - el.getBoundingClientRect().top - a.off;
  });
watch(() => [prefs().fg, prefs().fc], () => {
    E.current && E.current.layout();
  });


}

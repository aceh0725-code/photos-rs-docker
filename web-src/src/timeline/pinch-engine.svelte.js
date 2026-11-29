// 두 손가락 확대/축소 엔진(lib/grid-engine.js 또는 lib/pinch.js)을 타임라인 스크롤러에 붙인다 (Main.svelte 에서 나눔, FE-3).
import { sh } from "../lib/core/shared.js";
import { untrack } from "svelte";
import { thumbUrl } from "../lib/core/media.js";
import { thumbSizeFor, gxGeOn } from "../lib/core/geometry.js";
import { GRID_GAP } from "../lib/core/grid.js";
import { gridColumnSteps } from "../lib/core/layout.js";

/** @param {any} ctx Main.svelte 의 상태를 읽고 쓰는 묶음 (Main 의 ctx) */
export function usePinchEngine(ctx) {
  // ---- pinch zoom engine (add-on scripts ge-p1.js / pz-p1.js)
  $effect(() => {
    const el = ctx.f;
    if (!el || !sh.gxPinch) return;
    const findAnchor = (m2) => {
      const sr = el.getBoundingClientRect();
      let best = null,
        bd2 = 1e12;
      document.querySelectorAll("[data-gxid]").forEach((x) => {
        const r = x.getBoundingClientRect();
        if (r.bottom <= sr.top || r.top >= sr.bottom || !r.width) return;
        const cx = Math.max(r.left, Math.min(m2.x, r.right)),
          cy = Math.max(r.top, Math.min(m2.y, r.bottom)),
          d2 = (cx - m2.x) * (cx - m2.x) + (cy - m2.y) * (cy - m2.y);
        d2 < bd2 && ((bd2 = d2), (best = { id: x.dataset.gxid, off: r.top - sr.top }));
      });
      if (!best) return null;
      const k2 = ctx.T.findIndex((x) => x.id === best.id);
      return k2 >= 0 ? { i: k2, id: best.id, off: best.off } : null;
    };
    const E = untrack(() =>
      gxGeOn() && sh.GxGE.attach
        ? sh.GxGE.attach(el, {
            inner: () => ctx.gxIn,
            offsetY: () => ctx.gxHR,
            levels: () => gridColumnSteps,
            cols: () => ctx.gxCols,
            width: () => ctx.gxDR || el.clientWidth,
            view: (c) => ctx.gxGeV(c),
            bottomPad: () => {
              const n = ctx.gxIn;
              return n ? Math.max(0, el.scrollHeight - n.offsetTop - n.offsetHeight) : 0;
            },
            thumb: (id, w) => thumbUrl(id, thumbSizeFor(w, Math.min(2, window.devicePixelRatio || 1))),
            loaded: (id) => (sh.gls && sh.gls.get(id)) || null,
            island: (gi) => {
              const I = ctx.gxIsR.find((x) => gi >= x.start && gi < x.start + x.items.length);
              return I ? I.items[gi - I.start] : null;
            },
            selected: () => (sh.gxSel && sh.gxSel.on ? new Set(sh.gxSel.ids.map(String)) : null),
            commit: (c) => {
              c === ctx.gxCols ? requestAnimationFrame(() => ctx.gxPzE && ctx.gxPzE.layout()) : ctx.setCols(c);
            },
            pin: (v) => (ctx.gxPin = v),
            touch: (on) => {
              ctx.gxPz = Date.now();
              on && (ctx.gxVl = { y: el.scrollTop, t: 0 });
            },
          })
        : sh.gxPinch(el, {
            detect: () => true,
            cols: () => ctx.gxCols,
            steps: () => gridColumnSteps,
            wOf: (c) => (el.clientWidth - GRID_GAP * (c - 1)) / c,
            gap: () => GRID_GAP,
            tiles: () => "[data-gxid]",
            heads: () => ".gx-sec",
            key: (n) => (n.classList.contains("gx-sec") ? "h:" + (n.querySelector(".gx-sec-t") || n).textContent : "t:" + n.dataset.gxid),
            geo: (c) => ctx.gxGeo(c),
            anchor: findAnchor,
            set: (c, an) => {
              an && (ctx.gxA = { id: an.id || (ctx.T[an.i] && ctx.T[an.i].id), off: an.off });
              ctx.setCols(c);
            },
            pin: (v) => (ctx.gxPin = v),
            touch: (on) => {
              ctx.gxPz = Date.now();
              on && (ctx.gxVl = { y: el.scrollTop, t: 0 });
            },
          }),
    );
    ctx.gxPzE = E;
    return () => {
      E.dispose();
      ctx.gxPzE = null;
    };
  });
  $effect(() => {
    ctx.q;
    untrack(() => ctx.gxPzE && ctx.gxPzE.layout());
  });
}

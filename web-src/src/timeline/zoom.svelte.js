// 열 수 바꾸기(확대/축소): 기준 사진 자리 지키기, 타일 이동 애니메이션(FLIP), Ctrl+휠, 크게보기에서 돌아올 때 사진 보이게 하기 (Main.svelte 에서 나눔, FE-3).
import { sh } from "../lib/core/shared.js";
import { untrack } from "svelte";
import { layoutRows, gxGeLay } from "../lib/core/geometry.js";
import { GRID_GAP, SECTION_HEADER_H } from "../lib/core/grid.js";
import { gridColumnSteps } from "../lib/core/layout.js";

/** @param {any} ctx Main.svelte 의 상태를 읽고 쓰는 묶음 (Main 의 ctx) */
export function useZoom(ctx) {
  function gxZoom(J) {
    const x = gridColumnSteps.indexOf(ctx.cols),
      y = x + J;
    if (y < 0 || y >= gridColumnSteps.length) return;
    ctx.gxPz = Date.now();
    {
      const m2 = new Map();
      document.querySelectorAll("[data-gxid]").forEach((e) => {
        const r = e.getBoundingClientRect();
        r.bottom > 0 && r.top < innerHeight && m2.set(e.dataset.gxid, r);
      });
      ctx.gxSnap = m2;
    }
    const an = ctx.gxAnc || ctx.gxAnchor();
    let a2 = null;
    if (an) {
      const ix = ctx.T.findIndex((x2) => x2.id === an.id);
      ix >= 0 && (a2 = { id: an.id || ctx.T[ix].id, off: an.off });
    }
    ctx.gxAnc = null;
    ctx.gxA = a2;
    ctx.setCols(gridColumnSteps[y]);
  }
  const gxZ = (J) => {
    const E = ctx.gxPzE;
    if (E && E.step && E.step(J)) return;
    gxZoom(J);
  };
  $effect(() => {
    ctx.gxHR = ctx.gxH;
    ctx.gxDR = ctx.width;
    ctx.gxCols = ctx.cols;
  });
  const gxGeV = (c) => {
    const o = gxGeLay(ctx.T, c, ctx.width, ctx.i.timezone, ctx.gxSc);
    if (!o) return null;
    const tot = Math.max(ctx.N.data?.pages?.[0]?.total ?? ctx.T.length, ctx.T.length),
      tl = ctx.N.hasNextPage && tot > ctx.T.length ? sh.GxGE.makeTail(o.snapshot, ctx.T.length, tot - ctx.T.length, c, o.cellWidth, GRID_GAP) : null;
    return sh.GxGE.viewOf(o, tl);
  };
  const gxGeo = (c) => {
    const el = ctx.f,
      gi = ctx.gxIn,
      RM = new Map(),
      HM = new Map();
    if (!el || !gi) return { r: RM, h: HM };
    const er = el.getBoundingClientRect(),
      ir = gi.getBoundingClientRect(),
      oy = ir.top - er.top + el.scrollTop,
      ox = ir.left - er.left,
      lo2 = layoutRows(ctx.T, { columns: c, width: ctx.width, gap: GRID_GAP, timeZone: ctx.i.timezone, headerHeight: SECTION_HEADER_H, nobig: false });
    let y = 0;
    for (const row of lo2.rows) {
      if (row.kind === "items") for (const k2 of row.cells) RM.set(k2.item.id, [ox + k2.left, oy + y + (k2.top || 0), k2.width, k2.height]);
      else if (row.kind === "header") HM.set("h:" + (row.title || row.label), [oy + y, row.height]);
      y += row.height;
    }
    return { r: RM, h: HM };
  };
  const gxRv = (idx) => {
    const el = ctx.f,
      target = ctx.T[idx];
    if (el && target) {
      const cell = el.querySelector(`[data-gxid="${target.id}"]`);
      if (cell) {
        const r = cell.getBoundingClientRect(),
          v = el.getBoundingClientRect();
        if (r.bottom >= v.top && r.top <= v.bottom) return;
      }
    }
    const x = ctx.q.rows.findIndex((r) => r.kind === "items" && r.cells.some((c) => c.index === idx));
    if (x < 0) return;
    const it = ctx.te.find((v) => v.index === x);
    if (it && el) {
      const t = it.start - el.scrollTop;
      if (t >= ctx.gxH - 4 && t + it.size <= el.clientHeight) return;
    }
    ctx.V.scrollToIndex(x, { align: "center" });
  };
  // after a column change: keep the anchor tile in place and animate tiles (FLIP)
  $effect(() => {
    ctx.q;
    untrack(() => {
      const sn = ctx.gxSnap;
      if (sn) {
        const inn = ctx.gxIn;
        inn && ((inn.style.transform = ""), (inn.style.transformOrigin = ""), (inn.style.transition = ""), (inn.style.willChange = ""));
      }
      const a2 = ctx.gxA;
      ctx.gxA = null;
      if (a2) {
        const ai = ctx.T.findIndex((x) => x.id === a2.id);
        const x = ai >= 0 ? ctx.q.rows.findIndex((r) => r.kind === "items" && r.cells.some((c) => c.index === ai)) : -1;
        if (x >= 0) {
          let st = null;
          try {
            st = ctx.V.getMeasurements()[x].start;
          } catch { /* 의도: 가상 목록에 측정값이 아직 없으면 건너뜀 */ }
          const el = ctx.f;
          st != null && el ? (el.scrollTop = Math.max(0, st - a2.off)) : ctx.V.scrollToIndex(x, { align: "start" });
        }
      }
      if (sn) {
        const run = () => {
          if (matchMedia("(prefers-reduced-motion: reduce)").matches) return;
          const els = [...document.querySelectorAll("[data-gxid]")].filter((e) => e.dataset.gxa !== "1"),
            rs = els.map((e) => e.getBoundingClientRect()),
            pf = sh.gxPf || (sh.gxPf = { tr: 0, cells: 0 });
          els.forEach((e, ix) => {
            const o = sn.get(e.dataset.gxid),
              n = rs[ix];
            e.dataset.gxa = "1";
            setTimeout(() => {
              delete e.dataset.gxa;
            }, 560);
            if (!e.animate || !n.width) return;
            if (n.bottom < -200 || n.top > innerHeight + 200) return;
            if (o) {
              if (Math.abs(o.left - n.left) < 0.5 && Math.abs(o.top - n.top) < 0.5 && Math.abs(o.width - n.width) < 0.5) return;
              const gr = Math.max(n.width / o.width, o.width / n.width);
              pf.cells++;
              e.animate(
                [
                  { transformOrigin: "0 0", transform: `translate(${o.left - n.left}px,${o.top - n.top}px) scale(${o.width / n.width},${o.height / n.height})` },
                  { transformOrigin: "0 0", transform: "none" },
                ],
                { duration: gr > 1.6 ? 520 : 400, easing: "cubic-bezier(.32,.72,0,1)" },
              );
            } else e.animate([{ opacity: 0 }, { opacity: 1 }], { duration: 260, easing: "ease-out" });
          });
          pf.tr++;
        };
        run();
        requestAnimationFrame(() => {
          run();
          requestAnimationFrame(() => {
            run();
            setTimeout(() => {
              run();
              ctx.gxSnap = null;
            }, 90);
          });
        });
      }
    });
  });
  $effect(() => {
    sh.gxReveal = (i2) => gxRv(i2);
    sh.gxCellRect = (id) => {
      const e = document.querySelector(`[data-gxid="${id}"]`);
      return e ? e.getBoundingClientRect() : null;
    };
    return () => {
      sh.gxReveal = null;
      sh.gxCellRect = null;
    };
  });
  $effect(() => {
    const el = ctx.f;
    if (!el) return;
    let acc = 0;
    const h = (e) => {
      if (!e.ctrlKey) return;
      e.preventDefault();
      acc += e.deltaY;
      Math.abs(acc) > 50 && (gxZ(acc > 0 ? 1 : -1), (acc = 0));
    };
    el.addEventListener("wheel", h, { passive: false });
    return () => el.removeEventListener("wheel", h);
  });
  $effect(() => {
    ctx.q;
    untrack(() => {
      const fd = ctx.gxFd;
      if (!fd || fd.live) return;
      ctx.gxFd = null;
      const g2 = ctx.gxIn,
        c = fd.clone;
      if (fd.hold) {
        try {
          c.remove();
        } catch { /* 의도: 이미 떼어진 요소면 건너뜀 */ }
        return;
      }
      if (g2 && ctx.f) g2.style.opacity = "";
      try {
        c.animate([{ opacity: 1 }, { opacity: 0 }], { duration: 320, easing: "cubic-bezier(.3,0,.4,1)", fill: "forwards" }).finished.then(
          () => c.remove(),
          () => c.remove(),
        );
      } catch {
        c.remove();
      }
      setTimeout(() => c.remove(), 700);
    });
  });
  return { gxGeV, gxGeo };
}

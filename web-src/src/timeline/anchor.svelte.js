// 타임라인 새 배치를 그리기 직전에 맨 위 사진을 기억했다가, 그린 뒤 같은 자리로 스크롤을 돌린다 (Main.svelte 에서 나눔, FE-3).
import { untrack } from "svelte";
import { gxAnchorOf } from "../lib/core/map-cq.js";

/** @param {any} ctx Main.svelte 의 상태를 읽고 쓰는 묶음 (Main 의 ctx) */
export function useLayoutAnchor(ctx) {
  // anchor capture before a new layout is drawn (old render-phase gxAnchorOf)
  let gxQp = null,
    gxAk = null;
  $effect.pre(() => {
    const nq = ctx.q;
    untrack(() => {
      if (gxQp !== nq) gxAk = gxAnchorOf(gxQp, ctx.f, ctx.gxH);
    });
  });
  $effect(() => {
    ctx.q;
    untrack(() => ctx.V.measure());
  });
  $effect(() => {
    const nq = ctx.q;
    untrack(() => {
      const A2 = gxAk,
        pq = gxQp;
      gxAk = null;
      gxQp = nq;
      const el = ctx.f;
      if (!A2 || !pq || !el || ctx.gxLive != null || ctx.gxA || ctx.gxSnap || ctx.gxDr) return;
      try {
        if (localStorage.getItem("gx.anc") === "0") return;
      } catch { /* 의도: 저장소를 쓸 수 없는 환경(사생활 보호 모드 등)이면 건너뜀 */ }
      if (pq.n !== nq.n || pq.cellWidth !== nq.cellWidth || !nq.rows.length) return;
      const R = nq.rows;
      let x = -1;
      for (let k2 = 0; k2 < R.length && x < 0; k2++) {
        const r = R[k2];
        if (r.kind === "items") {
          for (const c of r.cells)
            if (c.index === A2.gi) {
              x = k2;
              break;
            }
        } else if (r.kind === "skel" && A2.gi >= r.base && A2.gi < r.base + r.n) x = k2;
      }
      if (x < 0) return;
      let st = null;
      try {
        st = ctx.V.getMeasurements()[x].start;
      } catch { /* 의도: 가상 목록에 측정값이 아직 없으면 건너뜀 */ }
      if (st == null) return;
      const want = Math.max(0, st - A2.off);
      if (Math.abs(want - el.scrollTop) < 1) return;
      ctx.gxLast = want;
      el.scrollTop = want;
    });
  });
}

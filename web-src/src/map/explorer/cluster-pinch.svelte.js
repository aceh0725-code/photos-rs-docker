// 묶음(cq) 사진 목록의 두 손가락 열 수 바꾸기와, 열 수가 바뀐 뒤 기준 칸 자리 지키기 (MapExplorer.svelte 에서 나눔, FE-3).
import { sh } from "../../lib/core/shared.js";
import { MX_CQ_COLS, mxCqColsLoad, mxCqColsOf } from "../../lib/core/map-cq.js";
import { watch } from "../../lib/hooks.svelte.js";

/** @param {any} ctx Main.svelte 의 상태를 읽고 쓰는 묶음 (Main 의 ctx) */
export function useClusterPinch(ctx) {
const cqR = { current: ctx.cq };
const cqAnc = { current: null };
const cqPzE = { current: null };
watch(() => [], () => {
    const el = ctx.bodyR.current;
    if (!el || !sh.gxPinch) return void 0;
    const E = sh.gxPinch(el, {
      detect: () => {
        const c = cqR.current;
        return !!(c && c.st === "ready" && !c.view);
      },
      cols: () => mxCqColsOf(cqR.current),
      steps: () => MX_CQ_COLS,
      wOf: (c) => (el.clientWidth - 24 - 8 * (c - 1)) / c,
      gap: () => 8,
      tiles: () => ".mx-cc",
      heads: () => ".mx-cq-g h3",
      key: (n) =>
        n.classList.contains("mx-cc")
          ? "c:" + n.getAttribute("data-cqid")
          : "h:" + (n.firstChild ? n.firstChild.textContent : ""),
      anchor() {
        const top2 = el.getBoundingClientRect().top;
        let best = null,
          bt = 0;
        el.querySelectorAll(".mx-cc").forEach((n) => {
          const r = n.getBoundingClientRect();
          if (r.bottom <= top2 + 4) return;
          if (!best || r.top < bt - 1) {
            best = n;
            bt = r.top;
          }
        });
        return best
          ? { id: best.getAttribute("data-cqid"), off: bt - top2 }
          : null;
      },
      set(c, info) {
        cqAnc.current = info;
        ctx.setCq((o) => {
          if (!o) return o;
          const t = o.tab || "c",
            cols = { ...(o.cols || mxCqColsLoad()), [t]: c };
          try {
            localStorage.setItem("gx.cqc", JSON.stringify(cols));
          } catch { /* 의도: 저장소를 쓸 수 없는 환경(사생활 보호 모드 등)이면 건너뜀 */ }
          return { ...o, cols };
        });
      },
      pin(on) {
        el.style.overflowX = on ? "hidden" : "";
      },
    });
    cqPzE.current = E;
    return () => {
      E.dispose();
      cqPzE.current = null;
    };
  });
watch(() => [ctx.cq && ctx.cq.cols], () => {
    const a = cqAnc.current,
      el = ctx.bodyR.current;
    if (a && el) {
      const n = Array.from(el.querySelectorAll(".mx-cc")).find(
        (x) => x.getAttribute("data-cqid") === a.id,
      );
      if (n)
        el.scrollTop +=
          n.getBoundingClientRect().top -
          el.getBoundingClientRect().top -
          a.off;
    }
    cqPzE.current && cqPzE.current.layout();
  });
  return { cqR };
}

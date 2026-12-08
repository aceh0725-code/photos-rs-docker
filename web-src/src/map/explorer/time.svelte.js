// 지도 시간 범위(tw/tc): 범위별 칸 받기·보이기, 범위 바꾸기, 범위에 맞춰 지도 맞추기 (MapExplorer.svelte 에서 나눔, FE-3).
import { noted } from "../../lib/core/safe.js";
import { mxInView } from "../../lib/core/map-core.js";
import { mxSc } from "../../lib/core/map-data.js";
import { MX_HEAT, mxHeatAll, mxHeatSwap, mxTrkLook } from "../../lib/core/map-heat.js";
import { mxCellsGeo } from "../../lib/core/map-country.js";

/** @param {any} ctx Main.svelte 의 상태를 읽고 쓰는 묶음 (Main 의 ctx) */
export function useTimeWindow(ctx) {
function twKey() {
    // 0.88.5: 태그·앨범 거르기도 같은 길로 (지도 API 의 tag=/album=)
    return (ctx.C.tw ? ctx.C.tw.f + "|" + ctx.C.tw.t : "") + (ctx.C.fl ? "#" + ctx.C.fl.k : "");
  }
function twQ() {
    return { ...(ctx.C.tw ? { t_from: ctx.C.tw.f, t_to: ctx.C.tw.t } : {}), ...(ctx.C.fl ? ctx.C.fl.q : {}) };
  }
function tcLoad() {
    if (ctx.mem.tc && ctx.mem.tc.sc === mxSc) return Promise.resolve(ctx.mem.tc);
    if (ctx.C.tcP && ctx.C.tcP.sc === mxSc) return ctx.C.tcP.p;
    const sc2 = mxSc,
      p = fetch(
        "/api/map/time-cells" +
          (sc2 !== "all" ? "?scope=" + encodeURIComponent(sc2) : ""),
        { credentials: "same-origin" },
      )
        .then((r) => (r.ok ? r.json() : null))
        .then((d) => {
          if (!d) return null;
          const rs = d.rows || [],
            n = rs.length,
            day = new Int32Array(n),
            cell = new Int32Array(n),
            cnt = new Int32Array(n);
          for (let i = 0; i < n; i++) {
            day[i] = rs[i][0];
            cell[i] = rs[i][1];
            cnt[i] = rs[i][2];
          }
          const T = {
            sc: sc2,
            cells: d.cells || [],
            day,
            cell,
            cnt,
            ds: d.day_seconds || 86400,
          };
          if (mxSc === sc2) ctx.mem.tc = T;
          return T;
        })
        .catch(() => null);
    ctx.C.tcP = { sc: sc2, p };
    p.then(() => {
      ctx.C.tcP && ctx.C.tcP.p === p && (ctx.C.tcP = null);
    });
    return p;
  }
function tcCells(T, w) {
    const d0 = Math.floor(Date.parse(w.f) / 1e3 / T.ds),
      d1 = Math.ceil(Date.parse(w.t) / 1e3 / T.ds),
      N = T.day.length;
    let lo2 = 0,
      hi = N;
    while (lo2 < hi) {
      const mid = (lo2 + hi) >> 1;
      if (T.day[mid] < d0) lo2 = mid + 1;
      else hi = mid;
    }
    const acc =
      ctx.C.tcAcc && ctx.C.tcAcc.length === T.cells.length
        ? ctx.C.tcAcc.fill(0)
        : (ctx.C.tcAcc = new Int32Array(T.cells.length));
    for (let i = lo2; i < N && T.day[i] < d1; i++) acc[T.cell[i]] += T.cnt[i];
    let out = [];
    for (let j = 0; j < acc.length; j++)
      if (acc[j]) out.push([T.cells[j][0], T.cells[j][1], acc[j]]);
    if (out.length > 1500) {
      out.sort((a, b2) => b2[2] - a[2]);
      out.length = 1500;
    }
    return out;
  }
function tcShow(w, final) {
    const T = ctx.mem.tc && ctx.mem.tc.sc === mxSc ? ctx.mem.tc : null,
      m = ctx.C.map;
    if (!T || !m) return false;
    const cs = tcCells(T, w);
    ctx.C.cells = cs;
    ctx.C.cellTk = "~";
    let hx = 1;
    for (const c of cs) c[2] > hx && (hx = c[2]);
    ctx.C.data.hmax = hx;
    const geo = mxCellsGeo(cs);
    ctx.C.data.cells = geo;
    if (m.getSource("mx-cells")) mxHeatSwap(m, ctx.C.data, geo, hx);
    ctx.updApprox();
    const now = performance.now();
    if (cs.length && (final || now - (ctx.C.tcLook || 0) > 280)) {
      ctx.C.tcLook = now;
      let band = null;
      try {
        const cv = m.getCanvas().getBoundingClientRect(),
          card = document.querySelector(".mx-time"),
          sh2 = ctx.sheetR.current;
        band = {
          top:
            (card ? card.getBoundingClientRect().bottom : cv.top) + 14 - cv.top,
          bot:
            (sh2 && !ctx.deskR.current
              ? sh2.getBoundingClientRect().top
              : cv.bottom) -
            14 -
            cv.top,
        };
      } catch { /* 의도: 지도·WebGL 객체가 이미 정리된 뒤에 불려도 무시 */ }
      ctx.C.lookZ = mxTrkLook(
        m,
        {
          xy: cs.map((c) => [c[1], c[0]]),
          pts: cs.map((c) => [c[0], c[1], 0, c[2]]),
        },
        matchMedia("(prefers-reduced-motion: reduce)").matches,
        band,
      );
    }
    return true;
  }
function setTimeWin(w, final) {
    ctx.C.tw = w;
    ctx.C.data.twOn = !!w;
    ctx.C.data.hOp = w ? 0.4 : 0.86;
    {
      const m = ctx.C.map;
      if (m && m.getLayer("mx-heat")) {
        const fl = MX_HEAT[ctx.C.data.hf || 0][1];
        try {
          mxHeatAll(m, "heatmap-opacity-transition", {
            duration: w ? 0 : 220,
            delay: 0,
          });
          m.setPaintProperty(fl, "heatmap-opacity", ctx.C.data.hOp);
        } catch { /* 의도: 지도·WebGL 객체가 이미 정리된 뒤에 불려도 무시 */ }
      }
    }
    ctx.C.twFin = final;
    let local = false;
    if (w) {
      local = tcShow(w, final);
      local ||
        tcLoad().then((t) => {
          t && ctx.C.tw && ctx.C.map && tcShow(ctx.C.tw, ctx.C.twFin);
        });
    } else ctx.C.cellTk = "~";
    const F = ctx.C.feeds;
    if (!F) return;
    F.cells.reset();
    F.photos.reset();
    ctx.bodyR.current && (ctx.bodyR.current.scrollTop = 0);
    if (final) {
      F.cells.end();
      F.photos.end();
      w && fitTime(w);
    } else {
      local || (F.cells.move(), F.photos.move());
      ctx.setList((c) => (c.pending ? c : { ...c, pending: true }));
    }
  }
function fitTime(w) {
    ctx.mem.world
      .run({
        west: -180,
        south: -85,
        east: 180,
        north: 85,
        zoom: 3,
        limit: 4e3,
        t_from: w.f,
        t_to: w.t,
      })
      .p.then((d) => {
        if (ctx.C.tw !== w || !ctx.C.map) return;
        const cs = d.cells || [];
        if (!cs.length) {
          ctx.toast(
            "이 시간대에는 위치가 있는 사진이 없어요",
          );
          return;
        }
        const v = ctx.view();
        let tot = 0,
          inV = 0;
        for (const c of cs) {
          tot += c[2];
          v && mxInView(c[0], c[1], v) && (inV += c[2]);
        }
        if (inV >= tot * 0.5) return;
        ctx.setLoc(null);
        ctx.fitMain(true, false, cs);
      })
      .catch((e) => noted("지도 보이는 범위 확인", e));
  }
  return { twKey, twQ, setTimeWin, tcLoad };
}

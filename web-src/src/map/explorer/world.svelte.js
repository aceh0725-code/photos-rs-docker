// 지도 처음 맞추기: 세계 자료 받기, 첫 화면 맞추기, 오프라인 바탕 지도로 바꾸기·다시 시도 (MapExplorer.svelte 에서 나눔, FE-3).
import { MX } from "../../lib/core/map-core.js";
import { mxStyleOnline, mxStyleOffline } from "../../lib/core/map-style.js";

/** @param {any} ctx Main.svelte 의 상태를 읽고 쓰는 묶음 (Main 의 ctx) */
export function useWorld(ctx) {
const ready = { current: null };
function loadWorld() {
    return ctx.mem.world
      .run({
        west: -180,
        south: -85,
        east: 180,
        north: 85,
        zoom: 3,
        limit: 4e3,
      })
      .p.then((d) => {
        ctx.C.world = d.cells || [];
        ctx.setEmpty(ctx.C.world.length === 0);
        return ctx.C.world;
      })
      .catch(() => (ctx.C.world = null));
  }
function fitMain(anim, all, src, capZ) {
    const go = (w) => {
      if (!w || !w.length || !ctx.C.map) return;
      const s = [...w].sort((a, c) => c[2] - a[2]),
        tot = s.reduce((a, c) => a + c[2], 0);
      let acc = 0,
        la0 = 90,
        la1 = -90,
        lo0 = 180,
        lo1 = -180;
      for (const c of s) {
        la0 = Math.min(la0, c[0]);
        la1 = Math.max(la1, c[0]);
        lo0 = Math.min(lo0, c[1]);
        lo1 = Math.max(lo1, c[1]);
        acc += c[2];
        if (!all && acc >= tot * 0.85) break;
      }
      const pad = 0.25;
      ctx.C.fitted = true;
      ctx.C.map.fitBounds(
        [
          [lo0 - pad, la0 - pad],
          [lo1 + pad, la1 + pad],
        ],
        {
          padding: 40,
          maxZoom:
            capZ != null ? Math.min(MX.startMaxZoom, capZ) : MX.startMaxZoom,
          duration: anim ? 600 : 0,
        },
      );
    };
    src ? go(src) : ctx.C.world ? go(ctx.C.world) : loadWorld().then(go);
  }
function toOffline() {
    if (!ctx.C.map || ctx.C.base === "offline") return;
    clearTimeout(ctx.C.baseT);
    ctx.C.base = "offline";
    ctx.setBase("offline");
    ctx.C.map.setStyle(mxStyleOffline(ctx.C.P), { diff: false });
  }
function retryBase() {
    if (!ctx.C.map || !ctx.C.cfg || !ctx.C.cfg.tiles) {
      ctx.toast(
        "외부 지도 바탕이 꺼져 있어요 (MAP_TILES_URL)",
      );
      return;
    }
    ctx.C.base = "online";
    ctx.C.baseOk = false;
    ctx.C.baseFails = 0;
    ctx.setBase("online");
    ctx.C.map.setStyle(mxStyleOnline(ctx.C.cfg, ctx.C.P), { diff: false });
    clearTimeout(ctx.C.baseT);
    ctx.C.baseT = setTimeout(() => {
      if (ctx.C.base === "online" && !ctx.C.baseOk) toOffline();
    }, MX.baseTimeout);
  }
  return { ready, loadWorld, fitMain, toOffline };
}

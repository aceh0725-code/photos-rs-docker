// 지도 자료 흐름: 칸(cells)·사진 목록 받기를 만들고, 지도를 움직이는 동안과 멈춘 뒤에 다시 받기 (MapExplorer.svelte 에서 나눔, FE-3).
import { gxRegion } from "../../lib/core/geo.js";
import { MX, mxPhotoBox, mxHeatZ, mxHeatR, mxLevel, mxCellBox, mxInside, mxInView } from "../../lib/core/map-core.js";
import { mxSc, MxFeed, mxCellsSave } from "../../lib/core/map-data.js";
import { mxHeatAll, mxHeatSwap } from "../../lib/core/map-heat.js";
import { mxCellsGeo } from "../../lib/core/map-country.js";

/** @param {any} ctx Main.svelte 의 상태를 읽고 쓰는 묶음 (Main 의 ctx) */
export function useFeeds(ctx) {
function makeFeeds() {
    const cellLimit =
      Math.min(window.innerWidth, window.innerHeight) < 500
        ? MX.cellsLimitSmall
        : MX.cellsLimit;
    const cells = new MxFeed(
      ctx.mem.cells,
      MX.cellMs,
      (final, force) => {
        const v = ctx.view();
        if (!v) return null;
        const lv = mxLevel(mxHeatZ(v.z), ctx.C.cfg);
        if (
          !force &&
          !ctx.C.stale &&
          lv === ctx.C.cellLv &&
          ctx.C.cellTk === ctx.twKey() &&
          mxInside(v, ctx.C.cellBox)
        ) {
          ctx.updApprox(v);
          return null;
        }
        const bx = mxCellBox(v, lv);
        return {
          q: { ...bx, zoom: mxHeatZ(v.z), limit: cellLimit, ...ctx.twQ() },
          lv,
          bx,
          tk: ctx.twKey(),
        };
      },
      (d, r) => {
        ctx.C.cells = d.cells || [];
        ctx.C.cellLv = r.lv;
        ctx.C.cellBox = r.bx;
        ctx.C.cellTk = r.tk;
        let hx = 1;
        for (const c of ctx.C.cells) c[2] > hx && (hx = c[2]);
        ctx.C.data.hmax = hx;
        const geo = mxCellsGeo(ctx.C.cells);
        ctx.C.data.cells = geo;
        // 거른 칸(태그·앨범)은 다음에 지도를 열 때 쓰지 않는다
        if (!ctx.C.fl) ctx.mem.cellsData = { cells: ctx.C.cells, lv: r.lv, bx: r.bx, sc: mxSc };
        ctx.C.stale = false;
        !ctx.C.tw && !ctx.C.fl && mxCellsSave(ctx.mem.cellsData);
        const m = ctx.C.map;
        if (m && m.getSource("mx-cells")) mxHeatSwap(m, ctx.C.data, geo, hx);
        {
          const hf = Math.min(
            2.2,
            1 /
              Math.max(
                0.45,
                Math.cos((((r.bx.south + r.bx.north) / 2) * Math.PI) / 180),
              ),
          );
          if (
            m &&
            m.getLayer("mx-heat") &&
            Math.abs(hf - (ctx.C.data.heatF || 1)) > 0.04
          ) {
            ctx.C.data.heatF = hf;
            mxHeatAll(m, "heatmap-radius", mxHeatR(hf));
          }
        }
        ctx.updApprox();
        ctx.onCells && ctx.onCells();
      },
      () => {},
    );
    const photos = new MxFeed(
      ctx.mem.photos,
      MX.photoMs,
      () => {
        const L = ctx.locR.current;
        if (L)
          return {
            q: { ...L.box, limit: MX.photosFirst, ...ctx.twQ() },
            loc: true,
          };
        const v = ctx.view();
        return v
          ? { q: { ...mxPhotoBox(v), limit: MX.photosFirst, ...ctx.twQ() } }
          : null;
      },
      (d, r) => {
        const key = ctx.mem.photos.key(r.q);
        if (ctx.C.moving && !(d.items || []).length && ctx.listR.current.items.length) {
          ctx.C.feeds.photos.applied = "";
          return;
        }
        ctx.setList((c) => {
          const items = d.items || [];
          if (
            c.key === key &&
            !c.pending &&
            c.items.length === items.length &&
            c.items.every((x, i) => x.id === items[i].id)
          )
            return c;
          return {
            key,
            q: r.q,
            items,
            hasMore: !!d.has_more,
            cursor: d.next_cursor || null,
            pending: false,
            error: null,
          };
        });
      },
      (e) =>
        ctx.setList((c) => ({
          ...c,
          pending: false,
          error: e && e.status === 401 ? "auth" : "fail",
        })),
    );
    return { cells, photos };
  }
function onMove() {
    if (!ctx.C.feeds) return;
    ctx.C.feeds.cells.move();
    ctx.C.feeds.photos.move();
    ctx.setList((c) => (c.pending ? c : { ...c, pending: true }));
  }
function onEnd() {
    if (!ctx.C.feeds) return;
    ctx.C.feeds.cells.end();
    ctx.C.feeds.photos.end();
    const v = ctx.view();
    if (v) {
      ctx.mem.view = {
        c: [ctx.C.map.getCenter().lng, ctx.C.map.getCenter().lat],
        z: ctx.C.map.getZoom(),
      };
      ctx.setRegion(v.z >= 5 ? gxRegion(v.cy, v.cx) || "" : "");
      const L = ctx.locR.current;
      if (L && !L.trip && !mxInView(L.lat, L.lon, v)) ctx.setLoc(null);
    }
    if (v || ctx.locR.current) {
      const k = ctx.mem.photos.key({
        ...(ctx.locR.current ? ctx.locR.current.box : mxPhotoBox(v)),
        limit: MX.photosFirst,
        ...ctx.twQ(),
      });
      ctx.setList((c) => (c.pending && c.key === k ? { ...c, pending: false } : c));
    }
  }
  return { makeFeeds, onMove, onEnd };
}

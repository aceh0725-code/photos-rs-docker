// 멀리 끌어 내린 자리의 사진 목록(섬)을 미리 받는다: 받아 둔 전체 목록(tlindex)이 있으면 거기서, 없으면 서버에서 (Main.svelte 에서 나눔, FE-3).
import { noted } from "../lib/core/safe.js";
import { untrack } from "svelte";
import { apiFetch } from "../lib/core/net.js";
import { tlIndexSlice } from "../lib/tlindex.js";

/** @param {any} ctx Main.svelte 의 상태를 읽고 쓰는 묶음 (Main 의 ctx) */
export function useIslands(ctx) {
  $effect(() => {
    const de = ctx.N.hasNextPage,
      mid = ctx.gxMid,
      Q = ctx.q,
      TL = ctx.T.length,
      sc = ctx.gxSc,
      data = ctx.N.data;
    ctx.gxIl;
    if (!de || mid < 0 || mid < Q.real || !Q.n) return;
    const rw0 = Q.rows[mid];
    let g2 = rw0 && rw0.kind === "skel" ? rw0.base : TL + (mid - Q.real) * Q.n;
    if (g2 - TL < 400) return;
    const mo = data?.pages?.[0]?.months;
    if (!mo || !mo.length) return;
    // 0.82.2: 화면 가운데가 섬 안이어도, 위로 올라가다 섬의 앞쪽 가장자리에 가까워지면 그 앞 자리를 미리 받는다.
    // 예전에는 가운데 줄이 섬 밖으로 나가야 받기 시작해서, 위로 올라갈 때 화면 윗부분이 받아질 때까지(느린 NAS 는 수 초) 빈 칸으로 보였다.
    // (아래쪽은 아래 "이어 받기" 가 Q.n*40 앞에서 미리 받는다)
    {
      const here = ctx.gxIsR.find((I) => g2 >= I.start && g2 < I.start + I.items.length);
      const gt = g2 - Q.n * 40;
      if (here && gt < here.start && gt - TL >= 400 && !ctx.gxIsR.some((I) => gt >= I.start && gt < I.start + I.items.length)) g2 = gt;
    }
    // 미리 받아 둔 목록에 있으면 서버에 묻지 않고 바로 (기다림 없이)
    {
      const isl = ctx.gxIsR, key = sc + "|" + ctx.gxMs;
      let inside = null;
      for (const I of isl) if (g2 >= I.start && g2 < I.start + I.items.length) inside = I;
      if (inside) {
        if (!inside.end && inside.start + inside.items.length - g2 < Q.n * 40) {
          const more = tlIndexSlice(key, inside.start + inside.items.length, inside.start + inside.items.length + 600);
          if (more && more.items.length) {
            inside.items.push(...more.items);
            inside.end = more.end;
            inside.next = more.next;
            untrack(() => ctx.gxIl++);
            return;
          }
        }
      } else {
        const hit = tlIndexSlice(key, g2 - 300, g2 + 600);
        // g2 가 실제로 들어 있어야 한다 (아니면 섬만 쌓이고 계속 다시 돈다)
        if (hit && hit.start <= g2 && hit.start + hit.items.length > g2) {
          isl.push({ start: hit.start, items: hit.items, next: hit.next, end: hit.end });
          isl.length > 8 && isl.shift();
          untrack(() => ctx.gxIl++);
          return;
        }
      }
    }
    const t = setTimeout(async () => {
      if (ctx.gxIbusy) return;
      const isl = ctx.gxIsR;
      let cont = null;
      for (const I of isl) {
        if (g2 >= I.start && g2 < I.start + I.items.length) {
          if (I.next && I.start + I.items.length - g2 < Q.n * 40) cont = I;
          else return;
          break;
        }
      }
      let mi = -1,
        ms = 0,
        cum = 0,
        off = 0;
      if (!cont) {
        for (let x = 0; x < mo.length; x++) {
          if (g2 < cum + mo[x][1]) {
            mi = x;
            ms = cum;
            break;
          }
          cum += mo[x][1];
        }
        if (mi < 0) return;
        // 0.82.2: 앞 150 → 300, 400장 → 500장(서버 한도): 앞뒤 여유를 늘려 위로도 아래로도 빈 칸이 덜 보이게
        off = Math.max(0, g2 - ms - 300);
      }
      const p2 = new URLSearchParams({ limit: cont ? "300" : "500" });
      sc && sc !== "all" && p2.set("scope", sc);
      if (cont) p2.set("cursor", cont.next);
      else {
        p2.set("month", mo[mi][0]);
        off > 0 && p2.set("skip", String(off));
        p2.set("focus", String(Math.min(500, g2 - ms - off)));
      }
      ctx.gxIbusy = true;
      try {
        const r = await apiFetch("/api/timeline?" + p2);
        if (cont) {
          // 기다리는 사이 미리 받아 둔 목록으로 이미 이어졌으면 버린다 (겹치지 않게)
          if (cont.next !== p2.get("cursor")) return;
          cont.items.push(...r.items);
          cont.next = r.next_cursor;
        } else {
          isl.push({ start: ms + off, items: r.items, next: r.next_cursor });
          isl.length > 8 && isl.shift();
        }
        ctx.gxIl++;
      } catch (e) { noted("타임라인 이어 받기", e); } finally {
        ctx.gxIbusy = false;
        ctx.gxIl++;
      }
    }, 50);
    return () => clearTimeout(t);
  });
}

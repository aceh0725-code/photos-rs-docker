// 다른 화면(지도·폴더)으로 건너뛰기와 뒤로 가기로 돌아오기, 새로고침 신호 (Main.svelte 에서 나눔, FE-3).
import { sh } from "../lib/core/shared.js";
import { apiFetch } from "../lib/core/net.js";
import { gxScope } from "../lib/core/session.js";
import { gxCloseViewers } from "../lib/core/nav.js";
import { fxMem } from "../lib/core/folders.js";
import { axMem } from "../lib/core/albums.js";
import { rcMem } from "../lib/core/discover.js";
import { closeOnBack } from "../lib/hooks.svelte.js";

/** @param {any} ctx Main.svelte 의 상태를 읽고 쓰는 묶음 (Main 의 ctx) */
export function useJumps(ctx) {
  // ---- jumps from other screens (map / folder)
  let gxRet = null,
    gxTog = 0;
  const gxGo = (la, lo2) => {
    sh.gxMapTarget = { lat: la, lon: lo2, t: Date.now() };
    gxRet =
      ctx.gxTab === "timeline"
        ? ctx.vk != null
          ? { tab: "timeline", k: ctx.vk }
          : null
        : ctx.gxTab === "map"
          ? null
          : { tab: ctx.gxTab, stack: ctx.gxTab === "folder" && fxMem.stack ? fxMem.stack.slice() : null };
    ctx.gxHide = false;
    const go = () => {
      const L = sh.gxLy;
      let n = 0;
      const settle = () => {
        if (((L && (L.pend > 0 || L.ign > 0)) || sh.gxBackPending > 0) && n++ < 40) setTimeout(settle, 60);
        else ctx.gxSetTab("map");
      };
      settle();
    };
    if (!gxCloseViewers(() => setTimeout(go, 60))) {
      if (ctx.vk != null) {
        ctx.closeV();
        setTimeout(go, 140);
      } else go();
    }
  };
  $effect(() => {
    sh.gxGoMap = (a2, c) => gxGo(a2, c);
    return () => {
      sh.gxGoMap = null;
    };
  });
  $effect(() => {
    const f2 = () => {
      fxMem.cache.clear();
      fxMem.stats.clear();
      axMem.list = null;
      axMem.det.clear();
      rcMem.cards = null;
      rcMem.seed = Math.random();
      ctx.gxRk++;
      ctx.gxTab === "timeline" && ctx.N.refetch();
    };
    window.addEventListener("gx:refresh", f2);
    return () => window.removeEventListener("gx:refresh", f2);
  });
  const gxGoF = (id) => {
    const prev = fxMem.stack ? fxMem.stack.slice() : null;
    apiFetch(`/api/folders/${id}/contents?limit=1&show=folders`)
      .then((r) => {
        const c = r.breadcrumbs || [];
        fxMem.stack = (c.length > 1 && c[0].entry ? c.slice(1) : c).map((x) => x.id);
        fxMem.q = "";
        fxMem.stackScope = gxScope();
        fxMem.jump = true;
        gxRet = ctx.gxTab === "timeline" ? (ctx.vk != null ? { tab: "timeline", k: ctx.vk } : null) : { tab: ctx.gxTab, stack: ctx.gxTab === "folder" ? prev : null };
        ctx.gxHide = false;
        const go = () => {
          if (ctx.gxTab === "folder") {
            gxTog = 1;
            ctx.gxTab = "timeline";
            setTimeout(() => (ctx.gxTab = "folder"), 220);
          } else ctx.gxSetTab("folder");
        };
        gxCloseViewers(() => setTimeout(go, 60)) || go();
      })
      .catch(() => ctx.gxSoon("폴더를 열지 못했어요"));
  };
  $effect(() => {
    sh.gxGoFolder = (a2) => gxGoF(a2);
    return () => {
      sh.gxGoFolder = null;
    };
  });
  closeOnBack(
    () => ctx.gxTab !== "timeline",
    () => {
      const r = gxRet;
      gxRet = null;
      if (r && r.tab && r.tab !== "timeline") {
        if (r.stack) {
          fxMem.stack = r.stack;
          fxMem.jump = true;
        }
        if (r.tab === ctx.gxTab) {
          gxTog = 1;
          ctx.gxTab = "timeline";
          setTimeout(() => (ctx.gxTab = r.tab), 220);
        } else ctx.gxSetTab(r.tab);
        return;
      }
      // 0.86.1: 앨범 탭의 바로가기(폴더·즐겨찾기·최근 추가)와 지도의 발견은 뒤로 가면 그 탭으로
      const up = { folder: "album", fav: "album", recent: "album", discover: "map" }[ctx.gxTab];
      if (up) {
        ctx.gxSetTab(up);
        return;
      }
      ctx.gxTab = "timeline";
      if (r && r.k != null) {
        const de = document.documentElement;
        de.classList.add("gx-vret");
        setTimeout(() => {
          ctx.openV(r.k);
          setTimeout(() => de.classList.remove("gx-vret"), 350);
        }, 200);
      }
    },
  );
  $effect(() => {
    if (ctx.gxTab === "timeline") gxTog || (gxRet = null);
    else gxTog = 0;
  });
  $effect(() => {
    ctx.gxMp = ctx.gxTab === "map" || ctx.gxTab === "folder";
  });
}

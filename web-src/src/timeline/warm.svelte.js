// 보기 범위(전체/개인/공유) 바꾸기와, 첫 목록이 뜬 뒤 쉬는 시간에 다른 화면 자료를 미리 받기 (Main.svelte 에서 나눔, FE-3).
import { sh } from "../lib/core/shared.js";
import { untrack } from "svelte";
import { gxIdle } from "../lib/core/idle.js";
import { fxRestore, fxWarm } from "../lib/core/folders.js";
import { axWarm } from "../lib/core/albums.js";
import { dxWarm } from "../lib/core/discover.js";
import { mxSetScope, mxWarm } from "../lib/core/map-data.js";
import { hasTimeline, prefetchTimeline } from "../lib/timeline.svelte.js";

/** @param {any} ctx Main.svelte 의 상태를 읽고 쓰는 묶음 (Main 의 ctx) */
export function useScopeAndWarm(ctx) {
  $effect(() => {
    sh.gxSetScope = (v) => {
      const M = {
        all: "전체 사진 · 개인 폴더와 공유 폴더를 모두 보여줘요",
        personal: "개인 사진 · 내 개인 폴더의 사진만 보여줘요",
        shared: "공유 사진 · 공유 폴더의 사진만 보여줘요",
        keys: "보이는 폴더를 바꿨어요 · 켠 폴더의 사진만 보여줘요",
      };
      try {
        localStorage.setItem("gx.scope", v);
        localStorage.removeItem("gx.tl");
        localStorage.removeItem("gx.map");
      } catch { /* 의도: 저장소를 쓸 수 없는 환경(사생활 보호 모드 등)이면 건너뜀 */ }
      mxSetScope(v);
      ctx.gxSc = v;
      ctx.gxMenu = false;
      try {
        const s = document.querySelector("[data-testid=scroller]");
        s && (s.scrollTop = 0);
      } catch { /* 의도: 브라우저가 그 기능을 지원하지 않거나 허용하지 않으면 건너뜀 */ }
      ctx.gxN = M[v] || (String(v).indexOf("keys:") === 0 ? M.keys : M.all);
      clearTimeout(ctx.gxTm);
      ctx.gxTm = setTimeout(() => (ctx.gxN = null), 3200);
    };
    return () => {
      sh.gxSetScope = null;
    };
  });
  // 첫 목록이 뜨면 쉬는 시간에 다른 탭 화면 코드를 미리 받아 둔다 (처음 누를 때 기다리지 않게)
  $effect(() => {
    if (ctx.N.isPending) return;
    return untrack(() =>
      gxIdle(() => {
        for (const k of ["folder", "album", "discover", "map", "settings"]) ctx.loadTab(k);
      }, 2e3),
    );
  });
  // warm the other scopes and screens once the first page is in
  $effect(() => {
    const sc = ctx.gxSc;
    if (ctx.N.isPending) return;
    return untrack(() =>
      gxIdle(() => {
        // 0.81.0: 범위 고르기는 설정의 "보이는 폴더"로 옮겨 자주 바꾸지 않는다. 지금 범위만 미리 받는다.
        !hasTimeline(sc) && prefetchTimeline(sc);
      }, 8e3),
    );
  });
  $effect(() => {
    const sc = ctx.gxSc;
    if (ctx.N.isPending) return;
    return untrack(() =>
      gxIdle(() => {
        try {
          fxRestore(ctx.i.account);
          fxWarm(sc);
          gxIdle(() => mxWarm(ctx.i.account, sc), 6e3);
          gxIdle(() => axWarm(), 9e3);
          // 0.82.0: 발견 탭의 기록 카드·홈 요약·앞쪽 대표 사진 몇 장 (처음 열 때 기다리지 않게)
          gxIdle(() => dxWarm(sc), 4e3);
        } catch { /* 의도: 미리 받기·보정 실패는 다음 기회에 다시 한다 */ }
      }, 1e4),
    );
  });
}

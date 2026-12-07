<script>
  import EmptyArt from "./ui/EmptyArt.svelte";
  import { sh } from "./lib/core/shared.js";
  import { noted } from "./lib/core/safe.js";
  // Main app: header with avatar menu, timeline grid, scrub bar,
  // tabs (timeline / discover / folder / map / album), viewer, settings.
  import { untrack, onDestroy, flushSync } from "svelte";
  import { Virtualizer, observeElementRect, observeElementOffset, elementScroll } from "@tanstack/virtual-core";
  import { apiFetch } from "./lib/core/net.js";
  import { thumbSizeFor, layoutRows, gxGeLay, gxGeOn } from "./lib/core/geometry.js";
  import { GRID_GAP, SECTION_HEADER_H, TIMELINE_REFETCH_MS, savedColumns, COLUMNS_KEY } from "./lib/core/grid.js";
  import { gridColumnSteps } from "./lib/core/layout.js";
  import { GXV, gxVerCheck, gxApplyVer } from "./lib/core/version.js";
  import { gxInit, gxScope, gxTabSwitch } from "./lib/core/session.js";
  import { gxIdle } from "./lib/core/idle.js";
  import { gxLy } from "./lib/core/backstack.js";
  import { fxMem } from "./lib/core/folders.js";
  import { mxPrefetch } from "./lib/core/map-core.js";
  import { TimelineQuery } from "./lib/timeline.svelte.js";
  import { tlIndexStart, tlIndexStop } from "./lib/tlindex.js";
  import { closeOnBack, observeWidth } from "./lib/hooks.svelte.js";
  import Skel from "./ui/Skel.svelte";
  import NavTabs from "./ui/NavTabs.svelte";
  import Thumb from "./ui/Thumb.svelte";
  import Viewer from "./viewer/Viewer.svelte";
  import AxHost from "./albums/AxHost.svelte";
  import { bar } from "./lib/bar.svelte.js";
  import AvImg from "./ui/AvImg.svelte";
  import NewPhotosPill from "./ui/NewPhotosPill.svelte";
  import GxSearch from "./ui/GxSearch.svelte";
  import GxFavs from "./ui/GxFavs.svelte";
  import { notice } from "./lib/snack.js";
  import { useLayoutAnchor } from "./timeline/anchor.svelte.js";
  import { useIslands } from "./timeline/islands.svelte.js";
  import { useScroll } from "./timeline/scroll.svelte.js";
  import { useScopeAndWarm } from "./timeline/warm.svelte.js";
  import { useZoom } from "./timeline/zoom.svelte.js";
  import { useJumps } from "./timeline/jumps.svelte.js";
  import { usePinchEngine } from "./timeline/pinch-engine.svelte.js";

  // 탭 화면은 처음 열 때(또는 첫 목록이 뜬 직후 쉬는 시간에) 내려받는다: 첫 화면(타임라인)에 필요 없는 코드를 처음 번들에서 뺀다.
  const TAB_LOADERS = {
    map: () => import("./map/MapExplorer.svelte"),
    folder: () => import("./folders/Folders.svelte"),
    album: () => import("./albums/Albums.svelte"),
    discover: () => import("./discover/Discover.svelte"),
    settings: () => import("./settings/Settings.svelte"),
  };
  let Tabs = $state.raw({});
  const tabLoading = {};
  function loadTab(k) {
    if (Tabs[k]) return Promise.resolve();
    return (tabLoading[k] ||= TAB_LOADERS[k]().then(
      (m) => {
        Tabs = { ...Tabs, [k]: m.default };
      },
      () => {
        delete tabLoading[k];
      },
    ));
  }
  // 화면 전환은 그 화면 코드가 이미 와 있을 때 예전과 똑같이 바로 한다. 아직이면 다 받은 뒤에 한다.
  const whenTab = (k, go) => (Tabs[k] || !TAB_LOADERS[k] ? go() : loadTab(k).then(go));

  let { session: i, onLogout: u } = $props();
  sh.gxA = i.account;

  let cols = $state(savedColumns());
  let f = null; // scroller
  let width = $state(0);
  let sbOn = $state(false);
  let sbT;
  onDestroy(() => clearTimeout(sbT));

  // ---- viewer open/close with history (state {galleryViewer:true})
  let vk = $state(null);
  const pushed = { current: false, bk: 0 };
  $effect(() => {
    function J() {
      pushed.bk = 0;
      if (gxLy.hit) {
        gxLy.hit = 0;
        return;
      }
      const w = pushed.current;
      pushed.current = false;
      if (w && !sh.gxVClosing && sh.gxVAnim && sh.gxVAnim()) return;
      vk = null;
    }
    window.addEventListener("popstate", J);
    return () => window.removeEventListener("popstate", J);
  });
  function openV(J) {
    if (!pushed.current) {
      window.history.pushState({ galleryViewer: true }, "");
      pushed.current = true;
    }
    vk = J;
  }
  function closeV() {
    if (pushed.current) {
      if (pushed.bk && Date.now() - pushed.bk < 700) return;
      pushed.bk = Date.now();
      window.history.back();
    } else vk = null;
  }

  let gxSc = $state(gxScope());
  let gxVm = $state(false);
  let gxMp = $state(false);
  const N = new TimelineQuery();
  N.use(gxSc, gxInit(i.account));
  $effect(() => {
    const sc = gxSc;
    untrack(() => N.use(sc));
  });
  const T = $derived(N.data?.pages.flatMap((J) => J.items) ?? []);
  const A = $derived(N.data?.pages.slice(0, 3).some((J) => !J.complete) ?? false);
  $effect(() => {
    N.dataUpdatedAt;
    if (!A || N.isFetching || gxMp) return;
    const J = setTimeout(() => void N.refetch(), TIMELINE_REFETCH_MS);
    return () => clearTimeout(J);
  });

  let gxIn = null;
  let gxFd = null;
  let gxPin = $state(false);
  let gxColP = null;
  let gxSet = $state(false);
  let gxLive = $state(null);
  let gxTab = $state("timeline");
  let gxCols = 4;
  let gxHR = 64,
    gxDR = 0;
  let gxAnc = null;
  let gxDr = null;
  let gxVl = { y: 0, t: 0 };
  const gxPf = new Map();
  let gxPz = 0;
  let gxSnap = null;
  let gxPill = null;
  let gxH = $state(64);
  let gxHd = null;
  let gxLast = 0;
  let gxHide = $state(false);
  let gxRk = $state(0);
  let gxPzE = null;

  try {
    localStorage.removeItem("gx.imm");
    document.fullscreenElement && document.exitFullscreen().catch(() => { /* 의도: 전체 화면을 이미 빠져나왔으면 무시 */ });
  } catch { /* 의도: 저장소를 쓸 수 없는 환경(사생활 보호 모드 등)이면 건너뜀 */ }
  $effect(() => {
    // 내용이 시작하는 높이: 예전 머리글 높이(64px + 위쪽 안전 영역)를 재는 보이지 않는 자리
    gxHide;
    gxMenu;
    gxTab;
    const e = gxHd;
    e && e.offsetHeight && e.offsetHeight !== untrack(() => gxH) && (gxH = e.offsetHeight);
  });

  // ---- islands: pages fetched around a far scroll position before the cursor reaches them
  let gxIvR = $state.raw([]);
  const gxIsR = [];
  let gxIl = $state(0);
  let gxIbusy = false;
  const gxMs = $derived((N.data?.pages?.[0]?.months || []).map((m2) => m2[0] + ":" + m2[1]).join(","));
  $effect(() => {
    gxSc;
    gxMs;
    gxIsR.length = 0;
    // 크게보기가 쓰는 목록(gxIvR)은 비우지 않는다: 같은 배열을 그 자리에서 비우면 열려 있는 크게보기의
    // 앞뒤 사진이 사라져 넘기기가 안 되거나 닫혀 버렸다 (멀리 내려가 연 예전 사진에서). 새로 열 때 새 배열로 바뀐다.
    untrack(() => gxIl++);
  });

  // 사진 목록을 한가할 때 끝까지 받아 두기 (lib/tlindex.js)
  $effect(() => {
    const sc = gxSc, key = sc + "|" + gxMs, data = N.data;
    if (!data || !gxMs) return;
    const last = data.pages[data.pages.length - 1];
    if (!last || last.next_cursor == null) return;
    const base = untrack(() => T.length), cur = last.next_cursor;
    const t = setTimeout(() => tlIndexStart(key, base, cur, sc), 3000);
    return () => clearTimeout(t);
  });
  onDestroy(tlIndexStop);

  // ---- layout
  const q = $derived.by(() => {
    const d = width,
      l = cols;
    if (!(d > 0)) return { rows: [], cellWidth: 0, real: 0, n: 0 };
    let n = l,
      w = d;
    if (gxLive != null) {
      n = Math.max(3, Math.min(7, Math.ceil((d + GRID_GAP) / (gxLive + GRID_GAP) - 1e-4)));
      w = n * gxLive + (n - 1) * GRID_GAP;
    }
    const ge = gxLive == null ? gxGeLay(T, n, w, i.timezone, gxSc) : null,
      r = ge || layoutRows(T, { columns: n, width: w, gap: GRID_GAP, timeZone: i.timezone, headerHeight: SECTION_HEADER_H, nobig: gxLive != null }),
      rows = r.rows.slice(),
      real = rows.length,
      tot = Math.max(N.data?.pages?.[0]?.total ?? T.length, T.length);
    if (N.hasNextPage && tot > T.length) {
      const per = r.cellWidth,
        k2 = Math.ceil((tot - T.length) / n);
      const tb = sh.GxGE && sh.GxGE.tailBands ? sh.GxGE.tailBands(n, tot - T.length, r.cellWidth, GRID_GAP) : null;
      if (tb)
        tb.forEach((bd) =>
          rows.push({ kind: "skel", key: bd.key, base: T.length + bd.base, height: bd.height, n: bd.n, w: r.cellWidth, cells: bd.cells, label: rows[real - 1]?.label }),
        );
      else
        for (let x = 0; x < k2; x++)
          rows.push({
            kind: "skel",
            key: "s:" + x,
            base: T.length + x * n,
            height: Math.floor(per) + GRID_GAP,
            n: x === k2 - 1 ? tot - T.length - (k2 - 1) * n || n : n,
            w: per,
            label: rows[real - 1]?.label,
          });
    }
    return { rows, cellWidth: r.cellWidth, real, n, ge: !!ge };
  });

  // ---- virtualizer (TanStack virtual)
  let vtick = $state(0);
  let inRender = false;
  const bump = () => vtick++;
  const vopts = () => ({
    count: q.rows.length,
    getScrollElement: () => f,
    estimateSize: (J) => q.rows[J]?.height ?? 0,
    getItemKey: (J) => q.rows[J]?.key ?? J,
    overscan: gxPin ? 14 : 4,
    scrollMargin: gxH,
    observeElementRect,
    observeElementOffset,
    scrollToFn: elementScroll,
    onChange: () => (inRender ? queueMicrotask(bump) : bump()),
  });
  const V = new Virtualizer(untrack(vopts));
  const te = $derived.by(() => {
    vtick;
    const o = vopts();
    inRender = true;
    try {
      V.setOptions(o);
      return V.getVirtualItems();
    } finally {
      inRender = false;
    }
  });
  const range = $derived((te, V.range));
  const total = $derived((te, V.getTotalSize()));
  $effect(() => V._didMount());
  $effect(() => {
    te;
    V._willUpdate();
  });

  // 나눈 모듈(timeline/*.svelte.js)이 이 컴포넌트의 상태를 읽고 쓰는 통로. 값을 복사하지 않고 그때그때 읽는다.
  const ctx = {
    get f() { return f; },
    get gxLive() { return gxLive; },
    get gxDr() { return gxDr; }, set gxDr(v) { gxDr = v; },
    get gxSnap() { return gxSnap; }, set gxSnap(v) { gxSnap = v; },
    get gxH() { return gxH; },
    get gxLast() { return gxLast; }, set gxLast(v) { gxLast = v; },
    get q() { return q; },
    get V() { return V; },
    get gxA() { return gxA; }, set gxA(v) { gxA = v; },
    get gxSc() { return gxSc; }, set gxSc(v) { gxSc = v; },
    get N() { return N; },
    get T() { return T; },
    get gxIsR() { return gxIsR; },
    get gxIl() { return gxIl; }, set gxIl(v) { gxIl = v; },
    get gxIbusy() { return gxIbusy; }, set gxIbusy(v) { gxIbusy = v; },
    get gxMs() { return gxMs; },
    get gxMid() { return gxMid; },
    get sbOn() { return sbOn; }, set sbOn(v) { sbOn = v; },
    get sbT() { return sbT; }, set sbT(v) { sbT = v; },
    get gxVl() { return gxVl; }, set gxVl(v) { gxVl = v; },
    get gxPf() { return gxPf; },
    get gxPz() { return gxPz; }, set gxPz(v) { gxPz = v; },
    get gxPill() { return gxPill; },
    get gxHide() { return gxHide; }, set gxHide(v) { gxHide = v; },
    get Ae() { return Ae; },
    get loadTab() { return loadTab; },
    get i() { return i; },
    get gxTm() { return gxTm; }, set gxTm(v) { gxTm = v; },
    get gxN() { return gxN; }, set gxN(v) { gxN = v; },
    get gxMenu() { return gxMenu; }, set gxMenu(v) { gxMenu = v; },
    get cols() { return cols; },
    get width() { return width; },
    get gxIn() { return gxIn; },
    get gxFd() { return gxFd; }, set gxFd(v) { gxFd = v; },
    get gxCols() { return gxCols; }, set gxCols(v) { gxCols = v; },
    get gxHR() { return gxHR; }, set gxHR(v) { gxHR = v; },
    get gxDR() { return gxDR; }, set gxDR(v) { gxDR = v; },
    get gxAnc() { return gxAnc; }, set gxAnc(v) { gxAnc = v; },
    get gxPzE() { return gxPzE; }, set gxPzE(v) { gxPzE = v; },
    get te() { return te; },
    get gxAnchor() { return gxAnchor; },
    get setCols() { return setCols; },
    get vk() { return vk; },
    get openV() { return openV; },
    get closeV() { return closeV; },
    get gxMp() { return gxMp; }, set gxMp(v) { gxMp = v; },
    get gxTab() { return gxTab; }, set gxTab(v) { gxTab = v; },
    get gxRk() { return gxRk; }, set gxRk(v) { gxRk = v; },
    get gxSoon() { return gxSoon; },
    get gxSetTab() { return gxSetTab; },
    get gxPin() { return gxPin; }, set gxPin(v) { gxPin = v; },
    get gxGeV() { return gxGeV; },
    get gxGeo() { return gxGeo; },
  };

  useLayoutAnchor(ctx);

  const ne = $derived(te[te.length - 1]?.index ?? -1);
  const gxFarRows = 30;
  $effect(() => {
    ne >= q.real - 60 && ne <= q.real + gxFarRows && N.hasNextPage && !N.isFetchingNextPage && untrack(() => N.fetchNextPage());
  });
  $effect(() => {
    vk != null && vk >= T.length - 5 && N.hasNextPage && !N.isFetchingNextPage && untrack(() => N.fetchNextPage());
  });
  $effect(() => {
    N.errorUpdatedAt;
    if (!N.isFetchNextPageError) return;
    const t = setTimeout(() => void N.fetchNextPage(), 2e3);
    return () => clearTimeout(t);
  });
  const gxMid = $derived(te.length ? te[te.length >> 1].index : -1);
  useIslands(ctx);

  const { gxAnchor, gxSbTs, gxSbTm, gxSbTe, onScroll } = useScroll(ctx);

  function setCols(J) {
    cols = J;
    try {
      localStorage.setItem(COLUMNS_KEY, String(J));
    } catch { /* 의도: 저장소를 쓸 수 없는 환경(사생활 보호 모드 등)이면 건너뜀 */ }
  }

  let gxA = null;
  let gxMenu = $state(false);
  // 0.86.3: 알림은 스낵바 하나로
  function gxSoon(m2) {
    notice(m2);
  }
  useScopeAndWarm(ctx);

  $effect(() => {
    const l = cols;
    untrack(() => {
      const el = gxIn;
      if (!el || !el.animate || matchMedia("(prefers-reduced-motion: reduce)").matches) return;
      if (gxColP === l) return;
      gxColP = l;
    });
  });
  // tab switch animation of the timeline scroller
  let gxTp = null,
    gxTx = null;
  $effect(() => {
    const tab = gxTab;
    untrack(() => {
      const el = f,
        was = gxTp;
      gxTp = tab;
      if (!el || was === null || was === tab) return;
      try {
        if (tab === "timeline") {
          gxTx && gxTx.cancel();
          gxTx = null;
          el.animate([{ opacity: 0, transform: "translateY(24px)" }, { opacity: 1, transform: "none" }], { duration: 250, easing: "cubic-bezier(.2,.8,.2,1)" });
        } else if (was === "timeline") {
          gxTx = el.animate([{ opacity: 1 }, { opacity: 0 }], { duration: 110, fill: "forwards" });
        }
      } catch { /* 의도: 이미 정리됐거나 정리 중 오류는 무시 */ }
    });
  });
  const { gxGeV, gxGeo } = useZoom(ctx);

  useJumps(ctx);

  // 0.56.4 (사용자 요청): 맨 위로 버튼이 하단 메뉴에 가리지 않게. 하단 메뉴가 보이면 겹치는 만큼(+10px) 올리고, 숨으면 제자리.
  // 위치는 transform 을 뺀 자리(offsetTop)로 잰다: 하단 메뉴가 숨어 있는 동안에도 나타났을 때의 자리를 안다.
  let fabEl = $state(null);
  let fabUp = $state(0);
  const fabMeasure = () => {
    const n = document.querySelector(".gx-nav"), pa = fabEl && fabEl.offsetParent;
    if (!n || !pa || !matchMedia("(max-width:899.98px)").matches) return (fabUp = 0);
    const fb = pa.getBoundingClientRect().top + fabEl.offsetTop + fabEl.offsetHeight;
    fabUp = Math.max(0, Math.round(fb - (n.offsetTop - 10)));
  };
  $effect(() => {
    bar.hide;
    sbOn;
    fabEl;
    untrack(fabMeasure);
  });
  $effect(() => {
    addEventListener("resize", fabMeasure);
    return () => removeEventListener("resize", fabMeasure);
  });
  // 0.56.1: 알약 너비를 --gx-pillw 로 알린다 (발견의 분류 칩 줄이 알약 왼쪽까지만 쓰게)
  const pillW = (el) => {
    // 0.60.3: 알약 너비가 움직이는 동안 매 프레임 문서 전체 스타일을 다시 계산하던 것을, 멈춘 뒤 한 번만 하도록 늦춘다
    let t = 0,
      last = -1;
    const set = () => {
      const w = el.offsetWidth;
      if (w === last) return;
      last = w;
      document.documentElement.style.setProperty("--gx-pillw", w + "px");
    };
    set();
    const ro = window.ResizeObserver ? new ResizeObserver(() => (clearTimeout(t), (t = setTimeout(set, 140)))) : null;
    ro && ro.observe(el);
    return () => (clearTimeout(t), ro && ro.disconnect());
  };
  $effect(() => {
    const f = () => (gxSet = false);
    addEventListener("gx-close-settings", f);
    return () => removeEventListener("gx-close-settings", f);
  });
  closeOnBack(
    () => gxSet,
    () => (gxSet = false),
  );
  const hasItems = $derived(T.length > 0);
  $effect(() => {
    if (!hasItems) return;
    return untrack(() => {
      // 0.73.0: 앱을 열 때마다 저장공간 통계(/api/cache/status, 라이브러리 전체 집계)를 미리 받던 것을 없앴다. 설정을 열 때 받는다.
      const t = gxIdle(() => mxPrefetch(), 12e3);
      return () => {
        t();
      };
    });
  });
  try {
    navigator.storage && navigator.storage.persist && navigator.storage.persist().catch(() => { /* 의도: 저장 공간 영구 보관 요청이 거절돼도 계속 쓴다 */ });
  } catch { /* 의도: 저장소를 쓸 수 없는 환경(사생활 보호 모드 등)이면 건너뜀 */ }
  let gxSv = null;
  $effect(() => {
    const p2 = N.data?.pages?.[0];
    if (!p2 || !p2.items || !p2.items.length || gxSv === p2) return;
    gxSv = p2;
    try {
      localStorage.setItem("gx.tl", JSON.stringify({ a: i.account, s: gxScope(), p: p2 }));
    } catch { /* 의도: 저장소를 쓸 수 없는 환경(사생활 보호 모드 등)이면 건너뜀 */ }
  });

  usePinchEngine(ctx);

  // version check: on start and when the app comes back to the screen (no timer, lets the NAS disks sleep)
  $effect(() => {
    const set = (v) => (gxVm = v);
    gxVerCheck(set);
    const f2 = () => {
      document.visibilityState === "visible" && gxVerCheck(set);
    };
    document.addEventListener("visibilitychange", f2);
    return () => document.removeEventListener("visibilitychange", f2);
  });
  $effect(() => {
    T;
    width;
    gxSc;
    if (!gxGeOn() || !T.length) return;
    let dead = false;
    const ri = window.requestIdleCallback || ((f2) => setTimeout(f2, 200));
    ri(() => {
      for (const c of gridColumnSteps) {
        if (dead) return;
        try {
          gxGeV(c);
        } catch { /* 의도: 미리 받기·보정 실패는 다음 기회에 다시 한다 */ }
      }
    });
    return () => {
      dead = true;
    };
  });
  function gxLab() {
    const st = range?.startIndex ?? 0;
    if (st < q.real || !q.real) return q.rows[Math.min(st, Math.max(0, q.real - 1))]?.label;
    const ms = N.data?.pages?.[0]?.months;
    if (!ms || !ms.length) return q.rows[q.real - 1]?.label;
    const rw1 = q.rows[st],
      ix = rw1 && rw1.kind === "skel" ? rw1.base : T.length + (st - q.real) * q.n;
    let acc = 0;
    for (const [mo, c] of ms) {
      acc += c;
      if (ix < acc) {
        const p3 = mo.split("-");
        return `${p3[0]}년 ${+p3[1]}월`;
      }
    }
    const p2 = ms[ms.length - 1][0].split("-");
    return `${p2[0]}년 ${+p2[1]}월`;
  }
  const ze = $derived(gxLab());
  const Re = Math.min(3, window.devicePixelRatio || 1);
  const Ae = $derived(thumbSizeFor(gxLive != null ? (width - GRID_GAP * (cols - 1)) / cols : q.cellWidth, Re));
  // 0.86.1: 아래 탭은 3개. 폴더·즐겨찾기·최근 추가는 앨범, 발견은 지도 아래 화면이다
  const TAB_UP = { folder: "album", fav: "album", recent: "album", discover: "map" };
  const TAB_NAME = { timeline: "타임라인", album: "앨범", map: "지도", folder: "폴더", discover: "발견", fav: "즐겨찾기", recent: "최근 추가" };
  const tabLabel = $derived(TAB_NAME[TAB_UP[gxTab] || gxTab] || "타임라인");
  const headTitle = $derived(TAB_NAME[gxTab] || "타임라인");
  const initial = (i.account || "?").slice(0, 1).toUpperCase();

  function fromTile(e, id) {
    const im = e.currentTarget.querySelector("img");
    sh.gxFrom = {
      id,
      r: e.currentTarget.getBoundingClientRect(),
      s: im && im.complete && im.naturalWidth ? im.currentSrc || im.src : null,
      nw: im ? im.naturalWidth : 0,
      nh: im ? im.naturalHeight : 0,
    };
  }
  function island(gi) {
    return gxIsR.find((x) => gi >= x.start && gi < x.start + x.items.length);
  }
  // 0.62.2: 위쪽 알약의 돋보기는 모든 메뉴에서 같은 공통 검색 창(GxSearch)을 연다
  let psOpen = $state(false);
  // 0.62.8: 검색 결과에서 폴더로 가면 검색 창은 지우지 않고 숨겨 두었다가, 뒤로가기로 원래 메뉴에 돌아오면 다시 보여 준다
  let psHidden = $state(false);
  let psTab = "", psAway = false;
  function gxSearch() {
    bar.x = false;
    psHidden = false;
    psOpen = true;
  }
  // 지도 메뉴에서 나라를 고르면 검색 결과 목록 대신 지도를 그 나라로 옮긴다
  function psRegion(rg) {
    const m = gxTab === "map" ? sh.mxMap : null, bb = rg && rg.r && rg.r.bb;
    if (!m || !bb || !m.fitBounds) return false;
    psOpen = false;
    setTimeout(() => { try { m.fitBounds([[bb[0], bb[1]], [bb[2], bb[3]]], { padding: 40, maxZoom: 7, duration: 900 }); } catch { /* 지도가 아직 없으면 그대로 */ } }, 120);
    return true;
  }
  function psFolder(id) {
    psTab = gxTab;
    psAway = false;
    psHidden = true;
    setTimeout(() => sh.gxGoFolder && sh.gxGoFolder(id), 80);
  }
  $effect(() => {
    if (!psHidden) return;
    if (gxTab !== psTab) psAway = true;
    else if (psAway) psHidden = false;
  });
  $effect(() => {
    if (!psOpen) psHidden = false;
  });
  // 펼친 상태는 다른 메뉴로 가거나 바깥을 만지면 접는다
  $effect(() => {
    gxTab;
    bar.x = false;
  });
  $effect(() => {
    if (!bar.x) return;
    const f = (e) => {
      if (bar.keep) return;
      if (!(e.target.closest && e.target.closest(".gx-hpill"))) bar.x = false;
    };
    document.addEventListener("pointerdown", f, true);
    return () => document.removeEventListener("pointerdown", f, true);
  });
  const gxSetTab = (t) => whenTab(t, () => gxTabSwitch(() => (gxTab = t), (f) => flushSync(f)));
  function goTab(k, now) {
    const go = () => {
      gxTab = k;
      gxHide = false;
    };
    if (now) go();
    else whenTab(k, () => gxTabSwitch(go, (f) => flushSync(f)));
  }
  // 앨범 탭 바로가기·지도 메뉴·위치 알림이 하위 화면(folder, fav, recent, discover)을 연다
  sh.gxGoTab = (k) => goTab(k);
  function pickTab(t0, on) {
    const k = { 타임라인: "timeline", 앨범: "album", 지도: "map" }[t0.label];
    if (!k) return;
    // 하위 화면에서 그 탭을 누르면 탭 첫 화면으로
    goTab(k, on && gxTab === k);
  }
  $effect(() => observeWidth(f, (w) => (width = w)));
  const inRange = (ix) => !!range && ix >= range.startIndex && ix <= range.endIndex;
</script>

{#snippet searchBtn()}
<button type="button" class="gx-iconbtn" aria-label="검색" title="검색" onclick={gxSearch}>
            <svg viewBox="0 0 24 24" width="22" height="22" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M11 4a7 7 0 1 0 0 14 7 7 0 1 0 0-14zM21 21l-4.3-4.3" /></svg>
          </button>
{/snippet}
<div class="flex h-full flex-col gx-root">
  <!-- 0.56.0 (사용자 요청): 앱 아이콘·제목 줄을 없애고, 프로필·업로드를 오른쪽 위 떠 있는 알약으로. 메뉴별 버튼은 업로드 왼쪽에(bar.s).
       내용이 시작하는 높이(gxH)는 예전 머리글 높이 그대로 둔다: 타임라인·발견은 위 여백이 남아 알약과 겹치지 않는다. -->
  <div bind:this={gxHd} class="gx-hprobe" aria-hidden="true"></div>
  <h1 class="sr-only">{tabLabel}</h1>
  <!-- 0.56.1: 메뉴 바깥 가림막은 알약 밖에 둔다 (알약의 backdrop-filter 때문에 안에 두면 알약 크기로만 덮여 뒤 사진이 눌렸다) -->
  {#if gxMenu}
    <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
    <div class="gx-scrim gx-scrim-out" onclick={() => (gxMenu = false)}></div>
  {/if}
  <header {@attach pillW} class="gx-header gx-hpill gx-pthead z-20{bar.hide && !gxMenu && !bar.q ? ' gx-hide' : ''}{bar.q ? ' gx-hp-q' : ''}{gxMenu ? ' gx-menu-open' : ''}" data-tab={gxTab}>
    <!-- 0.86.1 Pt 머리글: 왼쪽 "Pt" + 화면 이름, 오른쪽 검색 · 올리기 · 프로필 -->
    <div class="gx-ptl">
      {#if TAB_UP[gxTab]}<button type="button" class="gx-iconbtn gx-ptback" aria-label="뒤로" onclick={() => history.back()}><svg viewBox="0 0 24 24" width="22" height="22" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M15 5l-7 7 7 7" /></svg></button>
      {:else}<b class="gx-ptm" aria-hidden="true">Pt</b>{/if}<span aria-hidden="true">{headTitle}</span>
    </div>
    <div class="gx-actions">
      {#if bar.t}{@render bar.t()}{/if}
      {#if gxTab === "map"}
        {#if bar.s}{@render bar.s()}{/if}
        {@render searchBtn()}
      {:else}
        <div class="gx-xt">
          {#if bar.s}{@render bar.s()}{/if}
        </div>
        {#if bar.f}
          {@render bar.f()}
        {:else}
{@render searchBtn()}
        {/if}
      {/if}
      <button type="button" class="gx-iconbtn gx-upb" aria-label="올리기" title="올리기" onclick={() => sh.GxFt && sh.GxFt.uploadQueue && sh.GxFt.uploadQueue()}>
        <svg viewBox="0 0 24 24" width="22" height="22" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M12 16V4M7 9l5-5 5 5M5 20h14" /></svg>
      </button>
      <button type="button" onclick={() => (gxMenu = !gxMenu)} class="gx-avatar" aria-label="프로필" aria-expanded={gxMenu} title={i.account}>
        {initial}<AvImg />{#if gxVm}<i class="gx-vm" aria-label="새 버전이 있어요">!</i>{/if}
      </button>
      {#if gxMenu}
        <div class="gx-menu" role="menu">
          <div class="gx-menu-head">
            <div class="gx-avatar gx-avatar-lg">{initial}<AvImg /></div>
            <div class="gx-col">
              <div class="gx-menu-name">{i.account}</div>
              <div class="gx-menu-ver">
                {"버전 " + GXV}{#if gxVm}<button type="button" class="gx-vm-b" onclick={gxApplyVer}>새 버전 적용</button>{/if}
              </div>
            </div>
          </div>
          <button type="button" role="menuitem" class="gx-menu-item" onclick={() => ((gxMenu = false), whenTab("settings", () => (gxSet = true)))}>
            <svg viewBox="0 0 24 24" width="18" height="18" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"
              ><path
                d="M12 15a3 3 0 1 0 0-6 3 3 0 0 0 0 6zM19.4 15a1.7 1.7 0 0 0 .3 1.8l.1.1a2 2 0 1 1-2.8 2.8l-.1-.1a1.7 1.7 0 0 0-1.8-.3 1.7 1.7 0 0 0-1 1.5V21a2 2 0 1 1-4 0v-.1a1.7 1.7 0 0 0-1.1-1.5 1.7 1.7 0 0 0-1.8.3l-.1.1a2 2 0 1 1-2.8-2.8l.1-.1a1.7 1.7 0 0 0 .3-1.8 1.7 1.7 0 0 0-1.5-1H3a2 2 0 1 1 0-4h.1a1.7 1.7 0 0 0 1.5-1.1 1.7 1.7 0 0 0-.3-1.8l-.1-.1a2 2 0 1 1 2.8-2.8l.1.1a1.7 1.7 0 0 0 1.8.3H9a1.7 1.7 0 0 0 1-1.5V3a2 2 0 1 1 4 0v.1a1.7 1.7 0 0 0 1 1.5 1.7 1.7 0 0 0 1.8-.3l.1-.1a2 2 0 1 1 2.8 2.8l-.1.1a1.7 1.7 0 0 0-.3 1.8V9a1.7 1.7 0 0 0 1.5 1H21a2 2 0 1 1 0 4h-.1a1.7 1.7 0 0 0-1.5 1z"
              /></svg
            >설정
          </button>
        </div>
      {/if}
    </div>
  </header>
  <div class="relative min-h-0 flex-1">
    <div bind:this={f} onscroll={onScroll} class="absolute inset-0 overflow-y-auto" data-testid="scroller">
      <div bind:this={gxIn} style:height="{total}px" style:position="relative" style:margin-top="{gxH}px">
        {#each te as J (J.key)}
          {@const he = q.rows[J.index]}
          {@const hr = inRange(J.index)}
          {#if he}
            <div style:position="absolute" style:top="0" style:left="0" style:width="100%" style:height="{J.size}px" style:transform="translateY({J.start - gxH}px)">
              {#if he.kind === "header"}
                <div class="gx-sec">
                  <div class="gx-sec-l">
                    <h2 class="gx-sec-t">{he.title || he.label}</h2>
                    {#if he.sub}<span class="gx-sec-s">{he.sub}</span>{/if}
                  </div>
                  <span class="gx-sec-c">{`${he.count}장`}</span>
                </div>
              {:else if he.kind === "skel"}
                {#each { length: he.n } as _, k2}
                  {@const gi = he.base + k2}
                  {@const I = (gxIl, island(gi))}
                  {@const it = I && I.items[gi - I.start]}
                  {@const cl = he.cells && he.cells[k2]}
                  {@const st = cl
                    ? `position:absolute;left:${cl.left}px;top:${cl.top}px;width:${cl.width}px;height:${cl.height}px`
                    : `position:absolute;left:${Math.round(k2 * (he.w + GRID_GAP))}px;top:0px;width:${Math.floor(he.w)}px;height:${Math.floor(he.w)}px`}
                  {#if it}
                    <button
                      type="button"
                      onclick={(e) => {
                        fromTile(e, it.id);
                        gxIvR = I.items;
                        openV(-(gi - I.start) - 1);
                      }}
                      aria-label={it.type === "video" ? "동영상 보기" : "사진 보기"}
                      class="block p-0"
                      data-gxid={it.id}
                      data-gxgi={gi}
                      style={st}
                    >
                      <Thumb item={it} size={cl && cl.big ? 480 : Ae} compact={he.w < 56} hi={hr} gt={true} />
                    </button>
                  {:else}
                    <i class="gx-skel" data-gxsk={gi} style={st}></i>
                  {/if}
                {/each}
              {:else}
                {#each he.cells as L (L.item.id)}
                  <button
                    type="button"
                    onclick={(e) => {
                      fromTile(e, L.item.id);
                      openV(L.index);
                    }}
                    aria-label={L.item.type === "video" ? "동영상 보기" : "사진 보기"}
                    class="block p-0"
                    data-gxid={gxTab === "map" || gxTab === "folder" ? undefined : L.item.id}
                    style:position="absolute"
                    style:left="{L.left}px"
                    style:top="{L.top}px"
                    style:width="{L.width}px"
                    style:height="{L.height}px"
                  >
                    <Thumb item={L.item} size={L.big ? 480 : Ae} compact={L.width < 56} hi={hr} gt={true} />
                  </button>
                {/each}
              {/if}
            </div>
          {/if}
        {/each}
      </div>
      <div class="h-[env(safe-area-inset-bottom)]"></div>
    </div>
    <div
      bind:this={gxPill}
      ontouchstart={gxSbTs}
      ontouchmove={gxSbTm}
      ontouchend={gxSbTe}
      ontouchcancel={gxSbTe}
      onpointerdown={(e) => {
        if (e.pointerType === "mouse") {
          try {
            e.currentTarget.setPointerCapture(e.pointerId);
          } catch { /* 의도: 브라우저가 그 기능을 지원하지 않거나 허용하지 않으면 건너뜀 */ }
          gxSbTs(e);
        }
      }}
      onpointermove={(e) => {
        e.pointerType === "mouse" && gxDr && gxSbTm(e);
      }}
      onpointerup={(e) => {
        e.pointerType === "mouse" && gxSbTe();
      }}
      onpointercancel={(e) => {
        e.pointerType === "mouse" && gxSbTe();
      }}
      class="gx-sb {sbOn ? 'gx-sb-on' : ''}"
      aria-hidden="true"
    >
      <div class="gx-pill">{ze}</div>
      <i class="gx-sbbar"></i>
    </div>
    <div bind:this={fabEl} class="gx-fab {sbOn ? 'gx-fab-on' : ''}{bar.hide || !fabUp ? '' : ' gx-fab-up'}" style="--fab-up:{fabUp}px">
      <button type="button" class="gx-top" aria-label="맨 위로 이동" onclick={() => (sh.gxToTop ? sh.gxToTop(f) : f?.scrollTo({ top: 0, behavior: "smooth" }))}>
        <svg viewBox="0 0 24 24" width="20" height="20" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M12 19V5M5 12l7-7 7 7" /></svg>
      </button>
    </div>
    {#if vk != null}
      <Viewer
        items={vk < 0 ? gxIvR : T}
        index={vk < 0 ? -vk - 1 : vk}
        timeZone={i.timezone}
        onIndexChange={vk < 0 ? (x) => (vk = -x - 1) : (x) => (vk = x)}
        onClose={closeV}
      />
    {/if}
    {#if gxTab === "map" && Tabs.map}
      {@const MapExplorer = Tabs.map}
      <MapExplorer
        tz={i.timezone}
        toast={gxSoon}
        top={gxH}
        acct={i.account}
        onBack={() => {
          const L = sh.gxLy;
          L && L.s.length ? history.back() : (gxTab = "timeline");
        }}
        scope={gxSc}
      />
    {/if}
    {#if gxTab === "folder" && Tabs.folder}
      {@const Folders = Tabs.folder}
      {#key "f" + gxRk}<Folders tz={i.timezone} toast={gxSoon} top={gxH} scope={gxSc} acct={i.account} />{/key}
    {/if}
    {#if gxTab === "album" && Tabs.album}
      {@const Albums = Tabs.album}
      {#key "a" + gxRk}<Albums tz={i.timezone} toast={gxSoon} top={gxH} />{/key}
    {/if}
    {#if gxTab === "discover" && Tabs.discover}
      {@const Discover = Tabs.discover}
      {#key "d" + gxRk}<Discover tz={i.timezone} toast={gxSoon} top={gxH} scope={gxSc} />{/key}
    {/if}
    {#if gxTab === "fav" || gxTab === "recent"}
      <!-- 0.86.1: 앨범 탭 바로가기의 즐겨찾기·최근 추가 (발견에 있던 것과 같은 목록) -->
      <div class="fx-root dx-root dx-flat" style="--fx-top:{gxH}px">
        <div class="fv-wrap">
          {#if gxTab === "fav"}<GxFavs inline={true} tz={i.timezone} topPad={gxH} />
          {:else}{#key "new"}<GxFavs inline={true} tz={i.timezone} topPad={gxH} src="/api/recent?" title="최근 추가" empty="아직 추가된 사진이 없어요." />{/key}{/if}
        </div>
      </div>
    {/if}
    <AxHost toast={gxSoon} />
    {#if psOpen}
      <GxSearch tz={i.timezone} hidden={psHidden} onClose={() => (psOpen = false)} onFolder={psFolder} onRegion={psRegion} />
    {/if}
    {#if T.length === 0}
      {#if N.isPending || A}
        <Skel top={gxH} />
      {:else}
        <EmptyArt kind="photo" text={N.isError ? "목록을 불러오지 못했습니다." : "표시할 사진이 없습니다."} />
        {#if N.isError}<div class="fx-state pt-retry"><button type="button" class="fx-btn" onclick={() => void N.refetch()}>다시 시도</button></div>{/if}
      {/if}
    {/if}
  </div>
  <NavTabs cur={tabLabel} onpick={pickTab} />
  {#if gxSet && Tabs.settings}{@const Settings = Tabs.settings}<Settings session={i} onBack={() => (gxSet = false)} onLogout={() => ((gxSet = false), u())} />{/if}
  <NewPhotosPill />
</div>

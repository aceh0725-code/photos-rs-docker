<script>
  import { sh } from "../lib/core/shared.js";
  // Shared virtual photo grid used by favourites, albums and map lists.
  import { untrack } from "svelte";
  import { Virtualizer, observeElementRect, observeElementOffset, elementScroll } from "@tanstack/virtual-core";
  import { GRID_GAP, SECTION_HEADER_H } from "../lib/core/grid.js";
  import { layoutRows, thumbSizeFor, gxGeLay } from "../lib/core/geometry.js";
  import { gridColumnSteps } from "../lib/core/layout.js";
  import { gxMC } from "../lib/core/dates.js";
  import Thumb from "./Thumb.svelte";

  let { items, tz, width, scrollRef, apiRef, onOpen, onMore, flat, lead } = $props();
  const dpr = Math.min(2, window.devicePixelRatio || 1);
  let cols = $state(gxMC()),
    live = $state(null);
  let inn = null,
    A = null;
  const fl = { n: 0, m: new Map() };
  let gxPi = untrack(() => items);
  // keep the top tile in place when the list changes (old render-phase check)
  $effect.pre(() => {
    const it = items;
    untrack(() => {
      if (gxPi === it) return;
      const el0 = scrollRef.current;
      if (el0 && el0.scrollTop > 4 && live == null && gxPi.length && it.length) {
        const sr = el0.getBoundingClientRect();
        let bn = null,
          br = null;
        el0.querySelectorAll("[data-gxid]").forEach((e) => {
          const r = e.getBoundingClientRect();
          if (r.bottom <= sr.top + 2 || r.top >= sr.bottom) return;
          if (!br || r.top < br.top - 1 || (Math.abs(r.top - br.top) <= 1 && r.left < br.left)) {
            bn = e;
            br = r;
          }
        });
        if (bn) A = { id: bn.dataset.gxid, off: br.top - sr.top };
      }
      gxPi = it;
    });
  });
  const lay = $derived.by(() => {
    if (!(width > 0)) return { rows: [], cellWidth: 0, n: 0 };
    let n = cols,
      w = width;
    if (live != null) {
      n = Math.max(3, Math.min(7, Math.ceil((width + GRID_GAP) / (live + GRID_GAP) - 1e-4)));
      w = n * live + (n - 1) * GRID_GAP;
    }
    // 0.87.8 (앱 PhotoGrid 와 같게): 날짜 묶음 목록은 타임라인 격자 엔진의 배치(정사각 칸 + 큰 칸). 핀치 중에는 고른 칸
    const r = (!flat && live == null && gxGeLay(items, n, w, tz, "grid")) || layoutRows(items, { columns: n, width: w, gap: GRID_GAP, timeZone: tz, headerHeight: SECTION_HEADER_H, nobig: true, flat });
    return { rows: r.rows, cellWidth: r.cellWidth, n };
  });
  let vtick = $state(0);
  let inRender = false;
  const bump = () => vtick++;
  const vopts = () => ({
    scrollMargin: lead || 0,
    count: lay.rows.length,
    getScrollElement: () => scrollRef.current,
    estimateSize: (i) => lay.rows[i]?.height ?? 0,
    getItemKey: (i) => lay.rows[i]?.key ?? i,
    overscan: 4,
    observeElementRect,
    observeElementOffset,
    scrollToFn: elementScroll,
    onChange: () => (inRender ? queueMicrotask(bump) : bump()),
  });
  const v = new Virtualizer(untrack(vopts));
  const te = $derived.by(() => {
    vtick;
    const o = vopts();
    inRender = true;
    try {
      v.setOptions(o);
      return v.getVirtualItems();
    } finally {
      inRender = false;
    }
  });
  const total = $derived((te, v.getTotalSize()));
  let scEl = $state(null);
  $effect(() => {
    const c = v._didMount();
    scEl = scrollRef.current;
    // the scroll element may be attached a moment later by the parent
    let raf = 0;
    const tryAttach = () => {
      if (scrollRef.current) {
        scEl = scrollRef.current;
        v._willUpdate();
        vtick++;
      } else raf = requestAnimationFrame(tryAttach);
    };
    if (!scrollRef.current) raf = requestAnimationFrame(tryAttach);
    return () => {
      cancelAnimationFrame(raf);
      c && c();
    };
  });
  $effect(() => {
    te;
    v._willUpdate();
  });
  $effect(() => {
    lay;
    untrack(() => v.measure());
  });
  $effect(() => {
    lay;
    untrack(() => {
      const a = A;
      A = null;
      const el = scrollRef.current;
      if (a && el) {
        const ai = items.findIndex((x) => x.id === a.id);
        const x = ai >= 0 ? lay.rows.findIndex((r) => r.kind === "items" && r.cells.some((c) => c.index === ai)) : -1;
        if (x >= 0) {
          let st = null;
          try {
            st = v.getMeasurements()[x].start;
          } catch { /* 의도: 가상 목록에 측정값이 아직 없으면 건너뜀 */ }
          st != null ? (el.scrollTop = Math.max(0, st - a.off)) : v.scrollToIndex(x, { align: "start" });
        }
      }
    });
  });
  $effect(() => {
    lay;
    untrack(() => {
      const st = fl;
      if (live == null) {
        st.n = 0;
        st.m = new Map();
        return;
      }
      const root = inn;
      if (!root) return;
      const cells = root.querySelectorAll("[data-gxid]"),
        m = new Map();
      cells.forEach((e) => m.set(e.dataset.gxid, e.getBoundingClientRect()));
      if (st.n && lay.n !== st.n && st.m.size) {
        cells.forEach((e) => {
          const o = st.m.get(e.dataset.gxid),
            r = m.get(e.dataset.gxid);
          if (!o || !r || !e.animate) return;
          const dx = o.left - r.left,
            dy = o.top - r.top;
          if (Math.abs(dx) < 1 && Math.abs(dy) < 1 && Math.abs(o.width - r.width) < 1) return;
          e.animate([{ opacity: 0, transform: "scale(.94)" }, { opacity: 1, transform: "none" }], { duration: 200, easing: "ease-out" });
        });
      }
      st.n = lay.n;
      st.m = m;
    });
  });
  const endIx = $derived((te, v.range && v.range.endIndex));
  $effect(() => {
    const e = endIx,
      n = lay.rows.length;
    untrack(() => onMore && v.range && e >= n - 6 && onMore());
  });
  $effect.pre(() => {
    if (!apiRef) return;
    const L = lay;
    apiRef.current = {
      reveal: (ix) => {
        const r = L.rows.findIndex((x) => x.kind === "items" && x.cells.some((c) => c.index === ix));
        r >= 0 && v.scrollToIndex(r, { align: "auto" });
      },
      indexAt: (y) => {
        let ms;
        try {
          ms = v.getMeasurements();
        } catch {
          return -1;
        }
        if (!ms.length) return -1;
        let lo2 = 0,
          hi = ms.length - 1;
        while (lo2 < hi) {
          const m = (lo2 + hi + 1) >> 1;
          ms[m].start <= y ? (lo2 = m) : (hi = m - 1);
        }
        for (let k = lo2; k < L.rows.length; k++) {
          const r = L.rows[k];
          if (r && r.kind === "items" && r.cells.length) return r.cells[0].index;
        }
        return -1;
      },
    };
  });
  // pinch to change columns
  $effect(() => {
    const el = scEl;
    if (!el) return;
    let d0 = null,
      s0 = 0,
      cur = 0,
      raf = 0,
      snap = 0,
      ai = -1,
      aoff = 0,
      on = false;
    const tgs = new Set(),
      W = () => el.clientWidth,
      wOf = (c) => (W() - GRID_GAP * (c - 1)) / c,
      clamp = (x) => Math.max(wOf(7), Math.min(wOf(3), x)),
      D = (e) => Math.hypot(e.touches[0].clientX - e.touches[1].clientX, e.touches[0].clientY - e.touches[1].clientY);
    function anchor() {
      const sr = el.getBoundingClientRect();
      let best = null,
        br = null;
      el.querySelectorAll("[data-gxid]").forEach((e) => {
        const r = e.getBoundingClientRect();
        if (r.bottom <= sr.top + 2 || r.top >= sr.bottom) return;
        if (!br || r.top < br.top - 1 || (Math.abs(r.top - br.top) <= 1 && r.left < br.left)) {
          best = e;
          br = r;
        }
      });
      return best ? { id: best.dataset.gxid, off: br.top - sr.top } : null;
    }
    function put(x) {
      cur = x;
      ai >= 0 && items[ai] && (A = { id: items[ai].id, off: aoff });
      live = x;
    }
    const start = (e) => {
        cancelAnimationFrame(snap);
        snap = 0;
        d0 = D(e);
        const an = anchor();
        if (an) {
          ai = items.findIndex((x) => x.id === an.id);
          aoff = an.off;
        } else ai = -1;
        s0 = on ? cur : wOf(cols);
        on = true;
        for (const tc of e.touches) {
          const n = tc.target;
          if (!tgs.has(n)) {
            tgs.add(n);
            n.addEventListener("touchmove", t2, { passive: false });
            n.addEventListener("touchend", t3);
            n.addEventListener("touchcancel", t3);
          }
        }
      },
      t1 = (e) => {
        e.touches.length === 2 ? start(e) : e.touches.length > 2 && (d0 = null);
      },
      t2 = (e) => {
        if (e.touches.length !== 2) return;
        e.preventDefault();
        if (d0 == null) {
          start(e);
          return;
        }
        const x = clamp(s0 * Math.pow(D(e) / d0, 1 / sh.GxMod.cfg.pinchDist));
        cur = x;
        raf ||
          (raf = requestAnimationFrame(() => {
            raf = 0;
            put(cur);
          }));
      },
      t3 = (e) => {
        if (e.touches.length >= 2 || d0 == null) return;
        d0 = null;
        for (const n of tgs) {
          n.removeEventListener("touchmove", t2);
          n.removeEventListener("touchend", t3);
          n.removeEventListener("touchcancel", t3);
        }
        tgs.clear();
        cancelAnimationFrame(raf);
        raf = 0;
        let best = gridColumnSteps[0],
          bd2 = 1e9;
        for (const c of gridColumnSteps) {
          const dd = Math.abs(wOf(c) - cur);
          dd < bd2 && ((bd2 = dd), (best = c));
        }
        const from = cur,
          to2 = wOf(best),
          t0 = performance.now(),
          step = (n) => {
            const p = Math.min(1, (n - t0) / (160 * sh.GxMod.cfg.anim)),
              k = 1 - Math.pow(1 - p, 3);
            if (p < 1) {
              put(from + (to2 - from) * k);
              snap = requestAnimationFrame(step);
            } else {
              snap = 0;
              ai >= 0 && items[ai] && (A = { id: items[ai].id, off: aoff });
              on = false;
              try {
                localStorage.setItem("gx.mc", String(best));
              } catch { /* 의도: 저장소를 쓸 수 없는 환경(사생활 보호 모드 등)이면 건너뜀 */ }
              cols = best;
              live = null;
            }
          };
        snap = requestAnimationFrame(step);
      };
    el.addEventListener("touchstart", t1, { passive: true });
    el.addEventListener("touchmove", t2, { passive: false });
    el.addEventListener("touchend", t3);
    el.addEventListener("touchcancel", t3);
    return () => {
      cancelAnimationFrame(raf);
      cancelAnimationFrame(snap);
      el.removeEventListener("touchstart", t1);
      el.removeEventListener("touchmove", t2);
      el.removeEventListener("touchend", t3);
      el.removeEventListener("touchcancel", t3);
    };
  });
  const sz = $derived(thumbSizeFor(live != null ? (width - GRID_GAP * (cols - 1)) / cols : lay.cellWidth, dpr));
</script>

<div bind:this={inn} style:height="{total}px" style:position="relative">
  {#each te as J (J.key)}
    {@const he = lay.rows[J.index]}
    {#if he}
      <div style:position="absolute" style:top="0" style:left="0" style:width="100%" style:height="{J.size}px" style:transform="translateY({J.start - (lead || 0)}px)">
        {#if he.kind === "header"}
          <div class="gx-sec">
            <div class="gx-sec-l">
              <h2 class="gx-sec-t">{he.title || he.label}</h2>
              {#if he.sub}<span class="gx-sec-s">{he.sub}</span>{/if}
            </div>
            <span class="gx-sec-c">{`${he.count}장`}</span>
          </div>
        {:else}
          {#each he.cells as L (L.item.id)}
            <button
              type="button"
              onclick={(e) => onOpen(L.item, L.index, e)}
              aria-label={L.item.type === "video" ? "동영상 보기" : "사진 보기"}
              class="block p-0"
              data-gxid={L.item.id}
              style:position="absolute"
              style:left="{L.left}px"
              style:top="{L.top || 0}px"
              style:width="{L.width}px"
              style:height="{L.height}px"
            >
              <Thumb item={L.item} size={L.big ? 480 : sz} compact={L.width < 56} hi={true} />{#if L.item.tag}<span class="gx-tag">{L.item.tag}</span>{/if}
            </button>
          {/each}
        {/if}
      </div>
    {/if}
  {/each}
</div>

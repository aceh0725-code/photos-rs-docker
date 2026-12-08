// 타임라인 스크롤: 맨 위 사진 찾기, 빠르게 넘길 때 썸네일 미리 받기, 오른쪽 스크롤 알약 끌기, 머리글 접기 (Main.svelte 에서 나눔, FE-3).
import { untrack } from "svelte";
import { thumbUrl } from "../lib/core/media.js";
import { SCROLLBAR_HIDE_MS } from "../lib/core/grid.js";

/** @param {any} ctx Main.svelte 의 상태를 읽고 쓰는 묶음 (Main 의 ctx) */
export function useScroll(ctx) {
  function gxAnchor() {
    const el = ctx.f;
    if (!el) return null;
    const sr = el.getBoundingClientRect(),
      lim = sr.top + (ctx.gxHide ? 0 : ctx.gxH) + 8;
    let best = null,
      br = null;
    document.querySelectorAll("[data-gxid]").forEach((e) => {
      const r = e.getBoundingClientRect();
      if (r.bottom <= lim || r.top >= sr.bottom) return;
      if (!br || r.top < br.top - 1 || (Math.abs(r.top - br.top) <= 1 && r.left < br.left)) {
        best = e;
        br = r;
      }
    });
    return best ? { id: best.dataset.gxid, r: br, off: br.top - sr.top } : null;
  }
  // prefetch thumbnails ahead of a fling
  function gxTrack(y) {
    const now = performance.now(),
      vl = ctx.gxVl;
    if (vl.t && now - vl.t < 120) return;
    const v = (y - vl.y) / Math.max(1, now - vl.t);
    ctx.gxVl = { y, t: now };
    const m2 = ctx.gxPf,
      el = ctx.f;
    if (!el) return;
    if (Math.abs(v) < 0.5 || vl.t === 0) return;
    const ch2 = el.clientHeight,
      c = y + v * 320,
      a2 = c - ch2 * 0.25,
      z = c + ch2 * 1.15;
    let ms;
    try {
      ms = ctx.V.getMeasurements();
    } catch {
      return;
    }
    let lo2 = 0,
      hi = ms.length - 1;
    while (lo2 < hi) {
      const md = (lo2 + hi) >> 1;
      ms[md].end < a2 + ctx.gxH ? (lo2 = md + 1) : (hi = md);
    }
    const want = new Set(),
      Sz = ctx.Ae;
    for (let k2 = lo2; k2 < ms.length && ms[k2].start - ctx.gxH < z && want.size < 18; k2++) {
      const r = ctx.q.rows[k2];
      if (r && r.kind === "items") for (const ce of r.cells) want.add(ce.item.id);
    }
    for (const [id, im] of m2)
      if (!want.has(id)) {
        !im.complete && (im.src = "");
        m2.delete(id);
      }
    for (const id of want)
      if (!m2.has(id)) {
        const im = new Image();
        im.decoding = "async";
        im.src = thumbUrl(id, Sz);
        m2.set(id, im);
      }
  }
  // ---- scrub pill
  function gxSbTs(e) {
    const g2 = gxGeom();
    if (!g2) return;
    ctx.gxDr = {
      y: (e.touches ? e.touches[0] : e).clientY,
      fr: Math.min(1, Math.max(0, g2.el.scrollTop / Math.max(1, g2.est - g2.ch))),
      f2: null,
    };
    g2.pl.classList.add("gx-sb-drag");
    ctx.gxPz = Date.now();
  }
  function gxSbTm(e) {
    const D = ctx.gxDr,
      g2 = gxGeom();
    if (!D || !g2) return;
    const fr = Math.min(1, Math.max(0, D.fr + ((e.touches ? e.touches[0] : e).clientY - D.y) / Math.max(1, g2.track - g2.th)));
    D.f2 = fr;
    ctx.gxPz = Date.now();
    const t = fr * Math.max(1, g2.est - g2.ch);
    g2.el.scrollTop = t;
    t > g2.el.scrollHeight - g2.ch - 240 && ctx.N.hasNextPage && !ctx.N.isFetchingNextPage && ctx.N.fetchNextPage();
  }
  function gxSbTe() {
    const g2 = gxGeom();
    g2 && g2.pl.classList.remove("gx-sb-drag");
    ctx.gxDr = null;
  }
  function gxGeom() {
    const el = ctx.f,
      pl = ctx.gxPill;
    if (!el || !pl) return null;
    const ch2 = el.clientHeight,
      est = ctx.V.getTotalSize() + ctx.gxH + 12,
      // 0.87.8 (앱 FastScroll 과 같게): 손잡이는 40x48 고정, 위 8px · 아래 32px 띄운다
      top = ctx.gxH + 8,
      track = Math.max(48, ch2 - top - 32),
      th2 = 48;
    return { el, pl, ch: ch2, est, top, track, th: th2 };
  }
  $effect(() => {
    ctx.q;
    ctx.T.length;
    ctx.N.hasNextPage;
    ctx.N.data;
    ctx.gxH;
    untrack(() => {
      const D = ctx.gxDr;
      if (D && D.f2 != null) {
        const g2 = gxGeom();
        g2 && (g2.el.scrollTop = D.f2 * Math.max(1, g2.est - g2.ch));
      }
      gxMovePill();
    });
  });
  function gxMovePill() {
    const g2 = gxGeom();
    if (!g2) return;
    const fr = Math.min(1, Math.max(0, g2.el.scrollTop / Math.max(1, g2.est - g2.ch)));
    g2.pl.style.height = g2.th + "px";
    g2.pl.style.transform = `translateY(${g2.top + (g2.track - g2.th) * fr}px)`;
  }
  function onScroll() {
    const el = ctx.f;
    if (el) {
      // 위쪽 줄 높이가 바뀌어 스크롤을 되돌린 만큼은 사용자의 움직임이 아니다 (빼지 않으면 위로 튕겨 올릴 때 머리글이 접혔다 펴졌다 한다)
      if (el.__gxAdj) {
        ctx.gxLast += el.__gxAdj;
        el.__gxAdj = 0;
      }
      const y = el.scrollTop,
        dd = y - ctx.gxLast;
      if (Date.now() - ctx.gxPz >= 900) gxTrack(y);
      else ctx.gxVl = { y, t: 0 };
      if (Date.now() - ctx.gxPz < 900) {
        ctx.gxLast = y;
        gxMovePill();
        ctx.sbOn = true;
        clearTimeout(ctx.sbT);
        ctx.sbT = setTimeout(() => (ctx.sbOn = false), SCROLLBAR_HIDE_MS);
        return;
      }
      gxMovePill();
      y < 24 ? (ctx.gxHide = false) : dd > 10 ? (ctx.gxHide = true) : dd < -10 && (ctx.gxHide = false);
      (Math.abs(dd) > 10 || y < 24) && (ctx.gxLast = y);
    }
    ctx.sbOn = true;
    clearTimeout(ctx.sbT);
    ctx.sbT = setTimeout(() => (ctx.sbOn = false), SCROLLBAR_HIDE_MS);
  }
  return { gxAnchor, gxSbTs, gxSbTm, gxSbTe, onScroll };
}

// 폰 화면의 아래 시트 끌기(손가락으로 올리고 내리기, 단계에 붙기) (MapExplorer.svelte 에서 나눔, FE-3).
import { MX } from "../../lib/core/map-core.js";
import { mxSheetHeights } from "../../lib/core/map-sheet.js";
import { watch } from "../../lib/hooks.svelte.js";
import { sh } from "../../lib/core/shared.js";

/** @param {any} ctx Main.svelte 의 상태를 읽고 쓰는 묶음 (Main 의 ctx) */
export function useSheetDrag(ctx) {
watch(() => [ctx.desk], () => {
    const el = ctx.sheetR.current,
      rt = ctx.rootR.current;
    if (!el || !rt) return;
    const S = ctx.C.sheet;
    let raf = 0;
    let HS = null;
    const hs = () => HS || (HS = mxSheetHeights(rt, ctx.top));
    const onWin = () => {
      HS = null;
    };
    addEventListener("resize", onWin);
    // 0.72.5: 시트를 올려도 지도가 움직이거나 보이는 범위(사진 목록)가 바뀌지 않게, 지도 여백은 늘 가장 낮은 시트 높이로 고정한다
    const insetOf = () => hs()[0];
    const canvasEl = () => (ctx.C.map ? ctx.C.map.getContainer() : null);
    const syncPad = (x, commit) => {
      const mp2 = ctx.C.map,
        cv = canvasEl();
      if (!mp2 || !cv || ctx.deskR.current) return;
      const p = hs()[0],
        dl = p - (ctx.C.pad ?? p);
      if (!commit) {
        if (Math.abs(dl) < 0.3 && !cv.style.transform) return;
        ctx.C.padTok = (ctx.C.padTok || 0) + 1;
        cv.style.transform = dl
          ? `translate3d(0,${(-dl / 2).toFixed(2)}px,0)`
          : "";
        return;
      }
      const tok = (ctx.C.padTok = (ctx.C.padTok || 0) + 1);
      if (!dl) {
        cv.style.transform = "";
        return;
      }
      ctx.C.pad = p;
      try {
        mp2.setPadding(
          { top: MX.ext, left: 0, right: 0, bottom: p },
          { mxPad: true },
        );
      } catch { /* 의도: 지도·WebGL 객체가 이미 정리된 뒤에 불려도 무시 */ }
      const fin = () => {
        if (ctx.C.padTok === tok) cv.style.transform = "";
      };
      mp2.once("render", fin);
      setTimeout(fin, 160);
    };
    // 지도 출처 표시 위치: 시트 단계 높이로만 정해지므로 처음·크기 바뀜·정착 때만 (0.65.0: 매 프레임 계산하지 않는다)
    const placeAttrB = () => {
      const ab = hs()[1] + 6;
      if (ctx.C.attrB !== ab) {
        ctx.C.attrB = ab;
        const at = ctx.C.attr && ctx.C.attr._container;
        if (at && !ctx.deskR.current) at.style.bottom = ab + "px";
      }
    };
    const sheetTf = (x) => `translateY(${hs()[2] - x}px)`;
    // 캔버스를 시트의 반만큼 옮기는 값 (syncPad 의 끄는 중 계산과 같다)
    const canvasTf = () => "translate3d(0,0,0)";
    const put = (x) => {
      S.cur = x;
      el.style.transform = ctx.deskR.current ? "" : sheetTf(x);
      syncPad(x);
    };
    const settle = (n) => {
      ctx.C.inset = insetOf(n);
      if (ctx.C.map && !ctx.deskR.current) {
        syncPad(ctx.C.inset, true);
        placeAttrB();
        clearTimeout(ctx.C.endT);
        ctx.C.endT = setTimeout(ctx.onEnd, 260);
      }
      ctx.sheetS.current !== n && ctx.setSheet(n);
      ctx.mem.sheet = n;
    };
    /* 0.65.0 (120Hz 작업): 손을 놓은 뒤 정착하는 움직임. 예전과 같은 스프링을 미리 계산해 (1/120초 간격) Web Animations 로 돌린다.
     * 시트와 지도 캔버스의 transform 만 바뀌므로 합성기가 돌리고, 메인 스레드가 바빠도(목록 그리기 등) 끊기지 않는다.
     * iOS Safari 는 requestAnimationFrame 을 60Hz 로 묶어 두지만 합성기 애니메이션은 120Hz 로 돈다.
     * 손가락을 대면 지금 위치(경과 시간으로 계산, 화면을 읽지 않음)에 멈추고 이어서 끈다. */
    const DT = 1 / 120;
    let anim = null;
    const springPath = (from, to2, v0) => {
      let x = from,
        v = (v0 || 0) * 1e3;
      const dir = Math.sign(to2 - x),
        F = hs()[2],
        k = MX.spring.k,
        c = 2 * MX.spring.z * Math.sqrt(k),
        xs = [x];
      for (let i = 0; i < 360; i++) {
        let dt = DT;
        while (dt > 0) {
          const d = Math.min(dt, 0.004);
          v += (-k * (x - to2) - c * v) * d;
          x += v * d;
          dt -= d;
        }
        if (x > F) {
          x = F;
          v > 0 && (v = 0);
        }
        if (dir && (x - to2) * dir > 0) {
          x = to2;
          v = 0;
        }
        if (Math.abs(x - to2) < 0.4 && Math.abs(v) < 10) break;
        xs.push(x);
      }
      xs.push(to2);
      return xs;
    };
    const curX = () => {
      if (!anim) return S.cur;
      const i = Math.min(anim.xs.length - 1, Math.max(0, Math.round((performance.now() - anim.t0) / (DT * 1e3))));
      return anim.xs[i];
    };
    // 돌던 정착 움직임을 지금 자리에 멈춘다 (인라인 값을 먼저 쓰고 애니메이션을 지워 한 프레임도 튀지 않게)
    const stopAnim = (x) => {
      cancelAnimationFrame(raf);
      raf = 0;
      if (!anim) return;
      const A = anim;
      anim = null;
      put(x ?? A.xs[Math.min(A.xs.length - 1, Math.max(0, Math.round((performance.now() - A.t0) / (DT * 1e3))))]);
      for (const a of A.list) a.cancel();
      clearTimeout(A.tm);
    };
    const animTo = (n, v0) => {
      stopAnim();
      const to2 = hs()[n];
      if (Math.abs(S.cur - to2) < 0.5 && !v0) {
        put(to2);
        settle(n);
        return;
      }
      el.classList.add("mx-drag");
      const xs = springPath(S.cur, to2, v0),
        cv = canvasEl(),
        T = Math.max(1, (xs.length - 1) * DT * 1e3);
      if (!el.animate || ctx.deskR.current || (sh.GxMod && sh.GxMod.oldFx())) {
        // Web Animations 가 없거나 실기기 비교용 예전 방식(설정 > 문제 해결)이면 예전처럼 프레임마다 (경과 시간으로 위치를 고른다)
        const t0 = performance.now();
        const step = (now) => {
          const i = Math.min(xs.length - 1, Math.round((now - t0) / (DT * 1e3)));
          put(xs[i]);
          if (i >= xs.length - 1) {
            raf = 0;
            el.classList.remove("mx-drag");
            settle(n);
            return;
          }
          raf = requestAnimationFrame(step);
        };
        raf = requestAnimationFrame(step);
        return;
      }
      const o = { duration: T, easing: "linear", fill: "forwards" },
        list = [el.animate(xs.map((x) => ({ transform: sheetTf(x) })), o)];
      // 캔버스는 여백이 바뀌기 전까지만 반만큼 따라간다 (예전 syncPad 와 같은 값)
      if (cv && ctx.C.map) list.push(cv.animate(xs.map((x) => ({ transform: canvasTf(x) })), o));
      const A = (anim = { xs, t0: performance.now(), list, tm: 0 });
      let done = 0;
      const fin = () => {
        if (done || anim !== A) return;
        done = 1;
        stopAnim(to2);
        el.classList.remove("mx-drag");
        settle(n);
      };
      list[0].onfinish = fin;
      A.tm = setTimeout(fin, T + 300);
    };
    S.api = { animTo, put, hs };
    ctx.C.inset = insetOf(ctx.sheetS.current);
    put(hs()[ctx.sheetS.current]);
    syncPad(ctx.C.inset, true);
    placeAttrB();
    const ro2 = new ResizeObserver(() => {
      HS = null;
      if (!raf && !anim) {
        ctx.C.inset = insetOf(ctx.sheetS.current);
        put(hs()[ctx.sheetS.current]);
        syncPad(ctx.C.inset, true);
        placeAttrB();
      }
    });
    ro2.observe(rt);
    let st = null;
    const near = (x) => {
      const H = hs();
      let n = 0;
      H.forEach((y, i) => {
        Math.abs(y - x) < Math.abs(H[n] - x) && (n = i);
      });
      return n;
    };
    const ts = (ev) => {
      if (ctx.deskR.current || ev.touches.length !== 1) {
        st = null;
        return;
      }
      const t = ev.target,
        y = ev.touches[0].clientY;
      const cx = curX();
      st = {
        y,
        h: cx,
        s: near(cx),
        hd: !!(t.closest && t.closest(".mx-grab,.mx-head")),
        drag: false,
        lt: performance.now(),
        lh: S.cur,
        v: 0,
      };
    };
    let pendX = null,
      pendR = 0;
    const tm = (ev) => {
      if (!st) return;
      if (ev.touches.length !== 1) {
        st = null;
        return;
      }
      const y = ev.touches[0].clientY,
        dy = y - st.y,
        bd2 = ctx.bodyR.current;
      if (!st.drag) {
        if (Math.abs(dy) < 6) return;
        if (
          st.hd ||
          st.s < 2 ||
          (st.s === 2 && bd2 && bd2.scrollTop <= 0 && dy > 0)
        ) {
          st.drag = true;
          el.classList.add("mx-drag");
          stopAnim();
        } else {
          st = null;
          return;
        }
      }
      ev.preventDefault();
      const H = hs(),
        x = Math.max(H[0], Math.min(H[2], st.h - dy)),
        now = performance.now(),
        dt = Math.max(1, now - st.lt);
      st.v = st.v * 0.5 + ((x - st.lh) / dt) * 0.5;
      st.lh = x;
      st.lt = now;
      // 0.60.3: 터치 이벤트가 프레임보다 자주 와도 위치 갱신은 프레임당 한 번만 한다
      pendX = x;
      if (!pendR) {
        pendR = requestAnimationFrame(() => {
          pendR = 0;
          pendX != null && put(pendX);
        });
      }
    };
    const te = () => {
      if (!st) return;
      const s0 = st;
      st = null;
      if (!s0.drag) return;
      const H = hs(),
        vel = performance.now() - s0.lt > 90 ? 0 : s0.v,
        proj = S.cur + vel * 140;
      const ok = [s0.s - 1, s0.s, s0.s + 1].filter((i) => i >= 0 && i <= 2);
      let n = ok[0];
      for (const i of ok)
        Math.abs(H[i] - proj) < Math.abs(H[n] - proj) && (n = i);
      el.classList.remove("mx-drag");
      cancelAnimationFrame(pendR);
      pendR = 0;
      pendX != null && put(pendX);
      pendX = null;
      animTo(n, vel);
    };
    el.addEventListener("touchstart", ts, { passive: true });
    el.addEventListener("touchmove", tm, { passive: false });
    el.addEventListener("touchend", te);
    el.addEventListener("touchcancel", te);
    return () => {
      stopAnim();
      ro2.disconnect();
      removeEventListener("resize", onWin);
      el.removeEventListener("touchstart", ts);
      el.removeEventListener("touchmove", tm);
      el.removeEventListener("touchend", te);
      el.removeEventListener("touchcancel", te);
    };
  });
}

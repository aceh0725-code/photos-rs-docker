<script>
  import { sh } from "../lib/core/shared.js";
  import { notice } from "../lib/snack.js";
  // Full-screen viewer: swipe between photos, pull down to close,
  // pull up for the info sheet, pinch / double-tap zoom, live photos.
  import { onDestroy } from "svelte";
  import Icon from "../ui/Icon.svelte";
  import InfoSheet from "./InfoSheet.svelte";
  import MediaPane from "./MediaPane.svelte";
  import MotionKeyEditor from "./MotionKeyEditor.svelte";
  import { apiFetch } from "../lib/core/net.js";
  import { gxAb, gxXm, previewUrl, groupKey, groupLabel } from "../lib/core/media.js";
  import { BXI, BX_SKIP, BX_CHROME } from "../lib/core/info.js";
  import { gxFavS, gxFavLoad, gxFavToggle } from "../lib/core/backstack.js";
  import { gxNbOk } from "../lib/core/session.js";
  import { closeOnBack, watch } from "../lib/hooks.svelte.js";

  let { items: i, index: u, timeZone: l, onIndexChange: a, onClose: f } = $props();

  // refs
  let fr = null,
    bg = null,
    tk = null,
    zr = null;
  const sh2 = { current: null },
    sb = { current: null };
  let tc = null,
    ds = null,
    zg = null,
    zt = null,
    an = false,
    tm,
    lp2 = null,
    lpOn = false,
    spr = 0,
    sheetEndT = 0;
  const zz = { s: 1, x: 0, y: 0 };
  // 0.72.7: will-change 는 CSS 에서 늘 붙여 둔다. 움직일 때마다 붙였다 떼면 합성 층이 새로 생기고 사라지며 사진 영역이 한 프레임 하얗게 비었다(화면 녹화로 확인).
  let rootEl = null,
    queued = 0,
    goT = 0;
  const act = () => {};
  const rmq = typeof matchMedia === "function" ? matchMedia("(prefers-reduced-motion: reduce)") : null;
  const reduced = () => !!(rmq && rmq.matches);
  const VH = typeof CSS !== "undefined" && CSS.supports && CSS.supports("height", "1dvh") ? "dvh" : "vh";
  const ic = new Map();
  let tick = $state(0);
  // 0.87.2: 앱처럼 열 때 위·아래 막대를 보이고, 손가락으로 끄는 동안(fing)에는 숨긴다
  let fing = $state(false);
  let ui = $state(true),
    sheet = $state(false),
    tall = $state(false),
    mpl = $state(null),
    rawOpen = $state(false);
  const mapOn = true;
  const ph0 = sh.gxFrom;

  // favourites: re-render when the shared set changes
  let favTick = $state(0);
  $effect(() => {
    const fx = () => favTick++;
    gxFavS.subs.add(fx);
    gxFavS.loaded || gxFavLoad();
    return () => gxFavS.subs.delete(fx);
  });
  closeOnBack(
    () => sheet,
    () => (sheet = false),
    1,
  );

  const d = $derived(i[u]);
  const m = $derived(u > 0),
    p = $derived(u < i.length - 1);
  const id = $derived(d?.id);
  const icGet = (k) => (tick, ic.get(k));
  const fav = $derived((favTick, !!(id && gxFavS.ids.has(id))));

  $effect(() => {
    const e = () => f && f();
    (sh.gxVs = sh.gxVs || new Set()).add(e);
    const anim = () => {
      if (sh.gxVClosing || !fr || ds) return false;
      beginDismiss();
      endDismiss({ dx: 0, dy: 0, vs: 0, force: 1 });
      return true;
    };
    sh.gxVAnim = anim;
    return () => {
      sh.gxVs.delete(e);
      sh.gxVClosing = 0;
      if (sh.gxVAnim === anim) sh.gxVAnim = null;
    };
  });
  const arOf = (e) => {
    if (d.width && d.height) return d.width / d.height;
    const im = e && [...e.querySelectorAll("img")].find((x) => x.naturalWidth);
    return im ? im.naturalWidth / im.naturalHeight : ph0 && ph0.nw && ph0.nh ? ph0.nw / ph0.nh : 1;
  };
  // open animation from the tapped tile
  watch(
    () => [],
    () => {
      const g = sh.gxFrom;
      sh.gxFrom = null;
      const e = fr;
      if (!g || !e || !d || g.id !== d.id || !e.animate) return;
      act(900);
      if (reduced()) {
        e.animate([{ opacity: 0 }, { opacity: 1 }], { duration: 120 });
        return;
      }
      const vw = window.innerWidth,
        vh2 = window.innerHeight,
        ar = d.width && d.height ? d.width / d.height : g.nw && g.nh ? g.nw / g.nh : 1,
        iw = Math.min(vw, vh2 * ar),
        ih2 = iw / ar,
        c = g.r,
        s = Math.max(c.width / iw, c.height / ih2),
        dx = c.left + c.width / 2 - vw / 2,
        dy = c.top + c.height / 2 - vh2 / 2;
      e.animate(
        [
          { transform: `translate(${dx}px,${dy}px) scale(${s})`, clipPath: `inset(${(vh2 - c.height / s) / 2}px ${(vw - c.width / s) / 2}px)` },
          { transform: "translate(0,0) scale(1)", clipPath: "inset(0px 0px)" },
        ],
        { duration: 260, easing: "cubic-bezier(.2,.8,.2,1)" },
      );
      bg?.animate?.([{ opacity: 0 }, { opacity: 1 }], { duration: 200, easing: "ease-out" });
    },
  );
  $effect(() => {
    const fx = (e) => {
      const dd = e.detail || {};
      (dd.ids || []).forEach((id) => {
        const o = ic.get(id);
        if (o) {
          const al = (o.albums || []).filter((x) => x.id !== dd.id);
          if (!dd.undo) al.push({ id: dd.id, name: dd.name });
          ic.set(id, { ...o, albums: al });
        }
      });
      tick++;
    };
    window.addEventListener("gx:albadd", fx);
    return () => window.removeEventListener("gx:albadd", fx);
  });
  watch(
    () => [u],
    () => {
      mpl = null;
      rawOpen = false;
    },
  );
  watch(
    () => [u, id, !!((icGet(id) || {}).motion || {}).available],
    () => {
      if (!sh.gxLiveAuto || !d || d.type === "video") return;
      const mi = (ic.get(d.id) || {}).motion;
      (d.motion || (mi && mi.available)) && (mpl = d.id);
    },
  );
  const zApply = (a2) => {
    const e = zr,
      z = zz;
    if (!e) return;
    e.style.transition = a2 ? "transform .22s cubic-bezier(.2,.8,.2,1)" : "none";
    e.style.transform = z.s === 1 && !z.x && !z.y ? "" : `translate(${z.x}px,${z.y}px) scale(${z.s})`;
  };
  const zLim = () => {
    const z = zz,
      vw = window.innerWidth,
      vh2 = window.innerHeight,
      ar = arOf(fr),
      iw = Math.min(vw, vh2 * ar),
      ih2 = iw / ar,
      mx = Math.max(0, (iw * z.s - vw) / 2),
      my = Math.max(0, (ih2 * z.s - vh2) / 2);
    z.x = Math.max(-mx, Math.min(mx, z.x));
    z.y = Math.max(-my, Math.min(my, z.y));
  };
  const zTo = (s2, fx, fy, a2) => {
    const z = zz,
      k = window.innerWidth / 2,
      l2 = window.innerHeight / 2,
      r = s2 / z.s;
    z.x = fx - k - (fx - k - z.x) * r;
    z.y = fy - l2 - (fy - l2 - z.y) * r;
    z.s = s2;
    if (s2 <= 1.001) {
      z.s = 1;
      z.x = 0;
      z.y = 0;
    } else zLim();
    zApply(a2);
  };
  const zReset = () => {
    const z = zz;
    if (z.s !== 1 || z.x || z.y) {
      z.s = 1;
      z.x = 0;
      z.y = 0;
      zApply(false);
    }
  };
  watch(
    () => [u, sheet],
    () => zReset(),
  );
  watch(
    () => [u],
    () => {
      an = false;
      const t = tk;
      t && ((t.style.transition = "none"), (t.style.transform = ""));
      if (queued) {
        const q = queued;
        queued = 0;
        requestAnimationFrame(() => go(q));
      }
    },
  );
  // info for the current and neighbouring photos
  // 0.64.0: 지금 사진은 바로, 이웃은 350ms 가만히 머문 뒤에 (빠르게 넘기는 동안 지나치는 사진의 요청을 만들지 않는다)
  const loadInfo = (k) => {
    const it = i[k],
      c0 = it && ic.get(it.id);
    if (!it || (ic.has(it.id) && !(c0 && c0._err))) return;
    ic.set(it.id, null);
    const ld = (n) =>
      apiFetch(`${gxAb(it.id)}/info`)
        .then((r) => {
          ic.set(it.id, r), tick++;
          try {
            r && r.lat != null && r.lon != null && k !== u && sh.gxEnvPre && sh.gxEnvPre(gxAb(it.id));
          } catch { /* 의도: 진단 기록·미리 받기 실패는 화면에 영향 없음 */ }
        })
        .catch((e) => {
          if (n < 3) setTimeout(() => ld(n + 1), e && e.retryAfter ? Math.min(5, e.retryAfter) * 1000 : 700 * (n + 1));
          else {
            ic.set(it.id, { _err: (e && e.status) || 1 }), tick++;
            try {
              sh.gxNavLog && sh.gxNavLog("info-fail", { id: it.id, status: e && e.status });
            } catch { /* 의도: 진단 기록·미리 받기 실패는 화면에 영향 없음 */ }
          }
        });
    ld(0);
  };
  watch(
    () => [i, u],
    () => {
      loadInfo(u);
      const tm2 = setTimeout(() => {
        loadInfo(u - 1);
        loadInfo(u + 1);
      }, 350);
      return () => clearTimeout(tm2);
    },
  );
  // 이미지 미리 받기: 참조를 들고 있다가(최대 6개) 범위를 벗어나면 아직 받는 중인 것은 취소한다.
  // 바로 이웃(±1)의 mid 는 패널이 직접 받으므로, 여기서는 350ms 머문 뒤 ±2 의 mid 만 데워 둔다. preview(1600) 는 그 사진이 현재가 됐을 때만 받는다.
  const pre = new Map();
  const preWant = (urls) => {
    for (const [k, im] of pre)
      if (!urls.includes(k)) {
        if (!im.complete) im.src = "";
        pre.delete(k);
      }
    for (const k of urls)
      if (!pre.has(k)) {
        const im = new Image();
        im.decoding = "async";
        im.src = k;
        pre.set(k, im);
      }
  };
  watch(
    () => [i, u],
    () => {
      preWant([]);
      const tm2 = setTimeout(() => {
        preWant([...[i[u + 2], i[u - 2]].filter(Boolean).map((x) => gxXm(x.id))]);
      }, 350);
      return () => clearTimeout(tm2);
    },
  );
  onDestroy(() => {
    clearTimeout(tm);
    clearTimeout(goT);
    preWant([]);
    document.querySelectorAll(".gx-vacant").forEach((x) => x.classList.remove("gx-vacant"));
  });
  // 0.64.0: 전환이 끝났는지는 transitionend 로 판단하고(안전 타이머는 따로), 전환 중에 들어온 스와이프는 하나를 기억해 두었다가 이어서 한다.
  // 0.87.2: 앱처럼 사진 사이 14px, 넘기는 동안 옆 사진은 조금 작고(90%) 옅게 보였다가 자리를 잡는다
  const GAP = 14;
  function pg(dx, ms) {
    const t = tk;
    if (!t) return;
    const w = window.innerWidth + GAP;
    for (const e of t.children) {
      const k = +e.dataset.k;
      if (Number.isNaN(k)) continue;
      const dd = Math.min(1, Math.abs(k + dx / w));
      e.style.transition = ms ? `scale ${ms}ms cubic-bezier(.2,.8,.2,1),opacity ${ms}ms cubic-bezier(.2,.8,.2,1)` : "none";
      e.style.scale = String(1 - 0.1 * dd);
      e.style.opacity = String(1 - 0.45 * dd);
    }
  }
  function go(dir) {
    if (dir > 0 ? !p : !m) return;
    if (an) {
      queued = dir;
      return;
    }
    const t = tk;
    if (!t) return;
    an = true;
    act(900);
    let fin = false;
    const done = () => {
      if (fin) return;
      fin = true;
      clearTimeout(goT);
      t.removeEventListener("transitionend", onEnd);
      a(u + dir);
    };
    const onEnd = (ev) => ev.target === t && ev.propertyName === "transform" && done();
    if (reduced()) {
      t.style.transition = "none";
      t.style.transform = `translateX(${-dir * (window.innerWidth + GAP)}px)`;
      goT = setTimeout(done, 0);
      return;
    }
    t.addEventListener("transitionend", onEnd);
    t.style.transition = "transform .28s cubic-bezier(.2,.8,.2,1)";
    t.style.transform = `translateX(${-dir * (window.innerWidth + GAP)}px)`;
    pg(-dir * (window.innerWidth + GAP), 280);
    goT = setTimeout(done, 340);
  }
  // 0.64.0: 화면 크기·방향·폴더블 접힘/펼침이 바뀌면 확대 상태의 이동량을 새 크기에 맞게 다시 눌러 준다
  $effect(() => {
    const f = () => {
      if (zz.s > 1) {
        zLim();
        zApply(false);
      }
    };
    window.addEventListener("resize", f);
    const vv = window.visualViewport;
    vv && vv.addEventListener("resize", f);
    return () => {
      window.removeEventListener("resize", f);
      vv && vv.removeEventListener("resize", f);
    };
  });
  // 열 때 포커스를 뷰어로 옮기고, 닫을 때 원래 자리로 돌려 준다
  $effect(() => {
    const prev = document.activeElement;
    rootEl && rootEl.focus && rootEl.focus({ preventScroll: true });
    return () => {
      prev && prev.isConnected && prev.focus && prev.focus({ preventScroll: true });
    };
  });
  // 마우스로 쓰는 화면(호버 가능 + 정밀 포인터)에서만 좌우 이동 버튼과 전체 화면 버튼을 보인다
  const pcOk = typeof matchMedia === "function" && matchMedia("(hover: hover) and (pointer: fine)").matches;
  let fsOn = $state(false);
  const fsOk = pcOk && typeof document !== "undefined" && !!document.fullscreenEnabled;
  $effect(() => {
    const f = () => (fsOn = !!document.fullscreenElement);
    document.addEventListener("fullscreenchange", f);
    return () => document.removeEventListener("fullscreenchange", f);
  });
  const toggleFs = () => {
    try {
      document.fullscreenElement ? document.exitFullscreen() : document.documentElement.requestFullscreen();
    } catch { /* 의도: 전체 화면을 못 켜도 화면은 그대로 */ }
  };
  $effect(() => {
    function _(P) {
      P.key === "Escape"
        ? sheet
          ? (sheet = false)
          : f()
        : P.key === "ArrowLeft"
          ? go(-1)
          : P.key === "ArrowRight"
            ? go(1)
            : (P.key === "i" || P.key === "I") && (sheet = !sheet);
    }
    window.addEventListener("keydown", _);
    return () => window.removeEventListener("keydown", _);
  });
  watch(
    () => [sheet],
    () => {
      sheet || (tall = false);
    },
  );
  // 0.82.5: PC(마우스, 넓은 화면)와 태블릿 가로는 정보 카드가 오른쪽(400px)에서 나온다. 사진은 위로 올리지 않고 남은 왼쪽 칸에 맞게 줄인다 (--bx-sk)
  const sideMq = typeof matchMedia === "function" ? matchMedia("(min-width: 900px) and (hover: hover) and (pointer: fine), (min-width: 900px) and (orientation: landscape)") : null;
  $effect(() => {
    const k = () => document.documentElement.style.setProperty("--bx-sk", String(Math.max(0.3, (window.innerWidth - 400) / window.innerWidth)));
    k();
    window.addEventListener("resize", k);
    return () => window.removeEventListener("resize", k);
  });
  // 좌우로 넘길 때: 끄는 도중이던 시트가 잠긴 채(overflow hidden·고정 높이) 남지 않게 모두 풀어 둔다
  watch(
    () => [u],
    () => {
      for (const b of document.querySelectorAll(".bx-root .bx-sheet-body")) b.style.removeProperty("overflow-y");
      for (const a of document.querySelectorAll(".bx-root .bx-sheet")) {
        if (a._tp != null || a._sb) continue;
        a.style.removeProperty("height");
        a.style.removeProperty("max-height");
        a.style.removeProperty("transition");
      }
    },
  );
  // 0.86.3: 알림은 스낵바 하나로
  function say(t) {
    notice(t);
  }
  function soon(n) {
    say(n + " 기능은 준비 중이에요");
  }
  const clearInline = (e) => {
    e && (e.style.removeProperty("transition"), e.style.removeProperty("transform"), e.style.removeProperty("opacity"), e.style.removeProperty("clip-path"));
  };
  function vac(on) {
    document.querySelectorAll(".gx-vacant").forEach((x) => x.classList.remove("gx-vacant"));
    if (on) {
      const c = document.querySelector(`[data-gxid="${d.id}"]`);
      c && c.classList.add("gx-vacant");
    }
  }
  function beginDismiss() {
    const e = fr;
    if (!e) return;
    zReset();
    const vw = window.innerWidth,
      vh2 = window.innerHeight,
      ar = arOf(e),
      iw = Math.min(vw, vh2 * ar),
      ih2 = iw / ar;
    vac(true);
    ds = { vw, vh: vh2, iw, ih: ih2 };
    e.style.transition = "none";
    e.style.clipPath = "inset(0px 0px)";
    if (bg) bg.style.transition = "none";
    ui = false;
  }
  function endDismiss(c) {
    act(900);
    const e = fr,
      D = ds;
    ds = null;
    if (!e || !D) return;
    e.getBoundingClientRect();
    if (!c.force && Math.hypot(c.dx, c.dy) < 110 && !(c.dy > 40 && (c.vs || 0) > 0.5)) {
      e.style.transition = "transform .28s cubic-bezier(.2,.8,.2,1), clip-path .28s cubic-bezier(.2,.8,.2,1)";
      e.style.transform = "translate(0,0) scale(1)";
      e.style.clipPath = "inset(0px 0px)";
      if (bg) {
        bg.style.transition = "opacity .25s";
        bg.style.opacity = "1";
      }
      setTimeout(() => {
        clearInline(e);
        bg && bg.style.removeProperty("transition");
      }, 360);
      vac(false);
      return;
    }
    const cr = sh.gxCellRect && sh.gxCellRect(d.id);
    if (cr && cr.bottom > 0 && cr.top < D.vh && !reduced()) {
      const s = Math.max(cr.width / D.iw, cr.height / D.ih),
        s0 = 1 - Math.min(0.08, Math.hypot(c.dx, c.dy) / 2500),
        x0 = c.dx,
        y0 = c.dy,
        x1 = cr.left + cr.width / 2 - D.vw / 2,
        y1 = cr.top + cr.height / 2 - D.vh / 2,
        cx = (D.vw - cr.width / s) / 2,
        cy = (D.vh - cr.height / s) / 2,
        T = 300,
        t0 = performance.now(),
        bo = bg ? parseFloat(bg.style.opacity || "1") || 0 : 0;
      sh.gxVClosing = 1;
      e.style.transition = "none";
      if (bg) bg.style.transition = "none";
      const stp = (n) => {
        const p2 = Math.max(0, Math.min(1, (n - t0) / T)),
          k = 1 - Math.pow(1 - p2, 3.2);
        e.style.transform = `translate(${x0 + (x1 - x0) * k}px,${y0 + (y1 - y0) * k}px) scale(${s0 + (s - s0) * k})`;
        e.style.clipPath = `inset(${cy * k}px ${cx * k}px)`;
        if (bg) bg.style.opacity = String(bo * (1 - Math.min(1, p2 * 1.6)));
        if (p2 < 1) requestAnimationFrame(stp);
        else {
          vac(false);
          f();
        }
      };
      requestAnimationFrame(stp);
    } else {
      e.style.transition = "opacity .22s";
      e.style.opacity = "0";
      setTimeout(() => {
        vac(false);
        f();
      }, 220);
    }
  }
  function sheetDrag(p2) {
    act(600);
    p2 = Math.max(0, Math.min(1, p2));
    spr = p2;
    if (sideMq && sideMq.matches) return; // 옆 카드 배치(터치 되는 PC): 끄는 동안 위아래로 움직이지 않고, 놓을 때 열고 닫기만 한다
    const e = fr,
      s = sh2.current;
    if (e) {
      e.style.transition = "none";
      e.style.transform = `translateY(${-30 * p2}${VH})`;
    }
    if (s) {
      s.style.transition = "none";
      s.style.transform = `translateY(${(1 - p2) * 100}%)`;
      s.style.opacity = String(Math.min(1, p2 * 1.8));
      s.style.visibility = "visible";
    }
  }
  function tallBounds() {
    const v = window.innerHeight;
    return [v * 0.6, v * 0.92];
  }
  function tallDrag(dy) {
    const s = sh2.current;
    if (!s) return;
    act(600);
    clearTimeout(s._tt);
    const sb2 = sb.current;
    s._sb = sb2;   // 끝날 때 "이" 시트를 풀어야 한다 (그사이 옆 사진으로 넘어가면 sb.current 는 다른 시트)
    if (sb2) {
      sb2.style.overflowY = "hidden";
      sb2.scrollTop = 0;
    }
    const [lo2, hi] = tallBounds(),
      hgt = Math.max(lo2, Math.min(hi, tall ? hi - dy : lo2 - dy));
    s._s = null;
    s.style.transition = "none";
    s.style.height = s.style.maxHeight = hgt + "px";
    s._tp = (hgt - lo2) / (hi - lo2);
  }
  function tallEnd(c) {
    const s = sh2.current;
    if (!s) return;
    const p2 = s._tp == null ? (tall ? 1 : 0) : s._tp,
      vs = c.vs || 0,
      open = tall ? !(p2 < 0.65 || vs > 0.5) : p2 > 0.3 || vs < -0.5,
      [lo2, hi] = tallBounds();
    s.style.transition = "height .3s cubic-bezier(.2,.8,.2,1),max-height .3s cubic-bezier(.2,.8,.2,1)";
    s.style.height = s.style.maxHeight = (open ? hi : lo2) + "px";
    s._tp = null;
    tall = open;
    clearTimeout(s._tt);
    const sb3 = s._sb || sb.current;
    s._sb = null;
    s._tt = setTimeout(() => {
      s.style.removeProperty("transition");
      s.style.removeProperty("height");
      s.style.removeProperty("max-height");
      sb3 && sb3.style.removeProperty("overflow-y");
    }, 340);
  }
  function sheetEnd(open) {
    act(700);
    const e = fr,
      s = sh2.current,
      T = "transform .42s cubic-bezier(.16,1,.3,1)";
    e && e.getBoundingClientRect();
    s && s.getBoundingClientRect();
    if (e && e.style.transform) {
      e.style.transition = T;
      e.style.transform = open ? `translateY(-30${VH})` : "none";
    }
    if (s && s.style.transform) {
      s.style.transition = T + ",opacity .3s ease-out";
      s.style.transform = open ? "none" : "translateY(100%)";
      s.style.opacity = open ? "1" : "0";
    }
    sheet = open;
    clearTimeout(sheetEndT);
    sheetEndT = setTimeout(() => {
      for (const x of [fr, sh2.current])
        x && (x.style.removeProperty("transition"), x.style.removeProperty("transform"), x.style.removeProperty("opacity"), x.style.removeProperty("visibility"));
    }, 460);
  }
  function ts(e) {
    act(60000);
    if (!sheet && d.type !== "video" && !an && !(e.target.closest && e.target.closest(BX_CHROME + ",.bx-sheet"))) {
      const z = zz;
      if (e.touches.length === 2) {
        tc = null;
        const a2 = e.touches[0],
          c2 = e.touches[1];
        zg = { m: "pinch", d0: Math.hypot(a2.clientX - c2.clientX, a2.clientY - c2.clientY) || 1, s0: z.s };
        return;
      }
      if (e.touches.length === 1 && z.s > 1) {
        tc = null;
        zg = { m: "pan", x: e.touches[0].clientX, y: e.touches[0].clientY, tx: z.x, ty: z.y, t: Date.now(), mv: 0 };
        return;
      }
    }
    clearTimeout(lp2);
    lp2 = null;
    if (
      (e.target.closest && e.target.closest(BX_CHROME + ",.gx-play,.gx-verr,media-control-bar,media-time-range,media-volume-range,media-play-button,media-mute-button,media-fullscreen-button,media-playback-rate-button,.gx-vnav")) ||
      an ||
      e.touches.length !== 1 ||
      (e.target.tagName === "VIDEO" && !e.target.closest("media-controller") && !e.target.hasAttribute("data-live") && e.touches[0].clientY > window.innerHeight - 96)
    ) {
      tc = null;
      return;
    }
    tc = {
      vid: e.target.tagName === "VIDEO",
      top: sb.current ? sb.current.scrollTop : 0,
      sheet: !!(e.target.closest && e.target.closest(".bx-sheet")),
      x: e.touches[0].clientX,
      y: e.touches[0].clientY,
      dx: 0,
      dy: 0,
      lx: e.touches[0].clientX,
      ly: e.touches[0].clientY,
      mode: null,
      t: Date.now(),
    };
    {
      const mi = (ic.get(d.id) || {}).motion;
      if (!sheet && d.type !== "video" && (d.motion || (mi && mi.available)) && zz.s <= 1 && !tc.sheet) {
        lp2 = setTimeout(() => {
          lp2 = null;
          const c = tc;
          if (!c || c.mode || Math.abs(c.dx) + Math.abs(c.dy) > 10) return;
          c.mode = "lp";
          lpOn = true;
          try {
            navigator.vibrate && navigator.vibrate(12);
          } catch { /* 의도: 브라우저가 그 기능을 지원하지 않거나 허용하지 않으면 건너뜀 */ }
          sh.gxLiveAuto = true;
          mpl = d.id;
        }, 420);
      }
    }
  }
  function tmv(e) {
    if (lp2 && tc && e.touches[0] && Math.abs(e.touches[0].clientX - tc.x) + Math.abs(e.touches[0].clientY - tc.y) > 10) {
      clearTimeout(lp2);
      lp2 = null;
    }
    const g = zg;
    if (g) {
      const z = zz;
      if (g.m === "pinch" && e.touches.length === 2) {
        const a2 = e.touches[0],
          c2 = e.touches[1],
          dd = Math.hypot(a2.clientX - c2.clientX, a2.clientY - c2.clientY),
          fx = (a2.clientX + c2.clientX) / 2,
          fy = (a2.clientY + c2.clientY) / 2;
        if (g.fx != null) {
          z.x += fx - g.fx;
          z.y += fy - g.fy;
        }
        g.fx = fx;
        g.fy = fy;
        const s2 = Math.max(1, Math.min(5, (g.s0 * dd) / g.d0)),
          r = s2 / z.s,
          k = window.innerWidth / 2,
          l2 = window.innerHeight / 2;
        z.x = fx - k - (fx - k - z.x) * r;
        z.y = fy - l2 - (fy - l2 - z.y) * r;
        z.s = s2;
        zApply(false);
      } else if (g.m === "pan" && e.touches.length === 1) {
        const dx = e.touches[0].clientX - g.x,
          dy = e.touches[0].clientY - g.y;
        g.mv = Math.max(g.mv, Math.abs(dx) + Math.abs(dy));
        z.x = g.tx + dx;
        z.y = g.ty + dy;
        zLim();
        zApply(false);
      }
      return;
    }
    const c = tc;
    if (!c || e.touches.length !== 1) return;
    const x = e.touches[0].clientX,
      y = e.touches[0].clientY,
      nw = Date.now();
    c.vs = (y - c.ly) / Math.max(8, nw - (c.lt || c.t));
    c.vy = Math.max(c.vy || 0, c.vs);
    c.lt = nw;
    c.lx = x;
    c.ly = y;
    c.dx = x - c.x;
    c.dy = y - c.y;
    if (!c.mode && (Math.abs(c.dx) > 8 || Math.abs(c.dy) > 8)) c.mode = Math.abs(c.dy) > Math.abs(c.dx) ? (c.dy < 0 ? "u" : "d") : "h";
    if (c.sheet && ((c.mode === "u" && !tall) || (c.mode === "d" && tall)) && c.top <= 0) {
      c.tg = 1;
      tallDrag(c.dy);
      return;
    }
    if (c.sheet && c.mode && (c.mode === "u" || (c.mode === "d" && c.top > 0))) {
      tc = null;
      return;
    }
    if (c.mode === "h") {
      const t = tk;
      if (t) {
        let dx = c.dx;
        ((dx > 0 && !m) || (dx < 0 && !p)) && (dx *= 0.3);
        t.style.transition = "none";
        t.style.transform = `translateX(${dx}px)`;
        pg(dx);
        fing = true;
      }
    } else if (c.mode === "d" && sheet) {
      sheetDrag(1 - Math.max(0, c.dy) / (window.innerHeight * 0.6));
    } else if (c.mode === "d" && !sheet) {
      fing = true;
      if (!ds) beginDismiss();
      const D = ds,
        e2 = fr;
      if (e2 && D) {
        const dist = Math.hypot(c.dx, c.dy),
          sc2 = 1 - Math.min(0.08, dist / 2500);
        e2.style.transform = `translate(${c.dx}px,${c.dy}px) scale(${sc2})`;
        if (bg) bg.style.opacity = String(Math.max(0, 1 - dist / 180));
      }
    } else if (c.mode === "u" && !sheet) {
      sheetDrag(Math.max(0, -c.dy) / (window.innerHeight * 0.6));
    }
  }
  function lpEnd() {
    clearTimeout(lp2);
    lp2 = null;
    if (lpOn) lpOn = false;
  }
  function te(e) {
    fing = false;
    if (e.touches.length === 0) act(450);
    if (lpOn) {
      e.cancelable && e.preventDefault();
      lpEnd();
      tc = null;
      return;
    }
    clearTimeout(lp2);
    lp2 = null;
    const g = zg;
    if (g) {
      const z = zz;
      if (e.touches.length > 0) {
        const t0 = e.touches[0];
        zg = { m: "pan", x: t0.clientX, y: t0.clientY, tx: z.x, ty: z.y, t: Date.now(), mv: 99 };
        return;
      }
      zg = null;
      e.cancelable && e.preventDefault();
      if (g.m === "pinch") {
        if (z.s < 1.04) {
          z.s = 1;
          z.x = 0;
          z.y = 0;
        } else zLim();
        zApply(true);
      } else if (g.m === "pan" && g.mv < 10 && Date.now() - g.t < 300) {
        const now = Date.now(),
          lt = zt;
        if (lt && now - lt.t < 320 && Math.hypot(lt.x - g.x, lt.y - g.y) < 40) {
          zt = null;
          zTo(1, g.x, g.y, true);
        } else zt = { t: now, x: g.x, y: g.y };
      } else zLim(), zApply(true);
      return;
    }
    const c = tc;
    tc = null;
    if (!c) return;
    if (c.tg) {
      tallEnd(c);
      return;
    }
    const mv = Math.abs(c.dx) + Math.abs(c.dy);
    if (!c.mode && mv < 10 && Date.now() - c.t < 350) {
      if (c.sheet || c.vid) return;
      e.cancelable && e.preventDefault();
      if (sheet) {
        sheet = false;
        return;
      }
      if (d.type === "video") {
        ui = !ui;
        return;
      }
      const ct = e.changedTouches[0],
        now = Date.now(),
        lt = zt;
      if (lt && now - lt.t < 320 && Math.hypot(lt.x - ct.clientX, lt.y - ct.clientY) < 40) {
        zt = null;
        clearTimeout(ztTm);
        zTo(zz.s > 1 ? 1 : 2.5, ct.clientX, ct.clientY, true);
      } else {
        zt = { t: now, x: ct.clientX, y: ct.clientY };
        clearTimeout(ztTm);
        ztTm = setTimeout(() => {
          zt = null;
          ui = !ui;
        }, 240);
      }
      return;
    }
    if (c.mode === "d") {
      if (sheet) {
        sheetEnd(!(spr < 0.55 || (c.vs || 0) > 0.6));
        return;
      }
      endDismiss(c);
    } else if (c.mode === "u") {
      if (!sheet) {
        const o = spr > 0.4 || (c.vs || 0) < -0.6;
        sheetEnd(o);
        o && (ui = false);
      }
    } else if (c.mode === "h") {
      const w = window.innerWidth,
        v = Math.abs(c.dx) / Math.max(1, Date.now() - c.t),
        far = Math.abs(c.dx) > Math.max(60, w * 0.2) || (v > 0.45 && Math.abs(c.dx) > 24);
      if (far && (c.dx < 0 ? p : m)) go(c.dx < 0 ? 1 : -1);
      else {
        const t = tk;
        t && ((t.style.transition = "transform .3s cubic-bezier(.175,.885,.32,1.15)"), (t.style.transform = "translateX(0)"), pg(0, 300));
      }
    }
  }
  let ztTm = 0;

  const chrome = $derived(ui && !sheet && !fing);
  const cur = $derived(d ? icGet(d.id) || {} : {});
  // 0.87.2: 앱처럼 "12월 28일 (월)" (다른 해는 앞에 연도)
  const title = $derived(d && (cur.taken_at || d.taken_at) ? groupLabel(groupKey(cur.taken_at || d.taken_at, l, "day"), "day") : "");
  let favGo = $state(null);   // 0.87.2: 방금 켠 사진의 하트만 차오르는 효과
  const panes = $derived([u - 1, u, u + 1].filter((k) => i[k]).map((k) => ({ k, it: i[k] })));
  const refIf = (on, set) => (el) => {
    if (!on) return;
    set(el);
    return () => set(null, el);
  };
  const FOOT = [
    ["link", "링크 공유"],
    ["share", "공유"],
  ];
  let keyEdit = $state(null);
  const live = $derived(d && d.type !== "video" && (d.motion || (cur.motion && cur.motion.available)));
</script>

{#if d}
  <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_noninteractive_element_interactions -->
  <div
    role="dialog"
    aria-modal="true"
    aria-label="사진 보기"
    class="bx-root"
    tabindex="-1"
    bind:this={rootEl}
    ontouchstart={ts}
    ontouchmove={tmv}
    ontouchend={te}
    ontouchcancel={() => {
      fing = false;
      lpEnd();
      // 시트 높이를 끄는 중에 터치가 끊기면(동영상 컨트롤·시스템 제스처) 그대로 두면 그 시트가 스크롤 안 되는 채로 남았다
      const c = tc;
      tc = null;
      c && c.tg && tallEnd(c);
    }}
    oncontextmenu={(e) => {
      (lpOn || lp2 || d.motion) && e.preventDefault();
    }}
    onwheel={(e) => {
      if (sheet || d.type === "video" || (e.target.closest && e.target.closest(BX_SKIP))) return;
      act(450);
      zTo(Math.max(1, Math.min(5, zz.s * Math.exp(-e.deltaY / 300))), e.clientX, e.clientY, false);
    }}
    ondblclick={(e) => {
      if (sheet || d.type === "video" || (e.target.closest && e.target.closest(BX_SKIP))) return;
      act(600);
      zTo(zz.s > 1 ? 1 : 2.5, e.clientX, e.clientY, true);
    }}
    onmousedown={(e) => {
      if (e.button === 0 && zz.s > 1 && !sheet && !(e.target.closest && e.target.closest(BX_SKIP))) {
        const z = zz,
          m0 = { x: e.clientX, y: e.clientY, tx: z.x, ty: z.y };
        const mv = (P) => {
            z.x = m0.tx + P.clientX - m0.x;
            z.y = m0.ty + P.clientY - m0.y;
            zLim();
            zApply(false);
          },
          up2 = () => {
            removeEventListener("mousemove", mv);
            removeEventListener("mouseup", up2);
          };
        addEventListener("mousemove", mv);
        addEventListener("mouseup", up2);
      }
    }}
    onclick={(e) => {
      if (zz.s > 1 && e.detail > 0) return;
      e.detail > 0 &&
        !(e.target.closest && e.target.closest(BX_SKIP)) &&
        e.target.tagName !== "VIDEO" &&
        !(e.target.closest && e.target.closest("media-control-bar,media-time-range,media-volume-range,media-play-button,media-mute-button,media-fullscreen-button,media-playback-rate-button,.gx-vnav")) &&
        (sheet ? (sheet = false) : (ui = !ui));
    }}
  >
    <div bind:this={bg} class="bx-bg"></div>
    <div bind:this={tk} class="bx-track">
      {#each panes as P (P.it.id)}
        <div class="bx-pane{P.k === u ? ' bx-cur' : ''}" data-k={P.k - u} style:transform="translateX(calc({(P.k - u) * 100}% + {(P.k - u) * GAP}px))">
          <div class="bx-frame{sheet ? ' bx-frame-up' : ''}" {@attach refIf(P.k === u, (el, old) => (el ? (fr = el) : fr === old && (fr = null)))}>
            <div class="bx-zm" {@attach refIf(P.k === u, (el, old) => (el ? (zr = el) : zr === old && (zr = null)))}>
              <MediaPane
                item={P.it}
                ph={ph0 && ph0.id === P.it.id ? ph0.s : undefined}
                cur={P.k === u}
                mo={(icGet(P.it.id) || {}).motion}
                onPlay={() => (ui = false)}
                mp={mpl === P.it.id}
                onMEnd={() => (mpl = null)}
              />
            </div>
          </div>
          <InfoSheet
            it={P.it}
            cur2={P.k === u}
            nbw={P.k === u || !gxNbOk() ? 0 : 1}
            l={l}
            info={icGet(P.it.id)}
            tick={tick}
            sheet={sheet}
            tall={tall}
            mapOn={mapOn}
            rawOpen={rawOpen}
            ic={ic}
            shRef={sh2}
            sbRef={sb}
            onClose={() => (sheet = false)}
            onRaw={(v) => (rawOpen = v)}
            refresh={() => tick++}
            say={say}
          />
        </div>
      {/each}
    </div>
    {#if pcOk}
      {#if m}<button type="button" class="bx-pc bx-pc-l" aria-label="이전 사진" onclick={(e) => (e.stopPropagation(), go(-1))}><Icon b="chev" size={26} w={2} /></button>{/if}
      {#if p}<button type="button" class="bx-pc bx-pc-r" aria-label="다음 사진" onclick={(e) => (e.stopPropagation(), go(1))}><Icon b="chev" size={26} w={2} /></button>{/if}
    {/if}
    <header class="bx-top{chrome ? ' bx-show' : ''}">
      <button type="button" onclick={f} aria-label="뒤로" class="bx-ib"><Icon d="M19 12H5M12 19l-7-7 7-7" size={24} w={1.8} /></button>
      <span class="bx-top-t">{title}</span>
      <div class="bx-top-r">
        {#if fsOk}
          <button type="button" class="bx-ib" aria-label={fsOn ? "전체 화면 끝내기" : "전체 화면"} aria-pressed={fsOn} onclick={(e) => (e.stopPropagation(), toggleFs())}>
            <svg viewBox="0 0 24 24" width="22" height="22" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d={fsOn ? "M9 4v5H4M15 4v5h5M9 20v-5H4M15 20v-5h5" : "M4 9V4h5M20 9V4h-5M4 15v5h5M20 15v5h-5"} /></svg>
          </button>
        {/if}
        {#if live}
          <button
            type="button"
            aria-label={mpl === d.id ? "움직이는 사진 멈추기" : "움직이는 사진 재생"}
            class="bx-ib bx-live{mpl === d.id ? ' bx-live-on' : ''}"
            onclick={(e) => {
              e.stopPropagation();
              if (mpl === d.id) {
                sh.gxLiveAuto = false;
                mpl = null;
              } else {
                sh.gxLiveAuto = true;
                mpl = d.id;
              }
            }}
          >
            <svg viewBox="0 0 24 24" width="24" height="24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"
              ><circle cx="12" cy="12" r="9.5" />{#if mpl === d.id}<rect x="9" y="9" width="6" height="6" rx="1" fill="currentColor" stroke="none" />{:else}<path
                  d="M10.2 8.4v7.2l5.8-3.6z"
                  fill="currentColor"
                  stroke="none"
                />{/if}</svg
            >
          </button>
        {/if}
        <button
          type="button"
          aria-label="즐겨찾기"
          aria-pressed={fav}
          class="bx-ib{fav ? ' bx-fav' : ''}"
          onclick={() => {
            const was = id;
            // 0.88.0 (앱과 같게): 서버 답을 기다리지 않고 누르는 순간 차오른다 (즐겨찾기 표시도 먼저 바뀐다)
            favGo = fav ? null : was;
            gxFavToggle(id)
              .then((on) => say(on ? "즐겨찾기에 추가했어요" : "즐겨찾기에서 해제했어요"))
              .catch(() => ((favGo = null), say("즐겨찾기를 바꾸지 못했어요")));
          }}
        >
          <span class="bx-heart{fav ? ' bx-heart-on' : ''}{fav && favGo === id ? ' bx-heart-go' : ''}" aria-hidden="true"
            ><svg viewBox="0 0 24 24" width="22" height="22" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d={BXI.heart} /></svg
            ><svg class="bx-heart-f" viewBox="0 0 24 24" width="22" height="22" fill="currentColor" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d={BXI.heart} /></svg
          ></span>
        </button>
        <button
          type="button"
          aria-label="옵션 더보기"
          class="bx-ib"
          onclick={() =>
            sh.GxFt
              ? sh.GxFt.more(d, {
                  tags: (sh.gxTg && sh.gxTg[d.id]) || (ic.get(d.id) && ic.get(d.id).tags),
                  refresh: () => tick++,
                  deleted: () => f && f(),
                  info: () => {
                    sheet = true;
                    ui = false;
                  },
                })
              : soon("더보기")}
        >
          <Icon b="more" size={22} w={2.6} />
        </button>
      </div>
    </header>
    <footer class="bx-foot{chrome ? ' bx-show' : ''}">
      <div class="bx-foot-in">
        {#each FOOT as x (x[1])}
          <button
            type="button"
            class="bx-fb"
            onclick={() =>
              x[0] === "plus" && sh.axAdd
                ? sh.axAdd(d)
                : x[0] === "link" && sh.GxFt
                  ? sh.GxFt.link(d)
                  : sh.GxFt && x[0] === "share"
                    ? sh.GxFt.share(d)
                    : sh.GxFt && x[0] === "edit"
                      ? sh.GxFt.edit(d)
                      : soon(x[1])}
          >
            <Icon b={x[0]} size={22} w={1.8} /><span>{x[1]}</span>
          </button>
        {/each}
        {#if live}
          <!-- 0.88.17 (앱 0.21.34): 모션 포토·라이브 포토의 대표 사진 편집 -->
          <button type="button" class="bx-fb" onclick={() => (keyEdit = d)}>
            <Icon b="edit" size={22} w={1.8} /><span>편집</span>
          </button>
        {/if}
        <button
          type="button"
          class="bx-fb"
          onclick={() => {
            sheet = true;
            ui = false;
          }}
        >
          <Icon b="info" size={22} w={1.8} /><span>정보</span>
        </button>
      </div>
    </footer>

  </div>
{/if}
{#if keyEdit}<MotionKeyEditor item={keyEdit} onClose={() => (keyEdit = null)} />{/if}

<script>
  import { untrack } from "svelte";
  import { text, noFalse, fnOrNull, attachRef } from "../lib/dom.js";
  import { mxSc, mxTimeCached, mxTimeRange } from "../lib/core/map-data.js";
  import { MXT, MXT_STEPS, mxtOff, mxtLabel } from "../lib/core/map-sheet.js";
  import { watch } from "../lib/hooks.svelte.js";
// pill: 위쪽 알약 안에 그릴 때(0.61.0). 제목·닫기 단추 없이 안내 한 줄과 슬라이더만, 닫기는 알약의 '시간' 단추가 한다.
// scrub: 휴대폰 시간 보기 (0.88.3, 앱 TimeScrub 처럼 아래쪽 카드, 닫기 단추 없음. 나가기는 보기 메뉴로)
// loadTc: 날마다·칸마다 사진 수 (/api/map/time-cells, time.svelte.js tcLoad). 막대를 날 단위로 그린다 (0.88.6)
let { tz, onWin, onClose, pill = false, dock = false, scrub = false, loadTc = null } = $props();
// dock: 바텀시트 바로 위, 내 위치 단추 왼쪽에 붙어 시트와 함께 움직이는 모양 (0.62.10)
const slim = $derived(pill || dock || scrub);
let info = $state.raw((() => {
      const c0 = mxTimeCached(mxSc);
      return c0 ? "ok" : null;
    })());
const setInfo = (v) => { info = typeof v === "function" ? v(info) : v; };
let lab = $state.raw("");
const setLab = (v) => { lab = typeof v === "function" ? v(lab) : v; };

let rt = $state.raw(0);
const setRt = (v) => { rt = typeof v === "function" ? v(rt) : v; };
const boxR = { current: null };
const cvR = { current: null };
const S = { current: null };
if (!S.current)
    S.current = {
      lo: 0,
      hi: 1,
      a: 0,
      b: 1,
      ta: 0,
      tb: 1,
      t: null,
      W: 0,
      down: false,
      frac: 0,
      lm: 0,
      lx: 0,
      raf: 0,
      et: 0,
      hold: 0,
      months: [],
      mx: 1,
      off: 0,
      er: 0,
      en: 0,
      es: 0,
      lv: 0,
      dc: null,
    };
const T = S.current;
// 0.88.3: 막대에 보일 기간 (앱 TimeScrub.span 과 같게). 촬영 시각이 잘못 찍힌 몇 장이 앞뒤로 동떨어져 있으면 건너뛴다:
// 3년 넘게 떨어져 있고 모두 합쳐 1% 가 안 되는 끝자락. 앞으로의 날짜는 오늘까지.
function fit(d) {
    const now = Date.now(),
      at = (k, plus) => Date.UTC(+k.slice(0, 4), +k.slice(5, 7) - 1 + plus, 1),
      idx = (k) => +k.slice(0, 4) * 12 + +k.slice(5, 7);
    let lo = Date.parse(d.min),
      hi = Math.min(Date.parse(d.max), now);
    const off = mxtOff(tz, (lo + hi) / 2);
    let ms = (d.months || []).filter((m) => at(m[0], 0) - off <= now).sort((x, y) => (x[0] < y[0] ? -1 : 1));
    if (ms.length) {
      const tot = ms.reduce((s, m) => s + m[1], 0);
      let a = 0, b = ms.length - 1, cum = 0;
      for (let i = 0; i < ms.length - 1; i++) {
        cum += ms[i][1];
        if (cum * 100 >= tot) break;
        if (idx(ms[i + 1][0]) - idx(ms[i][0]) > 36) a = i + 1;
      }
      cum = 0;
      for (let i = ms.length - 1; i > a; i--) {
        cum += ms[i][1];
        if (cum * 100 >= tot) break;
        if (idx(ms[i][0]) - idx(ms[i - 1][0]) > 36) b = i - 1;
      }
      lo = Math.max(lo, at(ms[a][0], 0) - off);
      hi = Math.min(hi, at(ms[b][0], 1) - off);
      ms = ms.slice(a, b + 1);
    }
    hi = Math.max(hi, lo + 2 * MXT.D);
    Object.assign(T, { lo, hi, a: lo, b: hi, ta: lo, tb: hi, months: ms, mx: Math.max(1, ...ms.map((m) => m[1])), off: mxtOff(tz, (lo + hi) / 2) });
}
const winOf = (span) =>
    Math.max(MXT.winMin, Math.min(MXT.winMax, span / MXT.winDiv));
watch(() => [rt], () => {
    let dead = false,
      tm = 0,
      tries = 0;
    const go = () =>
      mxTimeRange(mxSc)
        .then((d) => {
          if (dead) return;
          if (d && d.pending) {
            if (++tries > 24) {
              setInfo("error");
              return;
            }
            tm = setTimeout(go, 1500);
            return;
          }
          if (!d || !d.count) {
            setInfo("empty");
            return;
          }
          if (T.down) return;
          fit(d);
          setInfo("ok");
        })
        .catch(() => {
          if (dead) return;
          if (++tries <= 3) tm = setTimeout(go, 2e3 * tries);
          else setInfo("error");
        });
    go();
    return () => {
      dead = true;
      clearTimeout(tm);
      clearTimeout(T.et);
      clearInterval(T.hold);
      cancelAnimationFrame(T.raf);
      cancelAnimationFrame(T.er);
    };
  });
const draw = () => {
    const cv = cvR.current,
      bx = boxR.current;
    if (!cv || !bx || T.hi <= T.lo) return;
    const w = bx.clientWidth,
      hh2 = bx.clientHeight,
      dpr = Math.min(3, window.devicePixelRatio || 1);
    if (!w || !hh2) return;
    if (
      cv.width !== Math.round(w * dpr) ||
      cv.height !== Math.round(hh2 * dpr)
    ) {
      cv.width = Math.round(w * dpr);
      cv.height = Math.round(hh2 * dpr);
    }
    const g = cv.getContext("2d");
    g.setTransform(dpr, 0, 0, dpr, 0, 0);
    g.clearRect(0, 0, w, hh2);
    const cs = getComputedStyle(bx),
      blue = cs.getPropertyValue("--bx-blue").trim() || "#2563eb",
      t3 = cs.getPropertyValue("--bx-t3").trim() || "#868e96",
      ln = cs.getPropertyValue("--bx-line2").trim() || "#d0d5dd";
    const span = T.b - T.a,
      X = (ms) => ((ms - T.a) / span) * w,
      bh2 = hh2 - 16;
    g.fillStyle = blue;
    if (T.dc) {
      // 0.88.6 (앱 TimeScrub 과 같게): 날마다 사진 수로, 너비 5px 쯤의 칸(최소 10개)마다 센다. 높이는 보이는 칸 가운데 가장 많은 칸 기준(선형, 최소 2px)
      const { first, pre, DS } = T.dc,
        cnt = (x, y) => {
          const a2 = Math.max(0, Math.min(pre.length - 1, x - first)),
            b2 = Math.max(0, Math.min(pre.length - 1, y - first));
          return b2 > a2 ? pre[b2] - pre[a2] : 0;
        };
      const nb = Math.max(10, Math.floor(w / 5)),
        bd = Math.max(1, Math.ceil(span / DS / nb)),
        bars = [];
      let most = 1;
      for (let d = Math.floor(T.a / DS / bd) * bd; d * DS < T.b; d += bd) {
        const n2 = cnt(d, d + bd);
        if (n2 > most) most = n2;
        bars.push([d, n2]);
      }
      g.globalAlpha = 0.45;
      for (const [d, n2] of bars) {
        if (!n2) continue;
        const x0 = Math.max(0, X(d * DS)),
          x1 = Math.min(w, X((d + bd) * DS)),
          bar = Math.max(2, (n2 / most) * (bh2 - 2));
        g.fillRect(x0, bh2 - bar, Math.max(1, x1 - x0 - 1), bar);
      }
    } else for (const [k, n2] of T.months) {
      g.globalAlpha = span < 90 * MXT.D ? 0.16 : 0.4;
      const y = +k.slice(0, 4),
        m = +k.slice(5, 7) - 1,
        x0 = X(Date.UTC(y, m, 1) - T.off),
        x1 = X(Date.UTC(y, m + 1, 1) - T.off);
      if (x1 < 0 || x0 > w) continue;
      const bar = Math.max(3, Math.sqrt(n2 / T.mx) * (bh2 - 4));
      g.fillRect(x0 + 0.5, bh2 - bar, Math.max(1, x1 - x0 - 1), bar);
    }
    g.globalAlpha = 1;
    g.strokeStyle = ln;
    g.lineWidth = 1;
    g.beginPath();
    g.moveTo(0, bh2 + 0.5);
    g.lineTo(w, bh2 + 0.5);
    g.stroke();
    g.fillStyle = t3;
    g.font = "10px system-ui,-apple-system,sans-serif";
    g.textBaseline = "top";
    const tick = (lms, label) => {
      const x = X(lms - T.off);
      if (x < -40 || x > w + 40) return;
      g.fillRect(Math.round(x), bh2, 1, 4);
      g.fillText(label, x + 3, bh2 + 3);
    };
    const unit = (u2, n2) =>
      (u2 === "h"
        ? MXT.H
        : u2 === "d"
          ? MXT.D
          : u2 === "m"
            ? 30.44 * MXT.D
            : 365.25 * MXT.D) * n2;
    const [u, n] =
        MXT_STEPS.find(([uu, nn]) => (unit(uu, nn) / span) * w >= 54) ||
        MXT_STEPS[MXT_STEPS.length - 1],
      l0 = T.a + T.off,
      l1 = T.b + T.off;
    if (u === "h" || u === "d") {
      const st = unit(u, n);
      for (let l = Math.floor(l0 / st) * st; l <= l1 + st; l += st) {
        const d = new Date(l),
          hr = d.getUTCHours(),
          day = d.getUTCDate(),
          mo = d.getUTCMonth() + 1;
        tick(
          l,
          u === "h"
            ? hr === 0
              ? `${mo}/${day}`
              : `${hr}시`
            : day === 1
              ? `${mo}월`
              : `${day}일`,
        );
      }
    } else {
      const d0 = new Date(l0);
      let y = d0.getUTCFullYear(),
        m = d0.getUTCMonth();
      if (u === "y") {
        m = 0;
        y = Math.floor(y / n) * n;
      } else m = Math.floor(m / n) * n;
      for (let i = 0; i < 400; i++) {
        const l = Date.UTC(y, m, 1);
        if (l > l1) break;
        const d = new Date(l);
        tick(
          l,
          u === "y"
            ? `${d.getUTCFullYear()}`
            : d.getUTCMonth() === 0
              ? `${d.getUTCFullYear()}`
              : `${d.getUTCMonth() + 1}월`,
        );
        m += u === "y" ? 12 * n : n;
      }
    }
    if (T.t != null) {
      const x = X(T.t),
        bw = Math.max(8, X(T.t + T.W / 2) - X(T.t - T.W / 2));
      g.fillStyle = blue;
      g.globalAlpha = 0.22;
      g.fillRect(x - bw / 2, 0, bw, bh2);
      g.globalAlpha = 1;
      g.fillRect(x - 1, 0, 2, bh2);
      g.beginPath();
      g.arc(x, 7, 7, 0, 7);
      g.fill();
      g.strokeStyle = "#fff";
      g.lineWidth = 2;
      g.stroke();
    }
  };
const run = () => {
    if (T.raf) return;
    const step = () => {
      T.raf = 0;
      const da = T.ta - T.a,
        db = T.tb - T.b;
      T.a += da * MXT.ease;
      T.b += db * MXT.ease;
      if (Math.abs(da) + Math.abs(db) < (T.tb - T.ta) * 0.002) {
        T.a = T.ta;
        T.b = T.tb;
      }
      draw();
      if (T.a !== T.ta || T.b !== T.tb) T.raf = requestAnimationFrame(step);
    };
    T.raf = requestAnimationFrame(step);
  };
watch(() => [info], () => {
    if (info !== "ok") return;
    draw();
    const ro2 = new ResizeObserver(draw);
    boxR.current && ro2.observe(boxR.current);
    return () => ro2.disconnect();
  });


const q = (ms) => new Date(Math.round(ms / 6e4) * 6e4).toISOString();

const fire = (final) => {
    clearTimeout(T.et);
    T.et = 0;
    if (T.t == null) return;
    // 0.88.6 (앱과 같게): 자료가 날 단위(UTC 날 번호)라 시간대도 날 경계로 맞추고, 글자도 그 날짜로
    const f = Math.floor((T.t - T.W / 2) / MXT.D) * MXT.D,
      t = Math.ceil((T.t + T.W / 2) / MXT.D) * MXT.D;
    setLab(mxtLabel(f, t, "UTC") + (T.lv ? `  ·  ${T.lv}단 확대` : ""));
    onWin({ f: q(f), t: q(t) }, final);
  };

const emit = (final) => {
    if (final) fire(true);
    else if (!T.et) T.et = setTimeout(() => fire(false), MXT.emitMs);
  };

const setAt = (fr) => {
    T.t = Math.max(T.lo, Math.min(T.hi, T.a + fr * (T.b - T.a)));
    T.frac = fr;
    T.W = winOf(T.tb - T.ta);
    emit(false);
    draw();
  };

const fracOf = (e) => {
    const r = boxR.current.getBoundingClientRect();
    return Math.max(0, Math.min(1, (e.clientX - r.left) / r.width));
  };

const holdTick = () => {
    if (!T.down || performance.now() - T.lm < MXT.zoomHold) return;
    const span = T.tb - T.ta;
    if (T.lv >= MXT.maxLv || span <= MXT.minSpan * 1.05) return;
    T.lv++;
    const s2 = Math.max(MXT.minSpan, span / MXT.zoomBy);
    T.ta = T.t - T.frac * s2;
    T.tb = T.ta + s2;
    T.W = winOf(s2);
    T.lm = performance.now();
    run();
    emit(false);
  };

const edgeTick = (now) => {
    T.er = 0;
    if (!T.down) return;
    const dt = Math.min(0.05, Math.max(0, (now - (T.en || now)) / 1e3));
    T.en = now;
    const full = T.hi - T.lo,
      span = T.tb - T.ta,
      Z = MXT.edgeZone;
    const d =
      T.frac < Z
        ? -(Z - T.frac) / Z
        : T.frac > 1 - Z
          ? (T.frac - (1 - Z)) / Z
          : 0;
    if (d && span < full * 0.98) {
      if (!T.es) T.es = now;
      const held = Math.min(1, (now - T.es) / MXT.edgeRamp);
      let s = span * (MXT.edgeV + MXT.edgeAcc * held) * d * dt;
      if (T.tb + s > T.hi) s = T.hi - T.tb;
      if (T.ta + s < T.lo) s = T.lo - T.ta;
      if (s) {
        T.ta += s;
        T.tb += s;
        T.a += s;
        T.b += s;
        T.t = Math.max(T.lo, Math.min(T.hi, T.a + T.frac * (T.b - T.a)));
        T.lm = performance.now();
        draw();
        emit(false);
      }
    } else T.es = 0;
    T.er = requestAnimationFrame(edgeTick);
  };

const down = (e) => {
    if (info !== "ok") return;
    e.preventDefault();
    try {
      boxR.current.setPointerCapture(e.pointerId);
    } catch { /* 의도: 브라우저가 그 기능을 지원하지 않거나 허용하지 않으면 건너뜀 */ }
    T.down = true;
    T.lm = performance.now();
    T.lx = e.clientX;
    setAt(fracOf(e));
    clearInterval(T.hold);
    T.hold = setInterval(holdTick, 90);
    T.es = 0;
    T.en = 0;
    cancelAnimationFrame(T.er);
    T.er = requestAnimationFrame(edgeTick);
  };

const move = (e) => {
    if (!T.down) return;
    if (Math.abs(e.clientX - T.lx) > 2) {
      T.lx = e.clientX;
      T.lm = performance.now();
    }
    setAt(fracOf(e));
  };

const up2 = () => {
    if (!T.down) return;
    T.down = false;
    clearInterval(T.hold);
    cancelAnimationFrame(T.er);
    T.er = 0;
    T.ta = T.lo;
    T.tb = T.hi;
    T.lv = 0;
    run();
    fire(true);
  };

const kd = (e) => {
    if (e.key === "Escape") {
      onClose && onClose();
      return;
    }
    const dir = e.key === "ArrowLeft" ? -1 : e.key === "ArrowRight" ? 1 : 0;
    if (!dir || info !== "ok") return;
    e.preventDefault();
    T.ta = T.a = T.lo;
    T.tb = T.b = T.hi;
    T.t = Math.max(
      T.lo,
      Math.min(T.hi, (T.t == null ? T.hi : T.t) + (dir * (T.hi - T.lo)) / 60),
    );
    T.W = winOf(T.hi - T.lo);
    fire(true);
    draw();
  };

// 0.88.6: 날마다 사진 수의 누적 (pre[i] = first 부터 first+i 전날까지)
watch(() => [], () => {
  let dead = false;
  loadTc &&
    loadTc().then((tc) => {
      if (dead || !tc || !tc.day.length) return;
      const first = tc.day[0],
        pre = new Float64Array(tc.day[tc.day.length - 1] - first + 2);
      for (let i = 0; i < tc.day.length; i++) pre[tc.day[i] - first + 1] += tc.cnt[i];
      for (let i = 1; i < pre.length; i++) pre[i] += pre[i - 1];
      T.dc = { first, pre, DS: tc.ds * 1e3 };
      draw();
    });
  return () => (dead = true);
});
$effect.pre(() => {
  if (T.lo === 0 && T.hi === 1) {
    const c0 = mxTimeCached(mxSc);
    if (c0) {
      fit(c0);
    }
  }
});
</script>
{#snippet ico(d, s = 20)}<svg
  viewBox="0 0 24 24"
  width={noFalse(s)}
  height={noFalse(s)}
  fill="none"
  stroke="currentColor"
  stroke-width="1.9"
  stroke-linecap="round"
  stroke-linejoin="round"
  aria-hidden="true"><path
    d={noFalse(d)}></path></svg>{/snippet}


<div
  class={"mx-time" + (pill ? " mx-tp" : "") + (dock ? " mx-td" : "") + (scrub ? " mx-ts" : "")}
  role="group"
  aria-label="시간 슬라이더"
  onclick={(e) => e.stopPropagation()}><div
    class="mx-time-h">{#if !slim}<b>시간</b>{/if}<span
      class={"mx-time-l" + (info === "error" ? " mx-time-retry" : "")}
      role={noFalse(info === "error" ? "button" : void 0)}
      onclick={fnOrNull(info === "error"
              ? () => {
                  setInfo(null);
                  setRt((n) => n + 1);
                }
              : void 0)}>{#if info === "empty"}위치가 있는 사진이 없어요{:else if info === "error"}불러오지 못했어요 · 눌러서 다시 시도{:else if info == null}불러오는 중{:else}{text(lab ||
                "끌어서 시간을 고르세요 \xB7 멈추면 확대돼요")}{/if}</span>{#if scrub}{:else if !slim}<button
      type="button"
      class="mx-time-x"
      aria-label="시간 슬라이더 닫기"
      onclick={onClose}>{@render ico("M6 6l12 12M18 6L6 18", 18)}</button>{:else}<button
      type="button"
      class="mx-time-xb"
      aria-label="시간 슬라이더 닫기 (기본 보기로)"
      onclick={onClose}>{@render ico("M7 7l10 10M17 7L7 17", 12)}</button>{/if}</div>{#if info === "ok"}<div
    {@attach attachRef(boxR)}
    class="mx-time-box"
    role="slider"
    tabindex="0"
    aria-label="시간"
    aria-valuetext={lab || "선택 안 함"}
    onpointerdown={down}
    onpointermove={move}
    onpointerup={up2}
    onpointercancel={up2}
    onkeydown={kd}><canvas
      {@attach attachRef(cvR)}></canvas></div>{/if}</div>

<style>
  .mx-td {
    position: absolute;
    top: auto;
    left: 14px;
    right: 68px;
    bottom: calc(100% + 14px);
    z-index: 5;
    padding: 6px 10px 4px;
  }
  .mx-td .mx-time-h {
    min-height: 18px;
  }
  .mx-td .mx-time-box {
    height: 48px;
  }
  /* 0.61.0: 위쪽 알약(tnb) 안의 시간 슬라이더. 알약이 화면 너비로 펼쳐지고, 버튼 줄 아래에 안내 한 줄과 슬라이더가 붙는다. */
  .mx-tp {
    position: relative;
    order: 99;
    flex: 1 0 100%;
    width: 100%;
    max-width: none;
    margin: 2px 0 0;
    padding: 0 8px 4px;
    border-radius: 0;
    background: none;
    box-shadow: none;
    animation: mx-tp-in 0.28s cubic-bezier(0.2, 0.8, 0.2, 1);
  }
  .mx-tp .mx-time-h {
    min-height: 18px;
  }
  .mx-tp .mx-time-box {
    height: 52px;
  }
  /* 0.72.3: 시간 슬라이더 블록 우상단 x 뱃지 (누르면 닫고 기본 보기로) */
  .mx-time-xb {
    position: absolute;
    top: -9px;
    right: -3px;
    z-index: 2;
    width: 24px;
    height: 24px;
    padding: 0;
    border: 0;
    border-radius: 50%;
    display: flex;
    align-items: center;
    justify-content: center;
    cursor: pointer;
    color: var(--bx-t1);
    background: var(--bx-canvas);
    box-shadow: 0 1px 4px rgba(0, 0, 0, 0.28);
  }
  .mx-time-xb::before {
    content: "";
    position: absolute;
    inset: -10px;
  }
  .mx-tp .mx-time-xb {
    top: -4px;
    right: 4px;
    background: var(--bx-subtle);
    box-shadow: none;
  }
  @keyframes mx-tp-in {
    from {
      opacity: 0;
      transform: translateY(-6px);
    }
  }
  :global(.gx-root .gx-header.gx-hpill:has(.mx-tp)) {
    left: 10px !important;
    border-radius: 24px;
  }
  :global(.gx-root .gx-header.gx-hpill.gx-hide:has(.mx-tp)) {
    transform: none;
    opacity: 1;
    pointer-events: auto;
  }
  :global(.gx-hpill:has(.mx-tp) .gx-actions) {
    flex-wrap: wrap;
    width: 100%;
  }
  :global(.gx-hpill:has(.mx-tp) .gx-avatar) {
    margin-left: auto;
  }
  @media (min-width: 900px) {
    :global(.gx-root .gx-header.gx-hpill:has(.mx-tp)) {
      left: auto !important;
      width: min(520px, calc(100vw - 20px));
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .mx-tp {
      animation: none;
    }
  }
</style>

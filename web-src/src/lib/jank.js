// 0.60.5 끊김 기록: 설정 > 문제 해결 > "동작 끊김 기록"
// 3초 뒤부터 8초 동안, 끊기는 동작(스크롤·시트·카드 열기 등)을 하는 사이의 프레임·긴 작업·입력 지연을 기록한다.
// 끝나면 요약 창이 뜨고 "복사"를 누르면 JSON 이 복사된다.
const SEC = 8;
const css = (el, s) => ((el.style.cssText = s), el);

function pct(a, p) {
  return a.length ? a[Math.min(a.length - 1, Math.floor(a.length * p))] : 0;
}

export function jankRecord() {
  dispatchEvent(new Event("gx-close-settings"));
  const chip = css(document.createElement("div"), "position:fixed;left:50%;top:calc(env(safe-area-inset-top) + 14px);transform:translateX(-50%);z-index:2147483000;padding:9px 16px;border-radius:999px;background:rgba(0,0,0,.82);color:#fff;font:600 14px system-ui,sans-serif;pointer-events:none");
  document.body.appendChild(chip);
  let c = 3;
  chip.textContent = `${c}초 뒤 ${SEC}초 동안 기록해요. 끊기는 동작을 준비하세요`;
  const tick = setInterval(() => {
    c--;
    if (c > 0) chip.textContent = `${c}초 뒤 ${SEC}초 동안 기록해요. 끊기는 동작을 준비하세요`;
    else {
      clearInterval(tick);
      start(chip);
    }
  }, 1000);
}

function start(chip) {
  const t0 = performance.now();
  const frames = [],
    longtasks = [],
    loaf = [],
    events = [],
    res = { n: 0, kb: 0, slow: 0 };
  let run = true,
    last = t0;
  const raf = (n) => {
    frames.push([n - t0, n - last]);
    last = n;
    run && requestAnimationFrame(raf);
  };
  requestAnimationFrame(raf);
  const obs = [];
  const watch = (type, fn, extra) => {
    try {
      const o = new PerformanceObserver((l) => l.getEntries().forEach(fn));
      o.observe({ type, buffered: false, ...(extra || {}) });
      obs.push(o);
    } catch { /* 의도: 브라우저가 그 기능을 지원하지 않거나 허용하지 않으면 건너뜀 */ }
  };
  watch("longtask", (e) => longtasks.push([Math.round(e.startTime - t0), Math.round(e.duration)]));
  watch("long-animation-frame", (e) =>
    loaf.push({
      at: Math.round(e.startTime - t0),
      d: Math.round(e.duration),
      blk: Math.round(e.blockingDuration || 0),
      render: Math.round((e.renderStart || 0) ? e.renderStart - e.startTime : 0),
      styleLayout: Math.round((e.styleAndLayoutStart || 0) ? e.styleAndLayoutStart - e.startTime : 0),
      scripts: (e.scripts || []).slice(0, 4).map((s) => ({ d: Math.round(s.duration), type: s.invokerType, fn: (s.invoker || "").slice(0, 60), src: (s.sourceURL || "").split("/").pop().slice(0, 40), fnName: (s.sourceFunctionName || "").slice(0, 40), forced: Math.round(s.forcedStyleAndLayoutDuration || 0) })),
    }),
  );
  watch("event", (e) => events.push([Math.round(e.startTime - t0), e.name, Math.round(e.duration), Math.round(e.processingStart - e.startTime)]), { durationThreshold: 16 });
  watch("resource", (e) => {
    res.n++;
    res.kb += Math.round((e.transferSize || e.encodedBodySize || 0) / 1024);
    if (e.duration > 500) res.slow++;
  });
  const info = () => {
    const tab = (document.querySelector(".gx-tab-on span") || {}).textContent || "";
    return { tab, hash: location.pathname, imgs: document.images.length, nodes: document.getElementsByTagName("*").length, reels: !!document.querySelector(".rc-reels"), sheet: (document.querySelector(".mx-panel") || {}).className || "" };
  };
  const before = info();
  // JS 힙: performance.memory 가 없으면 null. 시작 값, 1초마다 잰 값 중 최대, 끝 값을 따로 둔다 (크로미움 계열만 지원, 값은 거칠게 뭉뚱그려질 수 있음)
  const heap = () => {
    try {
      return performance.memory ? performance.memory.usedJSHeapSize / 1048576 : null;
    } catch {
      return null;
    }
  };
  const heapStart = heap();
  let heapPeak = heapStart;
  let left = SEC;
  chip.style.background = "rgba(220,38,38,.9)";
  const upd = () => (chip.textContent = `● 기록 중 ${left}초 — 지금 동작하세요`);
  upd();
  const iv = setInterval(() => {
    const h = heap();
    if (h != null && (heapPeak == null || h > heapPeak)) heapPeak = h;
    left--;
    if (left > 0) upd();
  }, 1000);
  setTimeout(() => {
    clearInterval(iv);
    run = false;
    obs.forEach((o) => o.disconnect());
    chip.remove();
    const gaps = frames.slice(1).map((f) => f[1]).sort((a, b) => a - b);
    const worst = frames
      .slice(1)
      .filter((f) => f[1] > 33)
      .sort((a, b) => b[1] - a[1])
      .slice(0, 12)
      .map((f) => [Math.round(f[0]), Math.round(f[1])]);
    const out = {
      at: new Date().toISOString(),
      version: (window.GXV || "") + "",
      ua: navigator.userAgent,
      dpr: devicePixelRatio,
      screen: [innerWidth, innerHeight],
      before,
      after: info(),
      seconds: SEC,
      frames: frameStats(gaps, worst),
      heap: heapStats(heapStart, heapPeak, heap()),
      longtasks,
      loaf,
      slowEvents: events.slice(0, 40),
      resources: res,
    };
    summary(out);
  }, SEC * 1000);
}

// 프레임 간격(rAF 사이 ms) 통계. 예산 초과 = 간격이 (예산 + 허용 오차 1ms) 보다 큰 프레임.
// 8.33ms 는 120Hz, 16.67ms 는 60Hz 한 칸의 예산. 화면이 60Hz 로 도는 기기에서는 8.33 초과가 거의 100% 로 나오는 게 정상이므로 refreshHzGuess 를 같이 본다.
const TOL = 1;
function frameStats(gaps, worst) {
  const n = gaps.length;
  const over = (b) => {
    const c = gaps.filter((x) => x > b + TOL).length;
    return { n: c, pct: n ? +((100 * c) / n).toFixed(1) : 0 };
  };
  const p50 = pct(gaps, 0.5);
  return {
    n,
    p50: +p50.toFixed(1),
    p95: +pct(gaps, 0.95).toFixed(1),
    p99: +pct(gaps, 0.99).toFixed(1),
    max: Math.round(gaps[n - 1] || 0),
    refreshHzGuess: p50 ? Math.round(1000 / p50) : null,
    budgetTolMs: TOL,
    over8_33: over(8.33),
    over16_67: over(16.67),
    over33_33: over(33.33),
    over12_5: gaps.filter((x) => x > 12.5).length, // 예전 이름(0.67.0): 간격이 12.5ms 넘은 프레임 수. 120Hz 예산 초과가 아님
    over25: gaps.filter((x) => x > 25).length,
    over50: gaps.filter((x) => x > 50).length,
    over100: gaps.filter((x) => x > 100).length,
    worst,
  };
}
function heapStats(start, peak, end) {
  const r = (v) => (v == null ? null : +v.toFixed(1));
  return { unit: "MB", start: r(start), peakSampled1s: r(peak), end: r(end), delta: start == null || end == null ? null : r(end - start) };
}

function summary(out) {
  const box = css(document.createElement("div"), "position:fixed;left:12px;right:12px;bottom:calc(env(safe-area-inset-bottom) + 14px);z-index:2147483000;padding:14px;border-radius:16px;background:#111;color:#fff;font:13px/1.5 system-ui,sans-serif;box-shadow:0 8px 30px rgba(0,0,0,.4)");
  const f = out.frames;
  box.innerHTML = `<b style="font-size:14px">끊김 기록 결과</b><div style="margin-top:6px;opacity:.9">프레임 ${f.n}개 · 중앙 ${f.p50}ms · 95% ${f.p95}ms · 최대 ${f.max}ms<br>화면 약 ${f.refreshHzGuess || "?"}Hz · 8.33ms 넘음 ${f.over8_33.n}(${f.over8_33.pct}%) · 16.67ms 넘음 ${f.over16_67.n}(${f.over16_67.pct}%) · 33.33ms 넘음 ${f.over33_33.n}(${f.over33_33.pct}%)<br>50ms 넘음 ${f.over50} · 100ms 넘음 ${f.over100}<br>힙 ${out.heap.start == null ? "지원 안 함" : `${out.heap.start}→${out.heap.end}MB (차 ${out.heap.delta})`}<br>긴 작업 ${out.longtasks.length}개 · 긴 프레임 ${out.loaf.length}개 · 느린 입력 ${out.slowEvents.length}개</div>`;
  const row = css(document.createElement("div"), "display:flex;gap:8px;margin-top:10px");
  const mk = (t, fn, bg) => {
    const b = css(document.createElement("button"), `flex:1;padding:10px;border:0;border-radius:10px;background:${bg};color:#fff;font:600 14px system-ui`);
    b.textContent = t;
    b.onclick = fn;
    row.appendChild(b);
    return b;
  };
  const cp = mk("복사", () => {
    const s = JSON.stringify(out, null, 1);
    const ok = () => (cp.textContent = "복사했어요");
    (navigator.clipboard && navigator.clipboard.writeText ? navigator.clipboard.writeText(s) : Promise.reject()).then(ok, () => {
      const ta = document.createElement("textarea");
      ta.value = s;
      document.body.appendChild(ta);
      ta.select();
      try {
        document.execCommand("copy");
        ok();
      } catch {
        cp.textContent = "복사 못함";
      }
      ta.remove();
    });
  }, "#2563eb");
  mk("닫기", () => box.remove(), "#374151");
  box.appendChild(row);
  document.body.appendChild(box);
}

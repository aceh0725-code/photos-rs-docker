// 화면 이동 기록과 프레임 진단 (sh.GxDiag, __gxNavLog).
// public/assets/dg-p39.js 를 모듈로 옮긴 것이다. 동작은 같고, 시작할 때 lib/core/boot.js 가 install() 을 한 번 부른다.
import { sh } from "../core/shared.js";
/* 화면 이동(뒤로가기) 기록 (0.40.7): history 조작과 popstate, 종료 안내가 뜬 순간을 sh.gxLog 에 남긴다 (사진 정보는 담지 않는다). */
export function install() {
  (function () {
  if (sh.gxNavHook) return; sh.gxNavHook = 1;
  function lg(k, d) { try { var L = sh.gxLog || (sh.gxLog = []); d = d || {}; d.k = k; d.t = Math.round(performance.now()); var ly = sh.gxLy; if (ly) { d.ly = ly.s.length; if (ly.ign) d.ign = ly.ign; if (ly.pend) d.pend = ly.pend; } d.len = history.length; var st = history.state; d.st = st ? Object.keys(st)[0] : null; L.push(d); if (L.length > 300) L.splice(0, L.length - 300); } catch (e) {} }
  try {
    var H = History.prototype, ps = H.pushState, rs = H.replaceState, bk = H.back;
    H.pushState = function () { var r = ps.apply(this, arguments); lg("push"); return r; };
    H.replaceState = function () { var r = rs.apply(this, arguments); lg("replace"); return r; };
    H.back = function () { lg("back"); return bk.apply(this, arguments); };
  } catch (e) {}
  addEventListener("popstate", function () { lg("pop"); }, true);
  sh.gxNavLog = lg;
  /* 앱이 닫힌 뒤에도 마지막 기록을 볼 수 있게 저장해 두고, 다음 실행 때 앞에 붙인다 */
  var NK = "gx.navlog";
  try { var prev = JSON.parse(localStorage.getItem(NK) || "[]"); if (prev.length) { prev.push({ k: "restart", t: 0 }); sh.gxLog = prev.concat(sh.gxLog || []); } } catch (e) {}
  function keep() { try { localStorage.setItem(NK, JSON.stringify((sh.gxLog || []).slice(-80))); } catch (e) {} }
  var kt = 0, lg0 = lg; lg = function (k, d) { lg0(k, d); clearTimeout(kt); kt = setTimeout(keep, 600); }; sh.gxNavLog = lg;
  addEventListener("pagehide", keep); document.addEventListener("visibilitychange", function () { if (document.visibilityState === "hidden") keep(); });
})();

  (function () {
  if (sh.GxDiag) return;
  var KEY = "gx.diag", FPS = "gx.diagfps", D = { err: [], lt: [], fps: null, loaf: [] };
  try { var o = JSON.parse(localStorage.getItem(KEY) || "null"); if (o) { D.err = o.err || []; D.lt = o.lt || []; D.fps = o.fps || null; D.loaf = o.loaf || []; } } catch (e) {}
  var st = 0;
  function save() { clearTimeout(st); st = setTimeout(function () { try { localStorage.setItem(KEY, JSON.stringify({ err: D.err.slice(-40), lt: D.lt.slice(-60), fps: D.fps, loaf: D.loaf.slice(-40) })); } catch (e) {} }, 1500); }
  function push(a, x, n) { a.push(x); while (a.length > n) a.shift(); save(); }
  window.addEventListener("error", function (e) { push(D.err, { t: Date.now(), m: String(e.message || "").slice(0, 200), s: String(e.filename || "").split("/").pop() + ":" + (e.lineno || 0) }, 40); });
  window.addEventListener("unhandledrejection", function (e) { var r = e.reason; push(D.err, { t: Date.now(), m: ("rejection: " + (r && (r.message || r.status || r))).toString().slice(0, 200) }, 40); });
  try { new PerformanceObserver(function (l) { l.getEntries().forEach(function (x) { if (x.duration >= 50) push(D.lt, { t: Date.now(), d: Math.round(x.duration) }, 60); }); }).observe({ type: "longtask", buffered: false }); } catch (e) {}
  /* Long Animation Frame: 느린 프레임에서 어느 스크립트(파일:함수)가 얼마나 걸렸는지, 렌더·스타일·레이아웃에 얼마나 걸렸는지 남긴다 (Chrome 123+). */
  try {
    new PerformanceObserver(function (l) {
      l.getEntries().forEach(function (x) {
        if (x.duration < 80) return;
        var sc = (x.scripts || []).slice().sort(function (a, b) { return b.duration - a.duration; }).slice(0, 3).map(function (q) {
          return { d: Math.round(q.duration), f: String(q.sourceURL || "").split("/").pop().split("?")[0], fn: String(q.sourceFunctionName || q.invoker || "").slice(0, 40), ty: q.invokerType, fl: Math.round(q.forcedStyleAndLayoutDuration || 0) };
        });
        push(D.loaf, { t: Date.now(), d: Math.round(x.duration), blk: Math.round(x.blockingDuration || 0), rs: Math.round(x.renderStart ? x.renderStart - x.startTime : 0), sl: Math.round(x.styleAndLayoutStart ? x.startTime + x.duration - x.styleAndLayoutStart : 0), sc: sc }, 40);
      });
    }).observe({ type: "long-animation-frame", buffered: false });
  } catch (e) {}
  var raf = 0, last = 0;
  function fpsOn() { try { return localStorage.getItem(FPS) === "1"; } catch (e) { return false; } }
  function loop(n) {
    if (!fpsOn()) { raf = 0; last = 0; return; }
    if (last && !document.hidden) {
      var dt = n - last, f = D.fps || (D.fps = { n: 0, b: [0, 0, 0, 0, 0], max: 0 });
      if (dt < 1000) {
        f.n++; f.b[dt <= 17.5 ? 0 : dt <= 25 ? 1 : dt <= 34 ? 2 : dt <= 50 ? 3 : 4]++; if (dt > f.max) f.max = Math.round(dt);
        /* 0.57.1: 0.5ms 단위 분포 (100ms 넘으면 맨 끝 칸). P50·P95·P99 와 120Hz(8.33ms)·60Hz(16.67ms) 예산 초과 비율을 낸다 */
        var h = f.h || (f.h = []); var k = Math.min(200, Math.round(dt * 2)); h[k] = (h[k] || 0) + 1;
      }
    }
    last = document.hidden ? 0 : n; raf = requestAnimationFrame(loop); save();
  }
  function pct(a, p) { if (!a.length) return null; var s = a.slice().sort(function (x, y) { return x - y; }); return Math.round(s[Math.min(s.length - 1, Math.floor(s.length * p))]); }
  /* 0.57.2: 기록 버퍼(1500개)가 차면 지금까지를 ACC 에 합산하고 비운다. 오래 써도 숫자가 멈추지 않는다 */
  var ACC = {}, ACCN = 0;
  function kind(e) { var p = e.name.replace(location.origin, "").split("?")[0]; return /\/thumbnail$/.test(p) ? "thumbnail" : /\/mid$/.test(p) ? "mid" : /\/preview$/.test(p) ? "preview" : /\/(video|motion|clip)$/.test(p) ? "video" : /^\/api\/timeline/.test(p) ? "timeline" : /^\/api\//.test(p) ? "api" : /\.(js|css)$/.test(p) ? "static" : null; }
  function bin(ms) { return Math.min(399, Math.round(Math.sqrt(Math.max(0, ms)) * 4)); }
  function unbin(b) { var r = b / 4; return r * r; }
  function fold(g, es) {
    es.forEach(function (e) {
      var k = kind(e); if (!k) return;
      var x = g[k] || (g[k] = { n: 0, sum: 0, h: {}, cache: 0, bytes: 0 });
      x.n++; x.sum += e.duration; var b = bin(e.duration); x.h[b] = (x.h[b] || 0) + 1;
      if (e.transferSize === 0 && e.decodedBodySize > 0) x.cache++; x.bytes += e.transferSize || 0;
    });
  }
  try { performance.addEventListener("resourcetimingbufferfull", function () { try { var es = performance.getEntriesByType("resource"); ACCN += es.length; fold(ACC, es); performance.clearResourceTimings(); } catch (e) {} }); } catch (e) {}
  function hp(h, n, p) { var ks = Object.keys(h).map(Number).sort(function (a, b) { return a - b; }), want = n * p, c = 0; for (var i = 0; i < ks.length; i++) { c += h[ks[i]]; if (c > want) return Math.round(unbin(ks[i])); } return ks.length ? Math.round(unbin(ks[ks.length - 1])) : null; }
  function res() {
    var g = JSON.parse(JSON.stringify(ACC)); fold(g, performance.getEntriesByType("resource"));
    var out = {};
    Object.keys(g).forEach(function (k) { var x = g[k]; out[k] = { n: x.n, avg_ms: Math.round(x.sum / x.n), p95_ms: hp(x.h, x.n, 0.95), cache_hit: Math.round(100 * x.cache / x.n) + "%", kb: Math.round(x.bytes / 1024) }; });
    if (ACCN) out._folded = ACCN;
    return out;
  }
  async function snapshot() {
    var o = { at: new Date().toISOString(), ua: navigator.userAgent, lang: navigator.language };
    try { o.version = (await (await fetch("/version.json", { cache: "no-store" })).json()).v; } catch (e) {}
    o.screen = { w: screen.width, h: screen.height, dpr: window.devicePixelRatio, vw: innerWidth, vh: innerHeight };
    try { o.standalone = matchMedia("(display-mode: standalone)").matches; o.reduceMotion = matchMedia("(prefers-reduced-motion: reduce)").matches; o.dark = matchMedia("(prefers-color-scheme: dark)").matches; } catch (e) {}
    var c = navigator.connection; if (c) o.net = { type: c.type, eff: c.effectiveType, downlink: c.downlink, rtt: c.rtt, saveData: c.saveData };
    o.hw = { cores: navigator.hardwareConcurrency, mem_gb: navigator.deviceMemory };
    try { if (performance.memory) o.jsHeapMB = Math.round(performance.memory.usedJSHeapSize / 1048576); } catch (e) {}
    try { var b = await navigator.getBattery(); o.battery = { level: Math.round(b.level * 100), charging: b.charging }; } catch (e) {}
    try { var rg = await navigator.serviceWorker.getRegistration(); o.sw = rg ? { active: rg.active && rg.active.state, waiting: !!rg.waiting, controlled: !!navigator.serviceWorker.controller } : null; } catch (e) {}
    try { var cn = await caches.keys(), cs = {}; for (var i = 0; i < cn.length; i++) cs[cn[i]] = (await (await caches.open(cn[i])).keys()).length; o.caches = cs; } catch (e) {}
    try { var ls = {}; ["gx.mc", "gx.cfg", "gx.gv", "gx.gvm", "gx.theme", "gx.lang", "gx.scope", "gx.diagfps"].forEach(function (k) { var v = localStorage.getItem(k); if (v != null) ls[k] = v.slice(0, 80); }); o.settings = ls; } catch (e) {}
    o.resources = res();
    try { var nv = performance.getEntriesByType("navigation")[0]; if (nv) o.navigation = { dcl_ms: Math.round(nv.domContentLoadedEventEnd), load_ms: Math.round(nv.loadEventEnd) }; } catch (e) {}
    try { o.pinch = JSON.parse(localStorage.getItem("gx.geperf") || "[]"); } catch (e) { o.pinch = []; }
    o.navlog = (sh.gxLog || []).slice(-150);
    try { o.grid_play = sh.gvState ? sh.gvState() : null; } catch (e) {}
    try { var rr = await fetch("/api/diag/resources", { credentials: "same-origin", cache: "no-store" }); if (rr.ok) o.server = (await rr.json()).text; } catch (e) {}   /* 0.57.2: 관리자만 (서버 클립·ffmpeg 잠금·메모리) */
    try {   // 0.57.2: 썸네일이 멈췄을 때 — 지금 화면에서 다 받지 못한 썸네일 수, 최근 실패 기록
      var im = [].slice.call(document.querySelectorAll("img")).filter(function (x) { return /\/(thumbnail|mid)(\?|$)/.test(x.currentSrc || x.src || ""); });
      o.thumbs = { on_screen: im.length, loading_now: im.filter(function (x) { return !x.complete; }).length, broken_now: im.filter(function (x) { return x.complete && !x.naturalWidth; }).length,
        no_src_tiles: document.querySelectorAll("[data-gxid] img:not([src])").length, failed_recent: (sh.gxThumbErr || []).slice(-60),
        sw_controlled: !!(navigator.serviceWorker && navigator.serviceWorker.controller) };
    } catch (e) {}
    o.errors = D.err.slice(-40);
    o.loaf = D.loaf.slice(-40);
    o.longtasks = { count: D.lt.length, worst_ms: D.lt.reduce(function (a, x) { return Math.max(a, x.d); }, 0), recent: D.lt.slice(-20) };
    if (D.fps && D.fps.n) {
      var f = D.fps; o.frames = { n: f.n, le17: f.b[0], le25: f.b[1], le34: f.b[2], le50: f.b[3], gt50: f.b[4], max_ms: f.max, smooth_pct: Math.round(100 * f.b[0] / f.n) };
      if (f.h) {
        /* 화면 갱신 시각은 ±1ms 쯤 흔들리므로 예산 + 1ms 를 넘을 때 초과로 센다 */
        var tot = 0, i; for (i = 0; i <= 200; i++) tot += f.h[i] || 0;
        var q = function (p) { var c = 0, want = tot * p; for (var j = 0; j <= 200; j++) { c += f.h[j] || 0; if (c >= want) return j / 2; } return 100; };
        var over = function (ms) { var c = 0; for (var j = 0; j <= 200; j++) if (j / 2 > ms) c += f.h[j] || 0; return Math.round(1000 * c / tot) / 10; };
        var p50 = q(0.5);
        o.frames.p50_ms = p50; o.frames.p95_ms = q(0.95); o.frames.p99_ms = q(0.99);
        o.frames.hz_est = p50 > 0 ? Math.round(1000 / p50) : null;
        o.frames.over_8_33_pct = over(9.33); o.frames.over_16_67_pct = over(17.67); o.frames.over_33_pct = over(34.33);
      }
    }
    return o;
  }
  sh.GxDiag = {
    snapshot: snapshot,
    text: async function () { return JSON.stringify(await snapshot(), null, 1); },
    download: async function () {
      var t = await sh.GxDiag.text(), a = document.createElement("a");
      a.href = URL.createObjectURL(new Blob([t], { type: "application/json" })); a.download = "photos-diag-" + new Date().toISOString().replace(/[:.]/g, "-").slice(0, 19) + ".json";
      document.body.appendChild(a); a.click(); setTimeout(function () { URL.revokeObjectURL(a.href); a.remove(); }, 1500);
    },
    copy: async function () { var t = await sh.GxDiag.text(); try { await navigator.clipboard.writeText(t); return true; } catch (e) { return false; } },
    reset: function () { sh.gxLog = []; try { localStorage.removeItem("gx.navlog"); } catch (e) {} D.err = []; D.lt = []; D.fps = null; try { localStorage.removeItem(KEY); localStorage.removeItem("gx.geperf"); } catch (e) {} try { performance.clearResourceTimings(); } catch (e) {} ACC = {}; ACCN = 0; },
    fps: function (on) { try { localStorage.setItem(FPS, on ? "1" : "0"); } catch (e) {} if (on && !raf) raf = requestAnimationFrame(loop); },
    fpsOn: fpsOn,
    counts: function () { var p = []; try { p = JSON.parse(localStorage.getItem("gx.geperf") || "[]"); } catch (e) {} return { err: D.err.length, lt: D.lt.length, pinch: p.length, fps: D.fps ? D.fps.n : 0 }; },
  };
  try { performance.setResourceTimingBufferSize(1500); } catch (e) {}
  if (fpsOn()) raf = requestAnimationFrame(loop);
})();
}

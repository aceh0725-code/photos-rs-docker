// 타임라인 스크롤 위치 보호.
// public/assets/sp-p39.js 를 모듈로 옮긴 것이다. 동작은 같고, 불러오는 순서만 boot.js 가 정한다.
import { sh } from "./shared.js";
/* 타임라인 스크롤 위치 보호 (0.40.7): 영상·사진을 보고 닫았을 때, 폴더 경로로 갔다 돌아왔을 때, 화면이 다시 불러와졌을 때 맨 위(최근 사진)로 튀지 않게 한다.
   - 스크롤 요소가 새로 만들어져도 따라가도록 문서 전체에서 scroll 을 잡는다 (예전 판은 처음 찾은 요소만 봤다).
   - 손가락이 움직이지 않았는데 한 번에 크게 위로 뛰면(또는 맨 위로 가면) 되돌린다. 목록이 다시 길어질 때까지 최대 5초 동안 시도한다.
   - 그리드 엔진(핀치)이 직접 옮긴 스크롤은 sh.gxGeAt 로 알려 받아 건드리지 않는다.
   - 튄 일은 진단 기록(sh.gxLog)에 남는다. */
var SS = "gx.sp", last = 0, touch = 0, ignore = 0, el = null, tmr = 0, holdId = 0;
function now() { return Date.now(); }
function lg(k, d) { try { var L = sh.gxLog || (sh.gxLog = []); d = d || {}; d.k = k; d.t = Math.round(performance.now()); L.push(d); if (L.length > 300) L.splice(0, L.length - 300); } catch (e) {} }
function scope() { try { return localStorage.getItem("gx.scope") || ""; } catch (e) { return ""; } }
function save(y) { try { sessionStorage.setItem(SS, JSON.stringify({ y: y, t: now(), s: scope() })); } catch (e) {} }
try {
  var ls = Storage.prototype, si = ls.setItem, ri = ls.removeItem;
  ls.setItem = function (k) { if (k === "gx.scope" || k === "gx.ep") { ignore = now() + 4000; last = 0; try { sessionStorage.removeItem(SS); } catch (e) {} } return si.apply(this, arguments); };
  ls.removeItem = function (k) { if (k === "gx.tl") { ignore = now() + 4000; last = 0; try { sessionStorage.removeItem(SS); } catch (e) {} } return ri.apply(this, arguments); };
} catch (e) {}
["touchmove", "wheel", "keydown"].forEach(function (n) { addEventListener(n, function () { touch = now(); }, { passive: true, capture: true }); });
function intent() { return sh.gxIntent && performance.now() - sh.gxIntent < 8000; }
["touchstart", "pointerdown", "mousedown"].forEach(function (n) { addEventListener(n, function () { touch = now(); }, { passive: true, capture: true }); });
function engineBusy() { return (sh.gxGeAt || 0) > performance.now() - 1200 || (sh.GxGE && sh.GxGE.busy && sh.GxGE.busy()); }
function hold(target, y, why) {
  var id = ++holdId, t0 = now();
  lg("jump", { from: Math.round(y), to: Math.round(target.scrollTop), why: why, sh: target.scrollHeight });
  (function f() {
    if (id !== holdId || !target.isConnected) return;
    if (now() < touch + 300 || now() - t0 > 5000) return;
    if (target.scrollHeight >= y + target.clientHeight) { if (Math.abs(target.scrollTop - y) > 2) target.scrollTop = y; else if (now() - t0 > 400) return; }
    requestAnimationFrame(f);
  })();
}
function onScroll(e) {
  var t = e.target;
  if (!t || t.nodeType !== 1 || t.getAttribute("data-testid") !== "scroller") return;
  if (t !== el) {
    var first = !el; el = t; lg("scroller", { first: first, y: Math.round(t.scrollTop), last: Math.round(last) });
    if (!first && last > 400 && t.scrollTop < 5 && now() > ignore && !engineBusy()) { hold(t, last, "remount"); return; }
  }
  var y = t.scrollTop;
  if (intent()) { holdId++; last = y; if (!tmr) tmr = setTimeout(function () { tmr = 0; save(last); }, 300); return; }   // 맨 위로 같은 사용자가 요청한 이동은 되돌리지 않는다
  if (last > 400 && now() > touch + 800 && now() > ignore && !engineBusy() && y < 5) { hold(t, last, "top"); return; }
  holdId++;                       // 사용자가 옮긴 새 위치가 생겼으니 진행 중인 되돌리기는 멈춘다
  last = y; if (!tmr) tmr = setTimeout(function () { tmr = 0; save(last); }, 300);
}
function restore() {
  var s; try { s = JSON.parse(sessionStorage.getItem(SS)); } catch (e) {}
  if (!s || !s.y || now() - s.t > 30 * 60 * 1000 || s.s !== scope()) return;
  var n = 0, t0 = now(); touch = 0; last = s.y;
  (function f() { if (!el || now() < touch + 300 || now() - t0 > 6000) return; if (el.scrollHeight > s.y + el.clientHeight) { el.scrollTop = s.y; if (Math.abs(el.scrollTop - s.y) < 3 && n++ > 6) return; } requestAnimationFrame(f); })();
}
function find() {
  var e = document.querySelector("[data-testid=scroller]");
  if (!e) return setTimeout(find, 300);
  el = e; lg("scroller", { first: true, y: Math.round(e.scrollTop) }); restore();
}
document.addEventListener("scroll", onScroll, { passive: true, capture: true });
addEventListener("pagehide", function () { if (last > 0) save(last); });
sh.GxSp = { last: function () { return last; } };
find();

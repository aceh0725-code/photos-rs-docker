// 관성 스크롤 중 손가락 멈춤 튐 방지, 맨 위로(gxToTop) 고정, 진행 중인 뒤로가기 수, 지도 저작권 표기 접기.
// public/assets/st-p43.js 를 모듈로 옮긴 것이다. 동작은 같고, 시작할 때 lib/core/boot.js 가 install() 을 한 번 부른다.
import { sh } from "./shared.js";
/* 빠른 스크롤 중 손가락으로 멈출 때의 튐 방지 (0.41.14, 방어책)
   관성 스크롤 중에 손가락을 대면 브라우저는 그 자리에서 멈추는데, 그 직전에 계산된 앵커·가상 목록의 위치 보정이 뒤늦게 scrollTop 을 써서 화면이 잠깐 튈 수 있다.
   관성 중에 닿은 첫 350ms 동안은 타임라인의 프로그램 쓰기(scrollTop/scrollTo/scrollBy)를 버린다. 핀치 엔진이 쓰는 경우는 건드리지 않는다.
   버린 횟수는 sh.gxLog 에 touch-drop 으로 남는다. */
export function install() {
  var W = window, lastScroll = 0, touchAt = 0, inertial = false;
  function isTL(el) { return el && el.getAttribute && el.getAttribute("data-testid") === "scroller"; }
  function engine() { return (sh.gxGeAt || 0) > performance.now() - 1200 || !!(sh.GxGE && sh.GxGE.busy && sh.GxGE.busy()); }
  function blocked(el) { if (sh.gxIntent && performance.now() - sh.gxIntent < 8000) return false; return inertial && isTL(el) && performance.now() - touchAt < 350 && !engine(); }
  function lg(d) { try { var L = sh.gxLog || (sh.gxLog = []); d.k = "touch-drop"; d.t = Math.round(performance.now()); L.push(d); if (L.length > 300) L.splice(0, L.length - 300); } catch (e) {} }
  document.addEventListener("scroll", function (e) { if (isTL(e.target)) lastScroll = performance.now(); }, { capture: true, passive: true });
  document.addEventListener("touchstart", function (e) { touchAt = performance.now(); inertial = e.touches.length === 1 && touchAt - lastScroll < 140; }, { capture: true, passive: true });
  var ep = Element.prototype, d = Object.getOwnPropertyDescriptor(ep, "scrollTop");
  if (d && d.set) Object.defineProperty(ep, "scrollTop", { configurable: true, enumerable: d.enumerable, get: d.get, set: function (v) { if (sh.gxPinned && sh.gxPinned(this, v)) return; if (blocked(this)) { lg({ w: "set", to: Math.round(v), at: Math.round(d.get.call(this)) }); return; } d.set.call(this, v); } });
  ["scrollTo", "scroll", "scrollBy"].forEach(function (n) {
    var f = ep[n]; if (!f) return;
    ep[n] = function (a) { if (a && typeof a === "object" && "top" in a && blocked(this)) { lg({ w: n, to: Math.round(a.top) }); return; } return f.apply(this, arguments); };
  });

  /* 맨 위로: 부드럽게 올라가다가 목록 높이가 다시 계산되면서 맨 위 조금 아래로 되돌아오는 일이 있었다 (앵커 보정·가상 목록이 scrollTop 을 다시 씀).
     맨 위에 닿은 뒤 1.6초 동안은 0 보다 큰 프로그램 쓰기를 버리고 브라우저 스크롤 앵커도 끈다. 손가락·휠·키를 대면 바로 풀린다. */
  var pin = null;
  function unpin() { sh.gxIntent = 0; if (pin) { pin.el.style.overflowAnchor = pin.oa; pin = null; } }
  function arrive() { if (pin && !pin.at) { pin.at = performance.now(); pin.el.style.overflowAnchor = "none"; } }
  sh.gxPinned = function (el, v) { return pin && pin.at && el === pin.el && v > 0 && performance.now() - pin.at < 1600; };
  ["touchstart", "wheel", "keydown", "mousedown"].forEach(function (n) { document.addEventListener(n, unpin, { capture: true, passive: true }); });
  document.addEventListener("scroll", function (e) {
    if (!pin || e.target !== pin.el) return;
    var y = d.get.call(pin.el);
    if (y <= 0) { arrive(); return; }
    if (pin.at) { if (performance.now() - pin.at < 1600) d.set.call(pin.el, 0); else unpin(); }
  }, { capture: true, passive: true });
  /* 이미 열려 있는 첫 번째(타임라인) 탭을 다시 누르면 맨 위로 (눌러도 반응이 없었다). 뷰어·시트가 위에 있으면 건드리지 않는다. */
  document.addEventListener("click", function (e) {
    var t = e.target && e.target.closest && e.target.closest(".gx-tab-on");
    if (!t || !t.parentNode || t !== t.parentNode.querySelector(".gx-tab")) return;
    var s = document.querySelector("[data-testid=scroller]");
    if (s && s.offsetParent && d.get.call(s) > 50 && !document.querySelector(".bx-sheet")) sh.gxToTop(s);
  }, true);

  /* 지도 라이선스(저작권 표기): 처음부터 접힌 상태. 라이브러리가 만들 때 펼친 채(compact-show)로 시작했다가 접으면서 접히는 모션이 보였다.
     사용자가 누르기 전의 compact-show 는 CSS 로 접힌 모양으로 그리고(gx-open 이 없을 때), 누르면 gx-open 으로 직접 펼침/접음을 관리한다. */
  document.addEventListener("click", function (e) {
    var c = e.target && e.target.closest && e.target.closest(".maplibregl-ctrl-attrib.maplibregl-compact");
    if (!c || (e.target.closest("a"))) return;
    var was = c.classList.contains("gx-open");
    setTimeout(function () {
      if (was) { c.classList.remove("gx-open", "maplibregl-compact-show"); c.removeAttribute("open"); }
      else { c.classList.add("gx-open", "maplibregl-compact-show"); c.setAttribute("open", ""); }
    }, 0);
  }, true);

  /* history.back() 은 비동기라 바로 뒤의 pushState 와 순서가 꼬일 수 있다 (닫기→바로 이동에서 늦게 도착한 popstate 가 새 화면 항목을 도로 닫음).
     진행 중인 back 횟수를 sh.gxBackPending 으로 세어, 화면 이동 코드가 다 끝난 뒤에 움직이게 한다. */
  sh.gxBackPending = 0;
  (function () {
    var hp = History.prototype, ob = hp.back, og = hp.go;
    function track(n) { sh.gxBackPending += n; setTimeout(function () { if (sh.gxBackPending > 0) sh.gxBackPending = Math.max(0, sh.gxBackPending - n); }, 2500); }
    hp.back = function () { track(1); return ob.apply(this, arguments); };
    hp.go = function (n) { if (n < 0) track(-n); return og.apply(this, arguments); };
    addEventListener("popstate", function () { if (sh.gxBackPending > 0) sh.gxBackPending--; }, true);
  })();
  sh.gxToTop = function (el) {
    if (!el) return;
    unpin(); pin = { el: el, oa: el.style.overflowAnchor, at: 0 };
    sh.gxIntent = performance.now();   // 사용자가 직접 요청한 이동: 아래 두 방어책(손가락 뗌 직후 쓰기 버림, sp-p39 의 튐 되돌리기)이 막지 않게 알린다
    try { el.scrollTo({ top: 0, behavior: "smooth" }); } catch (e) { el.scrollTop = 0; }
    var last = el.scrollTop, still = 0, t0 = Date.now(), iv = setInterval(function () {
      if (!pin || pin.el !== el) { clearInterval(iv); return; }
      sh.gxIntent = performance.now() - 6000 + 2000;   // 이동이 끝날 때까지 의도 표시 유지(최대 약 2초씩 갱신)
      var y = el.scrollTop;
      if (y <= 0) { arrive(); }
      else {
        still = Math.abs(y - last) < 1 ? still + 1 : 0; last = y;
        if (still >= 2) { still = 0; el.scrollTop = 0; arrive(); }
      }
      if (pin.at && performance.now() - pin.at >= 1700) { unpin(); clearInterval(iv); return; }
      if (Date.now() - t0 > 6000) { unpin(); clearInterval(iv); }
    }, 140);
  };
}

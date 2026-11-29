// 서비스 워커 등록 + 브라우저 자체 줌/뒤로가기 막기 (앱의 핀치/스와이프가 먹히게 한다)
(function () {
  // 상세 성능 계측(diag-trace)은 이제 앱 번들의 lib/core/addons.js 가 요청한 세션에서만 받는다.
  // 보기 범위(전체/개인/공유): 타임라인·지도 요청에 scope 를 붙인다 (설정은 localStorage gx.scope, 앱 시작 전에 이미 적용된다)
  try {
    var f0 = window.fetch;
    window.__gxScope = function () { try { var v = localStorage.getItem("gx.scope"); if (v && v.indexOf("keys:") === 0) return v; if (localStorage.getItem("gx.noscope") === "1") return "all"; return v === "all" || v === "personal" || v === "shared" ? v : "personal"; } catch (e) { return "personal"; } };
    window.fetch = function (u, o) {
      try { var sc = window.__gxScope(); if (typeof u === "string" && /^\/api\/(timeline|map\/(clusters|photos|time-range))(\?|$)/.test(u) && u.indexOf("scope=") < 0) u += (u.indexOf("?") < 0 ? "?" : "&") + "scope=" + encodeURIComponent(sc); } catch (e) {}
      return f0.call(this, u, o);
    };
  } catch (e) {}
  // 첫 화면 목록을 자바스크립트가 뜨기 전에 미리 요청한다 (세션 확인·번들 로딩과 동시에 진행). 로그인 전이면 null 이고 앱이 다시 요청한다.
  try { window.__gxTl = fetch("/api/timeline?limit=200", { credentials: "same-origin" }).then(function (r) { return r.ok ? r.json() : null; }).catch(function () { return null; }); } catch (e) {}
  if ("serviceWorker" in navigator) {
    window.addEventListener("load", function () { navigator.serviceWorker.register("/sw.js").then(function (reg) { document.addEventListener("visibilitychange", function () { if (document.visibilityState === "visible") reg.update().catch(function () {}); }); }).catch(function () {}); });
  }
  var opt = { passive: false };
  // 두 손가락 브라우저 확대 막기 (앱의 핀치 줌 처리는 그대로 동작한다)
  // 두 번째 손가락이 닿는 순간부터 막는다 (touchmove 만 막으면 일부 브라우저는 이미 줌을 시작한다)
  document.addEventListener("touchstart", function (e) { if (e.touches.length > 1) e.preventDefault(); }, opt);
  document.addEventListener("touchmove", function (e) { if (e.touches.length > 1 || (e.scale && e.scale !== 1)) e.preventDefault(); }, opt);
  // 브라우저 설정(강제 확대 허용 등)으로 그래도 화면이 커졌다면 원래 배율로 되돌린다
  var vv = window.visualViewport, meta = document.querySelector('meta[name="viewport"]');
  if (vv && meta) {
    var base = meta.getAttribute("content"), busy = false;
    vv.addEventListener("resize", function () {
      if (busy || vv.scale <= 1.01) return;
      busy = true;
      meta.setAttribute("content", base.replace(/maximum-scale=[^,]*/, "maximum-scale=1.0001"));
      setTimeout(function () { meta.setAttribute("content", base); busy = false; }, 60);
    });
  }
  ["gesturestart", "gesturechange", "gestureend"].forEach(function (n) { document.addEventListener(n, function (e) { e.preventDefault(); }, opt); });
  // Ctrl+휠, Ctrl +/-/0 브라우저 확대 막기 (사진 목록에서는 앱이 열 수를 바꾼다)
  window.addEventListener("wheel", function (e) { if (e.ctrlKey) e.preventDefault(); }, opt);
  window.addEventListener("keydown", function (e) { if ((e.ctrlKey || e.metaKey) && ["+", "-", "=", "0"].indexOf(e.key) >= 0) e.preventDefault(); });
  // 뒤로가기: 앱 안의 화면(크게보기, 지도, 설정, 시트)을 닫는 기록은 앱이 화면을 열 때마다 직접 쌓는다.
  // (안드로이드 크롬은 사용자 조작 없이 쌓은 기록을 건너뛰므로 미리 깔아 두지 않는다.) 맨 처음 화면에서의 뒤로가기는 앱 종료다.
})();

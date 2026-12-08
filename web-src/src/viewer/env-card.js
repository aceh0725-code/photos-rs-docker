// 뷰어 정보 카드의 고도 줄 (sh.gxEnv). 0.87.2 부터 날씨는 보이지 않는다(앱과 같게).
// public/assets/env-p1.js 를 모듈로 옮긴 것이다. 동작은 같고, 시작할 때 lib/core/boot.js 가 install() 을 한 번 부른다.
import { sh } from "../lib/core/shared.js";
/* 크게보기 정보 카드의 「촬영 당시 날씨·고도」. 서버가 미리 받아 둔 값만 읽는다 (이 화면은 외부 서비스를 기다리지 않는다).
   사진에 적힌 고도와 지형 해발 고도는 따로 보여 주고, 없는 값은 숨기며, 출처와 상태를 적는다. */
export function install() {
  /* 0.87.2: 앱처럼 고도 한 줄만 (촬영 고도 · 지형 고도). 날씨는 앱에 없어 보이지 않는다 */
  var ALT = "M3 20l6-10 4 6 3-4 5 8z";
  var C = {}, BUSY = {};
  function e(tag, cls, text) { var n = document.createElement(tag); if (cls) n.className = cls; if (text != null) n.textContent = text; return n; }
  function short(v) { return String(Math.round(v * 10) / 10); }
  function paint(el, d) {
    var al = (d && d.altitude) || {}, ex = al.exif || {}, te = al.terrain || {}, sub = [];
    if (ex.status === "available") sub.push("촬영 고도 " + short(ex.value_m) + " m");
    if (te.status === "available") sub.push("지형 고도 " + short(te.value_m) + " m");
    el.textContent = "";
    if (!sub.length) { el.style.display = "none"; return; }
    el.style.display = "";
    var r = e("div", "ia-ln"), i = e("span", "ia-i"), t = e("span", "ia-tx");
    i.innerHTML = '<svg viewBox="0 0 24 24" width="24" height="24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="' + ALT + '"/></svg>';
    t.appendChild(e("b", null, "고도")); t.appendChild(e("small", null, sub.join(" · ")));
    r.appendChild(i); r.appendChild(t); el.appendChild(r);
  }
  function final(d) {
    var a = ((d.altitude || {}).terrain || {}).status, x = ((d.altitude || {}).exif || {}).status;
    return a !== "loading" && x !== "loading";
  }
  function load(el, base) {
    var c = C[base];
    if (c) { if (c.d) c.d.__tries = c.tries; paint(el, c.d); if (c.final || c.tries >= 6) return; }
    if (BUSY[base]) return;
    BUSY[base] = 1;
    fetch(base + "/environment", { credentials: "same-origin", headers: { Accept: "application/json" } })
      .then(function (r) { return r.ok ? r.json() : null; })
      .then(function (d) {
        BUSY[base] = 0;
        if (!d) { C[base] = { d: null, final: true, tries: 9 }; paint(el, null); return; }
        var f = final(d), n = ((C[base] || {}).tries || 0) + 1;
        d.__tries = n; C[base] = { d: d, final: f, tries: n };
        if (el.__base === base) paint(el, d);
        if (!f && n < 6) setTimeout(function () { if (el.isConnected && el.__act && el.__base === base) load(el, base); }, 15000);
      })
      .catch(function () { BUSY[base] = 0; el.style.display = "none"; });
  }
  /* 양옆 사진(이전·다음)의 값을 미리 받아 둔다: 위치가 있는 사진만, 한 번에 하나씩, 이미 있거나 받는 중이면 건너뛴다.
     결과는 열린 사진과 같은 캐시(C)에 넣어 시트가 열리면 바로 그려진다. 다시 묻는 일(15초 재시도)은 열린 사진만 한다 */
  var PQ = [], PRUN = 0;
  function preNext() {
    if (PRUN) return;
    var base = PQ.shift();
    if (!base) return;
    if (C[base] || BUSY[base]) return preNext();
    PRUN = 1; BUSY[base] = 1;
    fetch(base + "/environment", { credentials: "same-origin", headers: { Accept: "application/json" } })
      .then(function (r) { return r.ok ? r.json() : null; })
      .then(function (d) { if (d) { d.__tries = 1; C[base] = { d: d, final: final(d), tries: 1 }; } })
      .catch(function () {})
      .then(function () { BUSY[base] = 0; PRUN = 0; setTimeout(preNext, 300); });
  }
  sh.gxEnvPre = function (base) {
    if (!base || C[base] || BUSY[base] || PQ.indexOf(base) >= 0) return;
    PQ.push(base); if (PQ.length > 2) PQ.shift();
    preNext();
  };
  /* 번들이 카드 요소의 ref 로 부른다. act = 정보 창이 열린 현재 사진 */
  sh.gxEnv = function (el, base, act) {
    if (!el) return;
    if (el.__base !== base) { el.__base = base; el.textContent = ""; el.style.display = "none"; }
    el.__act = !!act;
    if (act) load(el, base); else if (C[base] && C[base].d) paint(el, C[base].d);
  };
}

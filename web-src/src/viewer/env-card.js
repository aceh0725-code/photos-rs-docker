// 뷰어 정보 카드의 촬영 당시 날씨·고도 (sh.gxEnv).
// public/assets/env-p1.js 를 모듈로 옮긴 것이다. 동작은 같고, 시작할 때 lib/core/boot.js 가 install() 을 한 번 부른다.
import { sh } from "../lib/core/shared.js";
/* 크게보기 정보 카드의 「촬영 당시 날씨·고도」. 서버가 미리 받아 둔 값만 읽는다 (이 화면은 외부 서비스를 기다리지 않는다).
   사진에 적힌 고도와 지형 해발 고도는 따로 보여 주고, 없는 값은 숨기며, 출처와 상태를 적는다. */
export function install() {
  /* 날씨 아이콘: 이모지 대신 같은 굵기의 선 아이콘 (카테고리마다 은은한 색 원 위에) */
  var CL = "M17.5 16H8a4.5 4.5 0 1 1 1.2-8.8A5.5 5.5 0 0 1 19.5 10.5 2.8 2.8 0 0 1 17.5 16z";
  var P = {
    clear: '<circle cx="12" cy="12" r="4"/><path d="M12 2.5v2M12 19.5v2M4.6 4.6l1.4 1.4M18 18l1.4 1.4M2.5 12h2M19.5 12h2M4.6 19.4L6 18M18 6l1.4-1.4"/>',
    partly_cloudy: '<circle cx="8" cy="8" r="2.8"/><path d="M8 2v1.2M2 8h1.2M3.8 3.8l.9.9M12.2 3.8l-.9.9"/><path d="M18 20H9.8a3.8 3.8 0 1 1 1-7.5A5 5 0 0 1 20.2 14.8 2.7 2.7 0 0 1 18 20z"/>',
    cloudy: '<path d="M17.5 19H8a5 5 0 1 1 1.3-9.8A6 6 0 0 1 20.2 12.8 3.2 3.2 0 0 1 17.5 19z"/>',
    fog: '<path d="' + CL.replace('16z', '14z').replace('1.2-8.8', '1.2-8.8') + '"/><path d="M4 17.5h16M7 21h10"/>',
    rain: '<path d="' + CL + '"/><path d="M8 18.5l-1 2.5M12 18.5l-1 2.5M16 18.5l-1 2.5"/>',
    showers: '<path d="' + CL + '"/><path d="M9 18.5l-1 2.5M14 18.5l-1 2.5"/>',
    snow: '<path d="' + CL + '"/><path d="M8 19h.01M12 20.5h.01M16 19h.01M10 22h.01M14 22h.01" stroke-width="2.6"/>',
    thunderstorm: '<path d="' + CL.replace('16z', '15z') + '"/><path d="M12.8 14.5L10.3 18.5h3.2l-2 3.5"/>',
    other: '<path d="M14 14.8V5a2 2 0 0 0-4 0v9.8a4 4 0 1 0 4 0z"/>'
  };
  P.unknown = P.other;
  var HUE = { clear: "#f59e0b", partly_cloudy: "#f59e0b", cloudy: "#64748b", fog: "#94a3b8", rain: "#2563eb", showers: "#0ea5e9", snow: "#38bdf8", thunderstorm: "#7c3aed", other: "#64748b", unknown: "#64748b" };
  function icon(cat) {
    var k = P[cat] ? cat : "unknown", n = document.createElement("span");
    n.className = "bx-env-i"; n.style.cssText = "color:" + HUE[k] + ";background:" + HUE[k] + "1f";
    n.innerHTML = '<svg viewBox="0 0 24 24" width="30" height="30" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">' + P[k] + '</svg>';
    return n;
  }
  var C = {}, BUSY = {};
  function e(tag, cls, text) { var n = document.createElement(tag); if (cls) n.className = cls; if (text != null) n.textContent = text; return n; }
  function num(v, d) { return v == null ? null : (+v.toFixed(d == null ? 1 : d)); }
  function m(v) { return Math.round(v).toLocaleString("ko-KR") + " m"; }
  /* 값을 기다리는 이유를 숨기지 않고 말한다 (서버가 알려 주는 오늘의 요청 수·제한 수만 쓴다). 오래 기다려도 안 오면 "불러오는 중" 대신 사실대로 적는다 */
  function waitText(d, what) {
    var c = d.collector, n = d.__tries || 0;
    if (n >= 6) return what + " 자료를 아직 받아 오지 못했어요. 서버가 한가해지면 채워지니 나중에 다시 열어 보세요";
    if (c && c.rate_limited_today > 0) return "외부 " + what + " 서비스의 사용 한도에 걸려 잠시 쉬고 있어요. 풀리면 자동으로 채워져요";
    if (c && c.calls_today === 0) return "서버가 아직 " + what + " 자료를 받아 오기 시작하지 않았어요. 이 사진을 먼저 받도록 요청해 두었어요";
    return "서버가 " + what + " 자료를 순서대로 받아 오고 있어요. 이 사진 차례가 되면 표시돼요";
  }
  function build(d) {
    var wx = d.weather || {}, al = d.altitude || {}, ex = al.exif || {}, te = al.terrain || {};
    var rows = [], any = false;
    if (wx.status === "available") {
      any = true;
      var s = wx.summary || {}, t = e("div", "bx-env-w");
      t.appendChild(icon(s.category));
      var col = e("div", "bx-col");
      var big = (s.label || "") + (s.temperature_c != null ? "  " + num(s.temperature_c) + "°C" : "");
      col.appendChild(e("b", "bx-big", big.trim() || "날씨"));
      var sub = [];
      if (s.precipitation_mm != null) sub.push("강수 " + num(s.precipitation_mm) + " mm");
      if (s.cloud_cover_pct != null) sub.push("구름 " + Math.round(s.cloud_cover_pct) + "%");
      if (s.humidity_pct != null) sub.push("습도 " + Math.round(s.humidity_pct) + "%");
      if (s.wind_speed_kmh != null) sub.push("바람 " + num(s.wind_speed_kmh) + " km/h");
      if (sub.length) col.appendChild(e("span", "bx-sub", sub.join(" · ")));
      var dl = wx.daily || {};
      if (dl.temperature_max_c != null && dl.temperature_min_c != null) col.appendChild(e("span", "bx-sub", "그날 최고 " + num(dl.temperature_max_c) + "° / 최저 " + num(dl.temperature_min_c) + "°"));
      t.appendChild(col);
      rows.push(t);
      var tm = wx.time || {};
      if (tm.basis === "assumed_wallclock" && tm.note) rows.push(e("span", "bx-env-n bx-env-warn", tm.note));
    } else if (wx.status === "loading") { any = true; rows.push(e("span", "bx-env-wait", waitText(d, "날씨"))); }
    else if (wx.status === "no_datetime") { any = true; rows.push(e("span", "bx-sub", "촬영 시각이 없어 날씨를 알 수 없어요")); }
    else if (wx.status === "no_data") { any = true; rows.push(e("span", "bx-sub", "이 날짜·위치의 날씨 자료가 없어요")); }
    else if (wx.status === "unsupported_date") { any = true; rows.push(e("span", "bx-sub", "이 날짜의 과거 날씨 자료가 아직 없어요")); }
    else if (wx.status === "error") { any = true; rows.push(e("span", "bx-sub", "날씨를 받지 못했어요. 잠시 뒤 다시 시도해요")); }
    var alt = [];
    if (ex.status === "available") alt.push(["사진 기록 고도", m(ex.value_m) + (ex.reference === "below_sea_level" ? " (해수면 아래)" : "")]);
    if (te.status === "available") alt.push(["지형 해발 고도", m(te.value_m)]);
    if (alt.length) {
      any = true;
      var g = e("div", "bx-env-a");
      alt.forEach(function (a) { var r = e("div", "bx-env-r"); r.appendChild(e("span", "bx-k", a[0])); r.appendChild(e("b", "bx-env-v", a[1])); g.appendChild(r); });
      rows.push(g);
    } else if (te.status === "loading" && wx.status !== "loading") { any = true; rows.push(e("span", "bx-env-wait", waitText(d, "지형 고도"))); }
    if (!any) return null;
    var src = [];
    if (wx.status === "available") src.push("날씨: Open-Meteo 재분석 자료(관측값 아님, 주변 약 10 km 칸)");
    if (te.status === "available") src.push("지형 고도: 모델 값 (촬영자가 선 높이와 다를 수 있어요)");
    if (src.length) rows.push(e("span", "bx-env-n", src.join(" · ")));
    return rows;
  }
  function paint(el, d) {
    var rows = d && build(d);
    el.textContent = "";
    if (!rows) { el.style.display = "none"; return; }
    el.style.display = "";
    el.appendChild(e("span", "bx-k", "촬영 당시 날씨·고도"));
    rows.forEach(function (r) { el.appendChild(r); });
  }
  function final(d) {
    var wx = (d.weather || {}).status, a = ((d.altitude || {}).terrain || {}).status, x = ((d.altitude || {}).exif || {}).status;
    return wx !== "loading" && a !== "loading" && x !== "loading";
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

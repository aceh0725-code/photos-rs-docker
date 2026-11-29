// 지금 있는 곳 알림 (기록 세울 수 있는 곳, 처음 와 보는 곳).
// public/assets/here-p35.js 를 모듈로 옮긴 것이다. 동작은 같고, 불러오는 순서만 boot.js 가 정한다.
import { sh } from "./shared.js";
/* 0.40.7: 앱을 열 때, 지금 있는 곳이 내 기록을 새로 쓸 수 있는 곳이거나 처음 와 보는 도시·지역이면 한 번 알려 준다.
   - 위치 권한이 이미 허용된 경우에만 조용히 확인한다 (앱이 열릴 때 권한 창을 갑자기 띄우지 않는다. 지도 > 내 위치를 한 번 허용해 두면 이후부터 동작).
   - 위치는 서버(/api/discover/here)로 한 번 보내 기록과 비교하기만 하고 저장하지 않는다. 3시간에 한 번만 확인한다. 설정 > 화면에서 끌 수 있다 (gx.here = "0").
   - 새 지역 판단은 "보는 범위 안의 사진 중 가장 가까운 사진이 얼마나 먼가"다: 없으면(약 165km 안에 사진 없음) 처음 와 보는 지역, 25km 넘게 멀면 새로운 도시. 나라 경계로 따지지는 않는다. */
var KEY = "gx.here", TKEY = "gx.hereT";
function lsGet(k) { try { return localStorage.getItem(k); } catch (e) { return null; } }
function lsSet(k, v) { try { localStorage.setItem(k, v); } catch (e) {} }
function el(tag, cls, text) { var n = document.createElement(tag); if (cls) n.className = cls; if (text != null) n.textContent = text; return n; }
function show(title, lines, place) {
  var old = document.querySelector(".gx-here"); if (old) old.remove();
  var c = el("div", "gx-here"); c.setAttribute("role", "status");
  c.appendChild(el("b", "gx-here-t", title));
  lines.forEach(function (l) { c.appendChild(el("span", "gx-here-l", l)); });
  if (place) { var p = el("span", "gx-here-p", place); p.setAttribute("data-nt", "1"); c.appendChild(p); }
  var row = el("div", "gx-here-r");
  var go = el("button", "gx-here-b gx-here-go", "기록 보기"); go.type = "button";
  go.onclick = function () { var t = document.querySelectorAll(".gx-tab"); t[1] && t[1].click(); c.remove(); };
  var x = el("button", "gx-here-b", "닫기"); x.type = "button"; x.onclick = function () { c.remove(); };
  row.appendChild(go); row.appendChild(x); c.appendChild(row);
  document.body.appendChild(c);
  setTimeout(function () { c.parentNode && c.classList.add("gx-here-out"); setTimeout(function () { c.remove(); }, 400); }, 14000);
}
function fmt(n) { return Math.round(n).toLocaleString("ko-KR"); }
function check(pos) {
  var q = "lat=" + pos.coords.latitude.toFixed(4) + "&lon=" + pos.coords.longitude.toFixed(4) + (pos.coords.altitude != null && isFinite(pos.coords.altitude) ? "&alt=" + pos.coords.altitude.toFixed(0) : "");
  var sc = (window.__gxScope && window.__gxScope()) || "personal";
  fetch("/api/discover/here?" + q + "&scope=" + encodeURIComponent(sc), { credentials: "same-origin" }).then(function (r) { return r.ok ? r.json() : null; }).then(function (d) {
    if (!d || !d.total_located) return;
    var lines = [], title = null, la = pos.coords.latitude, lo = pos.coords.longitude;
    (d.records || []).forEach(function (r) {
      if (r.kind === "north") lines.push("여기는 지금까지 사진을 찍은 곳 중 가장 북쪽이에요");
      else if (r.kind === "south") lines.push("여기는 지금까지 사진을 찍은 곳 중 가장 남쪽이에요");
      else if (r.kind === "alt_exif") lines.push("지금 고도 " + fmt(r.mine) + "m — 기록(" + fmt(r.best) + "m)을 넘었어요");
      else if (r.kind === "farthest_home") lines.push("집에서 " + fmt(r.mine) + "km — 가장 멀리 온 기록(" + fmt(r.best) + "km)을 넘었어요");
    });
    if (lines.length) title = "기록을 세울 수 있어요";
    var fresh = d.nearest_km == null ? "region" : d.nearest_km > 25 ? "city" : null;
    if (fresh) { lines.unshift(fresh === "region" ? "처음 와 보는 지역이에요" : "새로운 도시예요"); title = title || "새로운 곳이에요"; }
    if (!title) return;
    var place = null;
    var done = function () { show(title, lines, place); };
    if (sh.gxPlaceLoad) sh.gxPlaceLoad(la, lo, function (n) { place = n; done(); }); else done();
  }).catch(() => { /* 의도: 위치 비교 요청이 실패하면 알림을 띄우지 않는다 */ });
}
function run() {
  if (lsGet(KEY) === "0" || !navigator.geolocation || !navigator.permissions) return;
  var last = +lsGet(TKEY) || 0; if (Date.now() - last < 3 * 3600 * 1000) return;
  navigator.permissions.query({ name: "geolocation" }).then(function (s) {
    if (s.state !== "granted") return;
    lsSet(TKEY, String(Date.now()));
    navigator.geolocation.getCurrentPosition(check, function () {}, { maximumAge: 600000, timeout: 9000, enableHighAccuracy: false });
  }).catch(() => { /* 의도: 권한 확인이 실패하면 알림을 띄우지 않는다 */ });
}
export function hereOn() { return lsGet(KEY) !== "0"; }
export function hereSet(on) { lsSet(KEY, on ? "1" : "0"); }
window.addEventListener("load", function () { setTimeout(run, 3500); });

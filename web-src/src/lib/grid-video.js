// 그리드 동영상 미리 재생.
// public/assets/gv-p1.js 를 모듈로 옮긴 것이다. 동작은 같고, 시작할 때 lib/core/boot.js 가 install() 을 한 번 부른다.
import { sh } from "./core/shared.js";
/* 0.40.7: 화면 크기에 따라 동시에 2~3장(폰 2장, 태블릿·PC 3장)까지 재생한다. 핀치하는 동안에는 이미 재생 중인 한 장만 이어 가고 새로 시작하지 않는다.
   모바일 데이터(셀룰러)에서는 설정을 켜지 않으면 절대 재생하지 않는다. (이전 버전은 4G 로 보이면 셀룰러여도 재생했다)
   그리드에서 큰 카드의 동영상·라이브/모션 포토를 소리 없이 미리 재생한다.
   - 조건이 모두 맞을 때만: 와이파이(또는 문제없는 모바일 데이터), 배터리 50% 이상(충전 중이면 무관), 절약 모드 아님, 움직임 줄이기 설정 아님.
   - 화면에서 충분히 보이는 큰 카드(1×1 이 아닌 2×2, 2×3, 3×2, 3×3 …, 또는 화면 가로의 40% 이상)만 대상. 한 번에 한 장.
   - 동영상 파일을 서버에서 있는 그대로 받아 재생한다 (변환하지 않는다). 브라우저가 재생하지 못하는 형식이면 그 카드는 건너뛴다.
   - 재생할 수 있게 준비된 뒤(canplay)에야 보이게 한다. 핀치·선택·큰 화면·시트가 열리면 즉시 멈춘다.
   - 설정의 「모바일 데이터에서도 재생」을 켜 두었다면 네트워크 종류와 상관없이 재생한다 (배터리 조건은 그대로).
   - 큰 카드에 재생할 동영상·모션 포토가 없으면(큰 카드가 모두 정지 사진) 1×1 동영상 한 장, 그것도 없으면 1×1 라이브·모션 포토 한 장을 대신 재생한다.
   - 스크롤해도 재생 중인 영상은 멈추지 않는다 (카드가 화면에서 거의 사라지거나 목록에서 없어질 때만 멈춘다). 새 영상은 스크롤이 잠잠해진 뒤에 고른다. */
export function install() {
  var LS = "gx.gv", LSM = "gx.gvm", IDLE = 450, MAX_VIDEO = 12000, MAX_MOTION = 6000, COOLDOWN = 1200, PREP = 9000;
  var st = { list: [], next: 0, busyUntil: 0, scrollUntil: 0, pinch: 0, bad: {}, played: {}, bat: null };
  function maxN() { var w = window.innerWidth, h = window.innerHeight; return w >= 900 || (w >= 700 && h >= 900) ? 3 : 2; }
  function ids() { return st.list.map(function (x) { return x.id; }); }
  function enabled() { try { return localStorage.getItem(LS) !== "0"; } catch (e) { return true; } }
  function mobileOn() { try { return localStorage.getItem(LSM) === "1"; } catch (e) { return false; } }
  function netOk() {
    if (mobileOn()) return true;               // 사용자가 모바일 데이터 재생을 켰다
    var c = navigator.connection;
    if (!c) return true;                       // 알 수 없으면 막지 않는다 (iOS 등)
    if (c.saveData) return false;
    if (c.type === "wifi" || c.type === "ethernet") return true;
    if (c.type && c.type !== "unknown" && c.type !== "other") return false;   // cellular·bluetooth·wimax: 설정을 켜지 않았으면 재생하지 않는다
    if (c.effectiveType && c.effectiveType !== "4g") return false;
    return !(typeof c.downlink === "number" && c.downlink > 0 && c.downlink < 5);
  }
  /* 0.57.2: 진단 정보(설정 > 문제 해결)에 남기는 최근 기록. 사진 이름·주소는 담지 않는다 (id 앞 8자만). */
  st.log = [];
  function lg(k, d) { d = d || {}; d.k = k; d.t = Math.round(performance.now()); st.log.push(d); if (st.log.length > 40) st.log.shift(); }
  function sid(id) { return String(id || "").slice(0, 8); }
  function batOk() { var b = st.bat; return !b || b.charging || b.level >= 0.5; }
  try { navigator.getBattery && navigator.getBattery().then(function (b) { st.bat = b; }).catch(function () {}); } catch (e) {}
  var reduce = false;
  try { var mq = matchMedia("(prefers-reduced-motion: reduce)"); reduce = mq.matches; mq.addEventListener && mq.addEventListener("change", function (e) { reduce = e.matches; }); } catch (e) {}

  function scrollerOf(el) {
    for (var p = el.parentElement; p && p !== document.body; p = p.parentElement) {
      var o = getComputedStyle(p).overflowY;
      if ((o === "auto" || o === "scroll") && p.scrollHeight > p.clientHeight + 1) return p;
    }
    return null;
  }
  function clipOf(el) {
    var vh = window.innerHeight, nav = document.querySelector(".gx-nav"), bottom = nav ? nav.getBoundingClientRect().top : vh, top = 0, w = window.innerWidth;
    var sc = scrollerOf(el);
    if (sc) { var r = sc.getBoundingClientRect(); top = Math.max(top, r.top); bottom = Math.min(bottom, r.bottom); w = sc.clientWidth || w; }
    return { top: top, bottom: bottom, w: w };
  }
  function seen(el) {      // 화면(스크롤 칸과 하단 메뉴 위)에 보이는 비율
    var r = el.getBoundingClientRect();
    if (!r.width || !r.height) return 0;
    var c = clipOf(el), vis = Math.min(r.bottom, c.bottom) - Math.max(r.top, c.top);
    return vis <= 0 ? 0 : vis / r.height;
  }
  function blocked() { return !!why(); }
  function why() {      // 지금 재생을 막는 까닭 (없으면 "")
    if (document.hidden) return "hidden";
    if (!enabled()) return "off";
    if (reduce) return "reduce_motion";
    if (!netOk()) return "network";
    if (!batOk()) return "battery";
    if (performance.now() < st.busyUntil) return "busy";
    if (document.documentElement.classList.contains("lp-mode")) return "lp_mode";
    var o = document.querySelector(".bx-root,.gs-root,.ax-layer,.lp-scrim,.fx-sheet,.ax-sheet");
    return o ? "open:" + (o.className && o.className.baseVal == null ? String(o.className).split(" ")[0] : "?") : "";
  }
  function candidates() {
    var all = [].slice.call(document.querySelectorAll("[data-gxid]")), vis = [], minW = 1e9, minH = 1e9;
    for (var i = 0; i < all.length; i++) {
      var f = seen(all[i]);
      if (f < 0.75) continue;
      var r = all[i].getBoundingClientRect();
      vis.push([all[i], r, f]);
      if (r.width < minW) minW = r.width;
      if (r.height < minH) minH = r.height;
    }
    var out = [], small = [], mid = window.innerHeight / 2;
    for (var j = 0; j < vis.length; j++) {
      var t = vis[j][0], rr = vis[j][1];
      var kind = t.querySelector(".gx-badge") ? "v" : t.querySelector(".gx-mo") ? "m" : null;
      if (!kind || st.bad[t.dataset.gxid] || ids().indexOf(t.dataset.gxid) >= 0) continue;
      var big = (rr.width >= 1.8 * minW && rr.height >= 1.8 * minH) || rr.width >= 0.4 * clipOf(t).w;
      if (!big || rr.width < 110) {      // 큰 카드가 아닌 1×1 칸은 대체 후보 (동영상이 먼저, 모션 포토가 다음)
        if (rr.width >= 40) small.push({ t: t, kind: kind, area: 0, d: Math.abs(rr.top + rr.height / 2 - mid), n: st.played[t.dataset.gxid] || 0, k: kind === "v" ? 0 : 1 });
        continue;
      }
      out.push({ t: t, kind: kind, area: rr.width * rr.height, d: Math.abs(rr.top + rr.height / 2 - mid), n: st.played[t.dataset.gxid] || 0 });
    }
    out.sort(function (a, b) { return a.n - b.n || b.area - a.area || a.d - b.d; });
    small.sort(function (a, b) { return a.k - b.k || a.n - b.n || a.d - b.d; });
    return out.concat(small);
  }
  function stop(slot, bad) {
    if (!slot) { st.list.slice().forEach(function (x) { stop(x); }); return; }
    var v = slot.v;
    clearTimeout(slot.timer); clearTimeout(slot.prep);
    if (slot.id && bad) st.bad[slot.id] = 1;
    if (slot.id) lg("stop", { id: sid(slot.id), why: typeof bad === "string" ? bad : bad ? "bad" : slot.why || "stop", src: slot.src, ms: slot.t0 ? Math.round(performance.now() - slot.t0) : 0 });
    var k = st.list.indexOf(slot); if (k >= 0) st.list.splice(k, 1);
    st.next = performance.now() + COOLDOWN;
    if (!v) return;
    v.style.opacity = "0";
    setTimeout(function () { try { v.pause(); v.removeAttribute("src"); v.load(); } catch (e) {} v.remove(); }, 260);
  }
  /* 서버가 그리드용 작은 영상(GRID_CLIPS=1)을 만들어 두었으면 그것을 쓴다. 없으면 만들어 달라고 요청만 해 두고(서버가 HEAD 에 응해 작업을 등록한다) 이번에는 원본을 쓴다. */
  st.noclip = {};
  st.clip = {};
  function clipOk(id) { return st.clip[id] === 1 && !(st.noclip[id] > performance.now()); }
  function probeClip(id) {
    if (st.clip[id] === 0 || (st.noclip[id] > performance.now())) return;
    st.clip[id] = 0;
    try { fetch("/api/assets/" + id + "/clip", { method: "HEAD", credentials: "same-origin" }).then(function (r) { lg("probe", { id: sid(id), status: r.status }); if (r.ok) st.clip[id] = 1; else st.noclip[id] = performance.now() + (r.status === 404 ? 90000 : 600000), st.clip[id] = undefined; }).catch(function () { st.clip[id] = undefined; }); } catch (e) {}
  }
  function play(c) {
    var t = c.t, id = t.dataset.gxid, base = sh.gxAb ? sh.gxAb(id) : "/api/assets/" + id;
    var host = t.firstElementChild || t, imgs = host.querySelectorAll("img"), after = imgs.length ? imgs[imgs.length - 1] : null;
    var v = document.createElement("video");
    v.muted = true; v.defaultMuted = true; v.playsInline = true; v.preload = "auto"; v.loop = c.kind === "m"; v.disablePictureInPicture = true;
    v.setAttribute("muted", ""); v.setAttribute("playsinline", ""); v.setAttribute("aria-hidden", "true"); v.tabIndex = -1;
    v.className = "gv-v";
    v.style.cssText = "position:absolute;left:0;top:0;width:100%;height:100%;object-fit:cover;opacity:0;transition:opacity .25s;pointer-events:none";
    var slot = { v: v, tile: t, id: id, t0: 0, timer: 0, prep: 0 }; st.list.push(slot); st.played[id] = (st.played[id] || 0) + 1;
    v.addEventListener("error", function () { if (st.list.indexOf(slot) >= 0) stop(slot, "error:" + (v.error ? v.error.code : "?")); });
    v.addEventListener("ended", function () { if (st.list.indexOf(slot) >= 0) { slot.why = "ended"; stop(slot); } });
    var go = function () {
      if (st.list.indexOf(slot) < 0 || v.__go) return;
      v.__go = 1; clearTimeout(slot.prep);
      if (blocked() || !t.isConnected) { slot.why = why() || "gone"; stop(slot); return; }
      var p = v.play();
      p && p.then && p.then(function () {
        if (st.list.indexOf(slot) < 0) return;
        v.style.opacity = "1"; slot.t0 = performance.now();
        slot.timer = setTimeout(function () { if (st.list.indexOf(slot) >= 0) stop(slot); }, c.kind === "m" ? MAX_MOTION : MAX_VIDEO);
      }, function (e) { if (st.list.indexOf(slot) >= 0) stop(slot, "play:" + (e && e.name || "?")); });
    };
    v.addEventListener("canplay", go);
    v.addEventListener("loadeddata", function () { if (v.readyState >= 3) go(); });
    slot.prep = setTimeout(function () { if (st.list.indexOf(slot) >= 0 && !v.__go) stop(slot, "slow_prep"); }, PREP);   // 준비가 오래 걸리면 건너뛴다
    var orig = base + (c.kind === "v" ? "/video" : "/motion");
    slot.src = base === "/api/assets/" + id && clipOk(id) ? "clip" : "orig";
    lg("play", { id: sid(id), kind: c.kind, src: slot.src, big: c.area > 0 });
    if (base === "/api/assets/" + id && clipOk(id)) { v.src = base + "/clip"; v.addEventListener("error", function () { st.noclip[id] = performance.now() + 600000; if (!v.__orig) { v.__orig = 1; v.src = orig; } }, { once: true }); }
    else { v.src = orig; if (base === "/api/assets/" + id) probeClip(id); }
    if (after && after.nextSibling) host.insertBefore(v, after.nextSibling); else host.appendChild(v);   // 표시 배지는 영상 위에 남긴다
  }
  function tick() {
    var w = why();
    if (w !== st.lastWhy) { st.lastWhy = w; lg("state", { why: w || "ok" }); }
    if (w) { st.list.length && stop(); return; }
    st.list.slice().forEach(function (x) {
      if (!x.tile || !x.tile.isConnected || seen(x.tile) < 0.25 || !x.v.isConnected) stop(x);   // 스크롤 중에는 카드가 거의 가려질 때까지 계속 재생
    });
    if (st.pinch) { while (st.list.length > 1) stop(st.list[st.list.length - 1]); return; }    // 핀치 중: 한 장만 이어 가고 새로 시작하지 않는다
    if (st.list.length >= maxN()) return;
    if (performance.now() < st.next || performance.now() < st.scrollUntil) return;   // 스크롤 중에는 새 영상을 시작하지 않는다
    var c = candidates();
    if (c.length) play(c[0]);
    else { var nc = document.querySelectorAll("[data-gxid] .gx-badge, [data-gxid] .gx-mo").length; if (nc !== st.lastNc) { st.lastNc = nc; lg("none", { tiles_with_badge: nc }); } }
  }
  function busy(ms) { st.busyUntil = performance.now() + (ms || IDLE); if (st.list.length) stop(); }
  document.addEventListener("scroll", function () { st.scrollUntil = performance.now() + IDLE; }, { capture: true, passive: true });
  var pt = 0;
  function pin(e) { if (e.touches && e.touches.length > 1) { st.pinch = 1; clearTimeout(pt); pt = setTimeout(function () { st.pinch = 0; }, 700); } }
  document.addEventListener("touchstart", pin, { capture: true, passive: true });
  document.addEventListener("touchmove", pin, { capture: true, passive: true });
  document.addEventListener("touchend", function (e) { if (!e.touches || e.touches.length < 2) { clearTimeout(pt); pt = setTimeout(function () { st.pinch = 0; }, 500); } }, { capture: true, passive: true });
  document.addEventListener("visibilitychange", function () { if (document.hidden && st.list.length) stop(); });
  setInterval(tick, 400);

  /* 설정 화면의 켜기·끄기 단추 (번들이 ref 로 부른다) */
  sh.gvBind = function (el) {
    if (!el || el.__gv) return;
    el.__gv = 1;
    var paint = function () { var on = enabled(); if (el.classList.contains("gs-sw")) { el.setAttribute("aria-checked", on ? "true" : "false"); el.classList.toggle("on", on); } else el.textContent = on ? "켜짐" : "꺼짐"; };   /* 0.57.2: 설정은 토글 스위치 */
    paint();
    el.addEventListener("click", function () { try { localStorage.setItem(LS, enabled() ? "0" : "1"); } catch (e) {} if (!enabled() && st.list.length) stop(); paint(); });
  };
  sh.gvBindM = function (el) {
    if (!el || el.__gv) return;
    el.__gv = 1;
    var paint = function () { var on = mobileOn(); if (el.classList.contains("gs-sw")) { el.setAttribute("aria-checked", on ? "true" : "false"); el.classList.toggle("on", on); } else el.textContent = on ? "켜짐" : "꺼짐"; };   /* 0.57.2: 설정은 토글 스위치 */
    paint();
    el.addEventListener("click", function () { try { localStorage.setItem(LSM, mobileOn() ? "0" : "1"); } catch (e) {} paint(); });
  };
  sh.gvAllowed = function () { return !(document.hidden || !enabled() || reduce || !netOk() || !batOk()); };
  sh.gvState = function () { return { on: enabled(), mobile: mobileOn(), net: netOk(), battery: batOk(), reduce: reduce, why: why() || "ok", playing: ids(), max: maxN(), bad: Object.keys(st.bad).length, noclip: Object.keys(st.noclip).length, log: st.log.slice() }; };
}

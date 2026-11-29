// 길게 누르기와 여러 장 선택 (sh.gxSel).
// public/assets/lp-p1.js 를 모듈로 옮긴 것이다. 동작은 같고, 시작할 때 lib/core/boot.js 가 install() 을 한 번 부른다.
import { sh } from "./core/shared.js";
/* 전역 길게 누르기 + 사진 여러 장 선택 (0.26.0)
 * - 인식기는 하나: 350ms 동안 10px 안에서 손가락이 머물면 "길게 누름". 스크롤·핀치(손가락 둘)가 시작되면 취소한다.
 * - 길게 누른 뒤 손가락을 떼면 따라오는 click 은 한 번 삼킨다 (사진이 열리지 않게).
 * - 브라우저 기본 길게 누르기(이미지 메뉴, 글자 선택)는 사진 칸·날짜 머리글에서 막는다. 마우스 오른쪽 버튼·메뉴 키는 같은 동작의 대체 진입이다.
 * - 선택은 사진 id 로 보관한다 (가상 스크롤로 칸이 사라져도, 전체 화면이 바뀌어도 유지). 탭·로그아웃·계정 전환 때 비운다.
 * - 서버가 이미 가진 기능만 쓴다: 앨범에 추가(/api/albums/{id}/items). 삭제·공유·다운로드는 서버에 없으므로 보여 주지 않는다.
 * - 길게 눌러 선택이 시작된 뒤 손가락을 떼지 않고 끌면(0.28.0) 손가락이 지나간 사진 칸이 모두 선택된다. 화면 위·아래 끝에 대면 그 방향으로 스크롤한다.
 * - 앨범 안의 사진 칸도 여기서 다룬다 (0.69.1). 앨범에서만 필요한 항목은 sh.gxSelExtra() 로 ⋮ 메뉴에 끼운다.
 */
export function install() {
  if (sh.gxLp) return;
  sh.gxLp = true;
  var HOLD = 350, SLOP = 10, CAP = 2000;
  var TILE = "[data-gxid]", HEAD = ".gx-sec", CARD = ".ax-card[data-fxid]", SKEL = ".gx-skel", FCARD = ".fx-root .fx-card[data-fxid]";   // 0.81.0: 폴더 칸 길게 누르기 = 폴더 메뉴
  var S = { ids: new Set(), on: false };
  var pend = null, press = null, drag = null, fired = 0, firedId = -1, swallow = 0, bar = null, pill = null, sheet = null, toastT = 0, tz = null;

  var css = "" +
    "[data-gxid],.gx-skel,.gx-sec,.fx-card,.ax-card{-webkit-touch-callout:none;-webkit-user-select:none;user-select:none}" +
    "[data-gxid] img{-webkit-touch-callout:none;-webkit-user-drag:none}" +
    ".lp-mode .fx-cell,.lp-mode .fx-fr{position:relative}" +
    ".lp-mode [data-gxid]::after{content:'';position:absolute;left:6px;top:6px;width:22px;height:22px;box-sizing:border-box;border-radius:50%;border:2px solid #fff;background:rgba(0,0,0,.35);pointer-events:none;z-index:2}" +
    ".lp-mode [data-gxid].lp-on::after{border-color:#2563eb;background:#2563eb url(\"data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 24 24' fill='none' stroke='%23fff' stroke-width='3.2' stroke-linecap='round' stroke-linejoin='round'%3E%3Cpath d='M5 12.5l4.5 4.5L19 7.5'/%3E%3C/svg%3E\") center/16px no-repeat}" +
    ".lp-mode .lp-on img{opacity:.72}" +
    ".lp-bar{position:fixed;left:0;right:0;top:0;z-index:90;display:flex;align-items:center;gap:2px;height:calc(56px + env(safe-area-inset-top));box-sizing:border-box;padding:env(safe-area-inset-top) 8px 0;background:var(--bx-canvas,#fff);color:var(--bx-t1,#111);border-bottom:1px solid var(--bx-line2,#ddd);font-family:inherit}" +
    ".lp-bar button{border:0;background:none;color:inherit;font:inherit;cursor:pointer}" +
    ".lp-x{flex:none;width:44px;height:44px;border-radius:999px;display:flex;align-items:center;justify-content:center}" +
    ".lp-x:active{background:var(--bx-subtle,#eee)}" +
    ".lp-n{flex:1;min-width:0;font-size:14px;font-weight:600;white-space:nowrap;overflow:hidden;text-overflow:ellipsis}" +
    ".lp-bar .lp-sa:disabled,.lp-bar .lp-ic:disabled{opacity:.4}" +
    /* 0.66.0: 선택 중에는 어디를 눌러도 브라우저의 길게 누르기 메뉴·글자 선택이 뜨지 않게 */
    "html.lp-mode body,html.lp-mode body *{-webkit-touch-callout:none;-webkit-user-select:none;user-select:none}" +
    "html.lp-mode input,html.lp-mode textarea{-webkit-user-select:text;user-select:text}" +
    ".lp-bar .lp-sa-t{flex-shrink:0;min-height:44px;padding:0 12px;border-radius:999px;font-size:14px;font-weight:600;color:var(--bx-acc,#2563eb)}.lp-bar .lp-sa-t:active{background:rgba(127,127,127,.18)}.lp-bar .lp-sa-t:disabled{opacity:.4}" +
    ".lp-bar .lp-ic{flex-shrink:0;width:44px;height:44px;display:flex;align-items:center;justify-content:center;border-radius:999px}" +
    ".gx-sec-c{cursor:pointer}" +
    /* 0.68.2: 선택 중에는 위쪽 알약과 아래 메뉴를 숨겨 선택 막대만 남긴다 */
    ".lp-pill{position:fixed;left:50%;bottom:calc(14px + env(safe-area-inset-bottom));transform:translateX(-50%);z-index:90;display:flex;gap:4px;padding:6px 10px;border-radius:999px;background:var(--bx-canvas,#fff);color:var(--bx-t1,#111);box-shadow:0 6px 24px rgba(0,0,0,.22),0 0 0 1px var(--bx-line2,#ddd);font-family:inherit}" +
    ".lp-pill .lp-pb{border:0;background:none;color:inherit;font:inherit;cursor:pointer;min-width:64px;min-height:48px;padding:4px 10px;border-radius:999px;display:flex;flex-direction:column;align-items:center;justify-content:center;gap:2px}" +
    ".lp-pill .lp-pb span{font-size:11px;font-weight:600}.lp-pill .lp-pb:active{background:rgba(127,127,127,.18)}" +
    "html.lp-mode .gx-nav,html.lp-mode .gx-hpill{opacity:0!important;visibility:hidden!important;pointer-events:none!important}" +
    ".lp-bar .lp-ic:active{background:rgba(127,127,127,.18)}" +
    ".lp-bar .lp-act:disabled{opacity:.5}" +
    ".lp-scrim{position:fixed;inset:0;z-index:95;background:rgba(0,0,0,.45);display:flex;align-items:flex-end;justify-content:center}" +
    ".lp-sheet{width:100%;max-width:560px;box-sizing:border-box;background:var(--bx-canvas,#fff);color:var(--bx-t1,#111);border-radius:18px 18px 0 0;padding:14px 16px calc(14px + env(safe-area-inset-bottom));font-family:inherit}" +
    ".lp-sheet h3{margin:0 0 8px;font-size:16px}" +
    ".lp-sheet button{display:block;width:100%;text-align:left;border:0;border-top:1px solid var(--bx-line2,#e5e5e5);background:none;color:inherit;font:inherit;font-size:15px;padding:14px 4px;cursor:pointer}" +
    ".lp-sheet button:disabled{opacity:.5}" +
    ".lp-sheet p{margin:0 0 6px;font-size:13px;color:var(--bx-t3,#777)}" +
    ".lp-toast{position:fixed;left:50%;bottom:calc(88px + env(safe-area-inset-bottom));transform:translateX(-50%);z-index:99;max-width:86vw;padding:9px 14px;border-radius:999px;background:var(--bx-t1,#222);color:var(--bx-canvas,#fff);font-size:13px;pointer-events:none}";
  var st = document.createElement("style");
  st.textContent = css;
  document.head.appendChild(st);

  function toast(t) {
    var e = document.querySelector(".lp-toast");
    if (!e) { e = document.createElement("div"); e.className = "lp-toast"; e.setAttribute("role", "status"); document.body.appendChild(e); }
    e.textContent = t;
    clearTimeout(toastT);
    toastT = setTimeout(function () { e.remove(); }, 2600);
  }
  function buzz() { try { navigator.vibrate && navigator.vibrate(12); } catch (e) {} }

  /* ---- 선택 저장소 */
  function mark(el) {
    if (el.nodeType !== 1) return;
    var list = el.matches && el.matches(TILE) ? [el] : [];
    if (el.querySelectorAll) list = list.concat(Array.prototype.slice.call(el.querySelectorAll(TILE)));
    for (var i = 0; i < list.length; i++) {
      if (pend && list[i].dataset.gxgi === pend.gi && Date.now() - pend.t < 15000) { pend = null; if (S.ids.size < CAP) S.ids.add(list[i].dataset.gxid); bar && (bar.querySelector(".lp-n").textContent = S.ids.size.toLocaleString("ko-KR") + "장 선택됨"); }
      list[i].classList.toggle("lp-on", S.ids.has(list[i].dataset.gxid));
    }
  }
  var mo = new MutationObserver(function (ms) {
    if (!S.on) return;
    for (var i = 0; i < ms.length; i++) {
      var m = ms[i];
      if (m.type === "attributes") mark(m.target);
      else for (var j = 0; j < m.addedNodes.length; j++) mark(m.addedNodes[j]);
    }
  });
  /* 뒤로 가기: 선택 상태와 머리글 메뉴도 한 단계로 센다 (앱의 뒤로 가기 목록 gxLy 에 올린다) */
  var layerSel = null, layerSheet = null;
  function pushLayer(f) {
    var L = sh.gxLy;
    if (!L) return null;
    var e = { ax: 1, f: f };
    var ua = navigator.userActivation;
    if (ua && !ua.isActive) {
      /* 길게 누르는 순간에는 아직 "사용자 조작"이 아니다. 손가락을 떼는 순간에 기록을 쌓는다 (안 그러면 크롬이 이 기록을 건너뛰어, 뒤로 가기가 앱을 내린다) */
      var go = function () { off(); if (!e.dead) { e.def = 0; L.push(e); } };
      var off = function () { for (var n of ["pointerup", "touchend", "click"]) document.removeEventListener(n, go, true); };
      e.def = 1; e.off = off;
      for (var n of ["pointerup", "touchend", "click"]) document.addEventListener(n, go, true);
      return e;
    }
    L.push(e);
    return e;
  }
  function popLayer(e) { if (!e) return; if (e.def) { e.dead = 1; e.off && e.off(); return; } if (sh.gxLy) sh.gxLy.drop(e); }
  function render() {
    document.documentElement.classList.toggle("lp-mode", S.on);
    if (!S.on) {
      if (layerSel) { var le = layerSel; layerSel = null; popLayer(le); }
      if (bar) { bar.remove(); bar = null; } if (pill) { pill.remove(); pill = null; }
      mo.disconnect();
      var on = document.querySelectorAll(".lp-on");
      for (var i = 0; i < on.length; i++) on[i].classList.remove("lp-on");
      return;
    }
    if (!layerSel) layerSel = pushLayer(function () { layerSel = null; clear(); });
    if (!bar) {
      bar = document.createElement("div");
      bar.className = "lp-bar";
      bar.setAttribute("role", "toolbar");
      bar.setAttribute("aria-label", "선택 도구");
      bar.innerHTML = "<button type='button' class='lp-x' aria-label='선택 취소'><svg viewBox='0 0 24 24' width='22' height='22' fill='none' stroke='currentColor' stroke-width='2' stroke-linecap='round'><path d='M18 6L6 18M6 6l12 12'/></svg></button><span class='lp-n' aria-live='polite'></span><button type='button' class='lp-sa-t lp-sa' aria-label='전체 선택'>전체선택</button>";
      pill = document.createElement('div'); pill.className = 'lp-pill'; pill.setAttribute('role', 'toolbar'); pill.setAttribute('aria-label', '선택한 사진 작업');
      pill.innerHTML = "<button type='button' class='lp-pb lp-link' aria-label='링크 공유' title='링크 공유'><svg viewBox='0 0 24 24' width='22' height='22' fill='none' stroke='currentColor' stroke-width='2' stroke-linecap='round' stroke-linejoin='round'><path d='M10 14a4 4 0 0 0 5.7 0l3-3a4 4 0 0 0-5.7-5.7l-1 1M14 10a4 4 0 0 0-5.7 0l-3 3a4 4 0 0 0 5.7 5.7l1-1'/></svg><span>링크</span></button><button type='button' class='lp-pb lp-share' aria-label='공유' title='공유'><svg viewBox='0 0 24 24' width='22' height='22' fill='none' stroke='currentColor' stroke-width='2' stroke-linecap='round' stroke-linejoin='round'><circle cx='18' cy='5' r='2.6'/><circle cx='6' cy='12' r='2.6'/><circle cx='18' cy='19' r='2.6'/><path d='M8.3 10.8l7.4-4.3M8.3 13.2l7.4 4.3'/></svg><span>공유</span></button><button type='button' class='lp-pb lp-more' aria-label='더보기' title='더보기'><svg viewBox='0 0 24 24' width='22' height='22' fill='none' stroke='currentColor' stroke-width='2.4' stroke-linecap='round'><path d='M12 5.5h.01M12 12h.01M12 18.5h.01'/></svg><span>더보기</span></button>";
      bar.querySelector(".lp-x").onclick = clear;
      bar.querySelector(".lp-sa").onclick = selectAll;
      pill.querySelector(".lp-link").onclick = function () { if (!S.ids.size) return; if (sh.GxFt && sh.GxFt.linkMany) sh.GxFt.linkMany(Array.from(S.ids), clear); else toast("링크 공유를 아직 불러오지 못했어요"); };
      pill.querySelector(".lp-more").onclick = function () { if (!S.ids.size) return; if (sh.GxFt && sh.GxFt.moreMany) sh.GxFt.moreMany(Array.from(S.ids), clear, [{ label: "앨범에 추가", icon: "album", f: addToAlbum }, { label: "원본 다운로드", icon: "down", f: function () { if (sh.GxFt && sh.GxFt.downloadMany) sh.GxFt.downloadMany(Array.from(S.ids), clear); else toast("다운로드를 아직 불러오지 못했어요"); } }]); };
      pill.querySelector(".lp-share").onclick = function () { if (!S.ids.size) return; if (sh.GxFt && sh.GxFt.shareMany) sh.GxFt.shareMany(Array.from(S.ids), clear); else toast("공유를 아직 불러오지 못했어요"); };
      document.body.appendChild(bar); document.body.appendChild(pill);
      mo.observe(document.body, { subtree: true, childList: true, attributes: true, attributeFilter: ["data-gxid"] });
    }
    bar.querySelector(".lp-n").textContent = S.ids.size.toLocaleString("ko-KR") + "장 선택됨";
    mark(document.body);
  }
  function clear() { pend = null; secDone = {}; S.ids.clear(); S.on = false; closeSheet(); render(); }
  function add(ids) {
    var n = 0;
    for (var i = 0; i < ids.length && S.ids.size < CAP; i++) if (!S.ids.has(ids[i])) { S.ids.add(ids[i]); n++; }
    if (ids.length > n && S.ids.size >= CAP) toast("한 번에 최대 " + CAP.toLocaleString("ko-KR") + "장까지 선택돼요");
    S.on = S.ids.size > 0 || !!pend;
    render();
  }
  function toggle(id) {
    if (S.ids.has(id)) S.ids.delete(id);
    else if (S.ids.size >= CAP) { toast("한 번에 최대 " + CAP.toLocaleString("ko-KR") + "장까지 선택돼요"); return; }
    else S.ids.add(id);
    S.on = S.ids.size > 0;
    render();
  }

  /* 0.62.0: 전체 선택. 타임라인이면 사진 목록을 이어 받아(최대 CAP 장) 모두, 그 밖의 화면은 지금 그려진 사진을 모두 고른다. */
  var selAll = 0;
  function selectAll() {
    if (selAll) return;
    var tab = (document.querySelector(".gx-hpill") || {}).dataset;
    var btn = bar && bar.querySelector(".lp-sa");
    if (!tab || tab.tab !== "timeline") {
      var scopeEl = document, cands = [".rc-detail", ".ax-root"];   // 앨범·기록 상세가 열려 있으면 그 안의 칸만 (아래에 깔린 사진 목록 칸이 섞이지 않게)
      for (var ci = 0; ci < cands.length && scopeEl === document; ci++) { var cl = document.querySelectorAll(cands[ci]); for (var cj = cl.length - 1; cj >= 0; cj--) if (cl[cj].querySelector(TILE)) { scopeEl = cl[cj]; break; } }
      var ids = Array.prototype.map.call(scopeEl.querySelectorAll(TILE), function (n) { return n.dataset.gxid; });
      if (!ids.length) { toast("선택할 사진이 없어요"); return; }
      add(ids); return;
    }
    selAll = 1; btn && (btn.disabled = true);
    var sc = null;
    try { sc = localStorage.getItem("gx.scope"); } catch (e) {}
    var ids2 = [], cursor = null, pages = 0;
    (function step() {
      var u = "/api/timeline?limit=500" + (sc && sc !== "all" ? "&scope=" + encodeURIComponent(sc) : "") + (cursor ? "&cursor=" + encodeURIComponent(cursor) : "");
      fetch(u, { credentials: "same-origin" }).then(function (r) { if (!r.ok) throw new Error(r.status); return r.json(); }).then(function (d) {
        (d.items || []).forEach(function (it) { ids2.push(it.id); });
        pages++;
        var nn = bar && bar.querySelector(".lp-n"); if (nn) nn.textContent = ids2.length.toLocaleString("ko-KR") + "장 불러오는 중…";
        if (d.next_cursor && ids2.length < CAP && pages < 40) { cursor = d.next_cursor; return step(); }
        selAll = 0; btn && (btn.disabled = false);
        add(ids2.slice(0, CAP));
      }).catch(function () { selAll = 0; btn && (btn.disabled = false); render(); toast("사진 목록을 불러오지 못했어요. 다시 시도해 주세요"); });
    })();
  }
  function addToAlbum() {
    if (!S.ids.size) return;
    if (!sh.axAdd) { toast("앨범을 아직 불러오지 못했어요. 잠시 뒤 다시 눌러 주세요"); return; }
    sh.axAdd({ ids: Array.from(S.ids), done: clear });
  }
  sh.gxSel = { get ids() { return Array.from(S.ids); }, get on() { return S.on; }, clear: clear };

  /* ---- 날짜·월·해 머리글 메뉴 */
  function closeSheet() { if (layerSheet) { var le = layerSheet; layerSheet = null; popLayer(le); } if (sheet) { sheet.remove(); sheet = null; } }
  function getTz() {
    if (tz) return Promise.resolve(tz);
    return fetch("/api/auth/session", { credentials: "same-origin" }).then(function (r) { return r.ok ? r.json() : null; })
      .then(function (d) { tz = (d && d.timezone) || "Asia/Seoul"; return tz; }).catch(function () { tz = "Asia/Seoul"; return tz; });
  }
  function parseHead(h) {
    var t = ((h.querySelector(".gx-sec-t") || h).textContent || "").trim();
    var m = t.match(/^(\d{4})년\s*(?:(\d{1,2})월)?\s*(?:(\d{1,2})일)?/);
    if (!m) return null;
    var c = (h.querySelector(".gx-sec-c") || {}).textContent || "";
    return { y: +m[1], m: m[2] ? +m[2] : 0, d: m[3] ? +m[3] : 0, title: t, count: parseInt(c.replace(/[^0-9]/g, ""), 10) || 0 };
  }
  function keyOf(iso, zone) {
    var p = new Intl.DateTimeFormat("en-CA", { timeZone: zone, year: "numeric", month: "2-digit", day: "2-digit" }).formatToParts(new Date(iso)), o = {};
    for (var i = 0; i < p.length; i++) o[p[i].type] = p[i].value;
    return o.year + "-" + o.month + "-" + o.day;
  }
  function pad(n) { return (n < 10 ? "0" : "") + n; }
  function collect(hd, zone, onProg) {
    var lo, hi;
    if (hd.d) lo = hi = hd.y + "-" + pad(hd.m) + "-" + pad(hd.d);
    else if (hd.m) { lo = hd.y + "-" + pad(hd.m) + "-01"; hi = hd.y + "-" + pad(hd.m) + "-31"; }
    else { lo = hd.y + "-01-01"; hi = hd.y + "-12-31"; }
    var startMonth = hd.y + "-" + pad(hd.m ? hd.m : 12);
    var ids = [], cursor = null, pages = 0;
    function step() {
      var u = "/api/timeline?limit=500" + (cursor ? "&cursor=" + encodeURIComponent(cursor) : "&month=" + startMonth);
      return fetch(u, { credentials: "same-origin" }).then(function (r) { if (!r.ok) throw new Error(r.status); return r.json(); }).then(function (d) {
        var items = d.items || [], past = false;
        for (var i = 0; i < items.length; i++) {
          var k = keyOf(items[i].taken_at, zone);
          if (k < lo) { past = true; break; }
          if (k <= hi) ids.push(items[i].id);
        }
        pages++;
        onProg && onProg(ids.length);
        if (past || !d.next_cursor || ids.length >= CAP || pages >= 40) return ids;
        cursor = d.next_cursor;
        return step();
      });
    }
    return step();
  }
  function openHead(h) {
    var hd = parseHead(h);
    if (!hd) return;
    var kind = hd.d ? "날짜" : hd.m ? "달" : "해";
    closeSheet();
    sheet = document.createElement("div");
    sheet.className = "lp-scrim";
    layerSheet = pushLayer(function () { layerSheet = null; closeSheet(); });
    sheet.innerHTML = "<div class='lp-sheet' role='dialog' aria-label='머리글 메뉴'><h3></h3><p></p><button type='button' class='lp-all'></button><button type='button' class='lp-no'>닫기</button></div>";
    sheet.querySelector("h3").textContent = hd.title;
    sheet.querySelector("p").textContent = hd.count ? hd.count.toLocaleString("ko-KR") + "장" : "";
    var all = sheet.querySelector(".lp-all");
    all.textContent = "이 " + kind + " 사진 모두 선택";
    sheet.onclick = function (e) { if (e.target === sheet) closeSheet(); };
    sheet.querySelector(".lp-no").onclick = closeSheet;
    all.onclick = function () {
      all.disabled = true;
      all.textContent = "불러오는 중…";
      getTz().then(function (z) { return collect(hd, z, function (n) { all.textContent = "불러오는 중… " + n.toLocaleString("ko-KR") + "장"; }); })
        .then(function (ids) { closeSheet(); if (!ids.length) { toast("선택할 사진을 찾지 못했어요"); return; } buzz(); add(ids); })
        .catch(function (er) { console.error("lp collect", er && er.message); all.disabled = false; all.textContent = "이 " + kind + " 사진 모두 선택"; toast("사진 목록을 불러오지 못했어요. 다시 시도해 주세요"); });
    };
    document.body.appendChild(sheet);
  }

  /* ---- 인식기 */
  function fire(t, p) {
    fired = Date.now(); firedId = p ? p.id : -1;
    buzz();
    if (t.matches(SKEL)) { pend = { gi: t.dataset.gxsk, t: Date.now() }; S.on = true; render(); p && dragStart(p); }   // 아직 불러오는 중인 칸: 선택 모드로 들어가고, 사진이 도착하면 그 칸이 선택된다
    else if (t.matches(TILE)) {
      /* 이미 선택된 칸을 길게 누르면 선택 취소 + 그대로 끌면 지나간 칸이 취소된다 (끌어서 선택의 반대) */
      if (S.ids.has(t.dataset.gxid)) { unpick(t.dataset.gxid, t); p && dragStart(p, "del"); }
      else { add([t.dataset.gxid]); p && dragStart(p, "add"); }
    }
    else if (t.matches(HEAD)) openHead(t);
    else if (t.matches(CARD)) window.dispatchEvent(new CustomEvent("gx:lp", { detail: { kind: "album", id: t.dataset.fxid } }));
    else if (t.matches(FCARD)) window.dispatchEvent(new CustomEvent("gx:lp", { detail: { kind: "folder", id: t.dataset.fxid, name: (t.querySelector(".fx-name") || {}).textContent || "" } }));   // 폴더·앨범 메뉴는 각 화면이 연다
  }
  function targetOf(n) {
    if (!n || !n.closest) return null;
    if (n.closest(".bx-root,.lp-bar,.lp-sheet,input,textarea,select,[contenteditable=true]")) return null;
    return n.closest(TILE + "," + HEAD + "," + CARD + "," + FCARD + "," + SKEL);
  }
  /* ---- 끌어서 선택 */
  function scrollerOf(el) {
    for (var n = el; n && n !== document.body; n = n.parentElement) {
      var o = getComputedStyle(n).overflowY;
      if ((o === "auto" || o === "scroll") && n.scrollHeight > n.clientHeight + 2) return n;
    }
    return document.scrollingElement;
  }
  // 끌어서 선택하는 동안에는 다른 드래그(지도 시트·당겨서 새로고침·닫기 제스처 등)가 이 움직임을 보지 못하게 window 의 캡처 단계에서 끊는다.
  function dragTouch(e) { if (drag) { e.preventDefault(); e.stopImmediatePropagation(); } }
  function dragPtr(e) { if (drag && e.pointerId === drag.id) { dragMove(e); e.stopImmediatePropagation(); } }
  function unpick(id, t) {
    S.ids.delete(id);
    if (t) t.classList.remove("lp-on");
    if (!S.ids.size) { S.on = false; render(); return; }   // 마지막 하나까지 취소하면 선택 모드가 끝난다
    if (bar) bar.querySelector(".lp-n").textContent = S.ids.size.toLocaleString("ko-KR") + "장 선택됨";
  }
  function dragStart(p, mode) {
    if (p.touch === false) return;
    drag = { mode: mode || "add", id: p.id, x: p.x, y: p.y, sc: scrollerOf(p.t), raf: 0 };
    window.addEventListener("touchmove", dragTouch, { capture: true, passive: false });
    window.addEventListener("pointermove", dragPtr, true);
  }
  function dragPick(x, y) {
    var el = document.elementFromPoint(x, y), t = el && targetOf(el);
    if (!t || !t.matches(TILE)) return;
    var id = t.dataset.gxid;
    if (drag && drag.mode === "del") { if (S.ids.has(id)) unpick(id, t); return; }
    if (S.ids.has(id)) return;
    if (S.ids.size >= CAP) { toast("한 번에 최대 " + CAP.toLocaleString("ko-KR") + "장까지 선택돼요"); return; }
    S.ids.add(id);
    t.classList.add("lp-on");
    if (!S.on || !bar) { S.on = true; render(); } else bar.querySelector(".lp-n").textContent = S.ids.size.toLocaleString("ko-KR") + "장 선택됨";
  }
  function dragEdge() {
    if (!drag) return;
    var sc = drag.sc;
    if (sc) {
      var r = sc === document.scrollingElement ? { top: 0, bottom: innerHeight } : sc.getBoundingClientRect();
      var top = Math.max(r.top, 0) + 90, bot = Math.min(r.bottom, innerHeight) - 90, dy = 0;
      if (drag.y < top) dy = -Math.ceil((top - drag.y) / 6);
      else if (drag.y > bot) dy = Math.ceil((drag.y - bot) / 6);
      if (dy) { sc.scrollTop += Math.max(-24, Math.min(24, dy)); dragPick(drag.x, drag.y); }
    }
    drag.raf = requestAnimationFrame(dragEdge);
  }
  function dragMove(e) {
    var x0 = drag.x, y0 = drag.y, dx = e.clientX - x0, dy = e.clientY - y0, n = Math.max(1, Math.ceil(Math.hypot(dx, dy) / 12));
    for (var i = 1; i <= n; i++) dragPick(x0 + dx * i / n, y0 + dy * i / n);   // 빨리 끌어도 사이의 칸을 빠뜨리지 않게 12px 마다 본다
    drag.x = e.clientX; drag.y = e.clientY;
    if (!drag.raf) drag.raf = requestAnimationFrame(dragEdge);
  }
  function dragEnd() {
    if (!drag) return;
    cancelAnimationFrame(drag.raf);
    window.removeEventListener("touchmove", dragTouch, true); window.removeEventListener("pointermove", dragPtr, true);
    drag = null;
    fired = Date.now(); swallow = Date.now();
  }
  function cancel() { if (press) { clearTimeout(press.timer); press = null; } }
  document.addEventListener("pointerdown", function (e) {
    if (e.pointerType === "mouse" && e.button !== 0) return;
    if (press) { cancel(); return; }          // 손가락이 둘이 되면 핀치로 본다
    swallow = 0;
    var t = e.pointerType === "mouse" ? null : targetOf(e.target);   // 마우스는 오른쪽 버튼(contextmenu)으로 같은 동작을 한다
    if (!t) return;
    press = { t: t, x: e.clientX, y: e.clientY, id: e.pointerId, touch: e.pointerType !== "mouse", timer: setTimeout(function () { var p = press; press = null; p && fire(p.t, p); }, HOLD) };
  }, true);
  document.addEventListener("pointermove", function (e) {
    if (drag && e.pointerId === drag.id) { dragMove(e); return; }
    if (press && e.pointerId === press.id && Math.abs(e.clientX - press.x) + Math.abs(e.clientY - press.y) > SLOP * 1.4) cancel();
  }, true);
  function up(e) { if (drag) { dragEnd(); return; } if (press) cancel(); else if (fired && Date.now() - fired < 900 && (firedId < 0 || (e && e.pointerId === firedId))) { swallow = Date.now(); firedId = -1; } }   // 길게 누른 그 손가락을 뗄 때만 (그 뒤의 다른 탭은 삼키지 않는다: 0.72.8)
  document.addEventListener("pointerup", up, true);
  document.addEventListener("pointercancel", function () { cancel(); dragEnd(); }, true);
  document.addEventListener("touchstart", function (e) { if (e.touches.length > 1) cancel(); }, { capture: true, passive: true });
  document.addEventListener("click", function (e) {
    if (swallow && Date.now() - swallow < 450 && !(e.target && e.target.closest && e.target.closest(".lp-pill,.lp-bar,.lp-sheet"))) { swallow = 0; e.stopPropagation(); e.preventDefault(); return; }   // 손가락을 뗀 직후의 click 한 번 (메뉴가 손가락 밑에 생겨도 닫히지 않게)
    var nb = e.target && e.target.closest && e.target.closest("nav button, nav a");
    if (S.on && nb) { clear(); return; }
    if (!S.on) return;
    var t = targetOf(e.target);
    if (t && t.matches(TILE)) { e.stopPropagation(); e.preventDefault(); toggle(t.dataset.gxid); }
  }, true);
  document.addEventListener("contextmenu", function (e) {
    if (e.target && e.target.closest && e.target.closest(".bx-root img,.bx-root video")) { e.preventDefault(); return; }   // 크게 보기: 브라우저의 이미지 메뉴만 막는다 (핀치·이동·모션 사진은 뷰어가 그대로 처리)
    var t = targetOf(e.target);
    // 선택 중이거나 방금 길게 눌렀다면 손가락이 칸 밖으로 조금 벗어났어도(머리글·막대 위) 브라우저 메뉴는 막는다
    if (!t) { if ((S.on || press || (fired && Date.now() - fired < 1500)) && !(e.target && e.target.closest && e.target.closest("input,textarea,[contenteditable]"))) e.preventDefault(); return; }
    e.preventDefault();
    if (e.pointerType === "touch" || (fired && Date.now() - fired < 900)) return;   // 터치는 위 타이머가 처리했다
    fire(t);
  }, true);
  document.addEventListener("keydown", function (e) {
    if (e.key === "Escape") { if (sheet) closeSheet(); else if (S.on) clear(); }
    else if ((e.key === " " || e.key === "Enter") && S.on) {
      var t = targetOf(document.activeElement);
      if (t && t.matches(TILE)) { e.preventDefault(); toggle(t.dataset.gxid); }
    }
  }, true);
  window.addEventListener("pagehide", function () { S.ids.clear(); });
  /* 머리글 오른쪽의 '000장' 을 누르면 그 날짜·달·해 사진을 모두 선택한다 (선택 모드로 들어간다). 길게 눌러 여는 메뉴와 같은 collect() 를 쓴다. */
  var secBusy = 0, secDone = {};   // 머리글 제목 → 그 숫자를 눌러 선택한 사진 id (다시 누르면 그만큼 해제)
  document.addEventListener("click", function (e) {
    var c = e.target && e.target.closest && e.target.closest(".gx-sec-c");
    if (!c) return;
    var h = c.closest(HEAD); if (!h) return;
    e.preventDefault(); e.stopPropagation();
    if (secBusy) return;
    var hd = parseHead(h); if (!hd) return;
    var got = secDone[hd.title];
    if (got && got.length && got.every(function (id) { return S.ids.has(id); })) {
      got.forEach(function (id) { S.ids.delete(id); }); delete secDone[hd.title]; S.on = S.ids.size > 0; buzz(); render(); return;
    }
    secBusy = 1; buzz(); toast("사진을 불러오는 중…");
    getTz().then(function (z) { return collect(hd, z, function (n) { toast("불러오는 중… " + n.toLocaleString("ko-KR") + "장"); }); })
      .then(function (ids) { secBusy = 0; if (!ids.length) { toast("선택할 사진을 찾지 못했어요"); return; } secDone[hd.title] = ids.slice(); add(ids); })
      .catch(function (er) { secBusy = 0; console.error("lp sec", er && er.message); toast("사진 목록을 불러오지 못했어요. 다시 시도해 주세요"); });
  }, true);
  /* 처음 한 번만 길게 누르기를 알려 준다 */
  var hintT = setInterval(function () {
    if (!document.querySelector(TILE)) return;
    clearInterval(hintT);
    try { if (localStorage.getItem("gx.lph")) return; localStorage.setItem("gx.lph", "1"); } catch (e) { return; }
    setTimeout(function () { if (!S.on) toast("사진을 길게 누르면 여러 장을 고를 수 있어요"); }, 1500);
  }, 1500);
}

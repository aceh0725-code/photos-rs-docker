// 사진 올리기 화면과 업로드 대기열 (프로필 메뉴의 "업로드" 항목에서 연다).
// public/assets/up-p42.js 를 모듈로 옮긴 것이다. 동작은 같고, 시작할 때 lib/core/boot.js 가 install() 을 한 번 부른다.
import { sh } from "../lib/core/shared.js";
import { notice } from "../lib/snack.js";
import { csrfToken } from "../lib/core/net.js";
import { fxMem } from "../lib/core/folders.js";
import { gpsRedacted } from "../lib/core/gpsredact.js";
/* 올리기 (0.41.13): 전체 화면 '사진 올리기' + 백그라운드 업로드 + '업로드 대기열'.
 * - 올리기 화면에서 파일을 고르고 '올리기 시작'을 누르면 화면이 닫히고 업로드는 이 페이지가 열려 있는 동안 계속된다 (다른 탭으로 이동·화면 전환과 무관).
 * - 프로필 메뉴의 '업로드 대기열'에서 파일별 크기·속도·진행률을 본다. 앱 자체의 파일 크기 제한은 없다.
 * - 브라우저를 완전히 닫거나 OS 가 앱을 종료하면 이어 올릴 수 없다 (웹 앱의 한계). 올리는 중에 닫으려 하면 경고한다. */
export function install() {
  var W = window, D = document, T = sh.GxFt;
  if (!T) { D.addEventListener("DOMContentLoaded", function () { if (sh.GxFt) init(sh.GxFt); }); } else init(T);
  function init(T) {
    if (T.__up42) return; T.__up42 = 1;
    var UI = { image: "M5 3h14a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2z M3 16l5-5 4 4 3-3 6 6 M15.5 8.5h.01", video: "M5 5h9a2 2 0 0 1 2 2v10a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V7a2 2 0 0 1 2-2z M16 10l5-3v10l-5-3z", x: "M6 6l12 12M18 6L6 18" };
    function svg(d, n, fill) { return '<svg viewBox="0 0 24 24" width="' + n + '" height="' + n + '" fill="' + (fill ? "currentColor" : "none") + '" stroke="' + (fill ? "none" : "currentColor") + '" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="' + d + '"/></svg>'; }
    function kind(f) { return svg(f.type.indexOf("video/") === 0 ? UI.video : UI.image, 26); }
    var IS_ANDROID = /Android/i.test(navigator.userAgent || "");
    var PICK_ACCEPT = IS_ANDROID ? "*/*" : "image/*,video/*,image/heic,image/heif,.heic,.heif";
    function el(t, c, x) { var e = D.createElement(t); if (c) e.className = c; if (x != null) e.textContent = x; return e; }
    function fmt(n) { if (!isFinite(n)) return "-"; if (n < 1024) return n + " B"; if (n < 1048576) return Math.round(n / 1024) + " KB"; if (n < 1073741824) return (n / 1048576).toFixed(n >= 10485760 ? 0 : 1) + " MB"; return (n / 1073741824).toFixed(2) + " GB"; }
    function dur(s) { if (!isFinite(s) || s < 0) return ""; s = Math.round(s); if (s < 60) return s + "초"; if (s < 3600) return Math.floor(s / 60) + "분 " + (s % 60) + "초"; return Math.floor(s / 3600) + "시간 " + Math.floor(s % 3600 / 60) + "분"; }
    var ERR = { 0: "네트워크가 끊겼어요", 401: "다시 로그인해 주세요", 403: "NAS에서 쓸 권한이 없어요", 404: "올리기가 꺼져 있거나 올릴 수 없는 폴더예요", 409: "같은 이름이 너무 많아요", 411: "파일 크기를 알 수 없어요", 415: "지원하지 않는 형식이에요", 422: "빈 파일이에요", 429: "서버가 바빠요", 502: "NAS에 연결하지 못했어요", 503: "NAS에 연결하지 못했어요", 507: "용량 한도를 넘어요" };
    var jobs = [], seq = 0, running = 0, MAXC = 2, listeners = [];
    function emit() { listeners.forEach(function (f) { try { f(); } catch (e) {} }); ring(); }
    function live() { return jobs.filter(function (j) { return j.state === "wait" || j.state === "run"; }); }

    /* ---- 전송 ---- */
    function send(j) {
      return new Promise(function (ok, no) {
        var x = new XMLHttpRequest(); j.xhr = x;
        x.open("PUT", "/api/upload?name=" + encodeURIComponent(j.file.name) + (j.folder ? "&folder_id=" + j.folder.id : "") + (j.live ? "&live=1" : "")); x.withCredentials = true;
        x.setRequestHeader("X-CSRF-Token", csrfToken || "");
        if (j.file.type) x.setRequestHeader("X-File-Type", j.file.type);
        x.upload.onprogress = function (e) {
          var now = Date.now(); j.loaded = e.loaded; j.total = e.total || j.file.size;
          if (now - j.lastAt >= 700) { var v = (e.loaded - j.lastLoaded) * 1000 / (now - j.lastAt); j.speed = j.speed ? j.speed * 0.5 + v * 0.5 : v; j.lastLoaded = e.loaded; j.lastAt = now; }
          emit();
        };
        x.onload = function () { if (x.status >= 200 && x.status < 300) { try { var r = JSON.parse(x.responseText); j.saved = !!r.live; } catch (e) { j.saved = false; } ok(); } else no(x.status); };
        x.onerror = function () { no(0); }; x.onabort = function () { no(-1); }; x.ontimeout = function () { no(0); };
        x.send(j.file);
      });
    }
    function pump() {
      while (running < MAXC) {
        var j = jobs.find(function (q) { return q.state === "wait" && q.retryAt <= Date.now(); }); if (!j) break;
        running++; j.state = "run"; j.loaded = 0; j.speed = 0; j.lastLoaded = 0; j.lastAt = Date.now(); j.t0 = Date.now(); emit();
        (function (j) {
          send(j).then(function () {
            j.speed = 0;
            j.state = "done"; j.loaded = j.total = j.file.size; W.dispatchEvent(new CustomEvent("gx:uploaded")); })
            .catch(function (s) {
              if (s === -1) { j.state = "cancel"; return; }
              if ((s === 0 || s === 429 || s === 502 || s === 503) && j.tries < 3) { j.tries++; j.state = "wait"; j.retryAt = Date.now() + 2000 * j.tries; j.err = (ERR[s] || "오류") + " · 다시 시도 중"; setTimeout(pump, 2000 * j.tries); return; }
              j.state = "fail"; j.err = ERR[s] || ("실패 (" + s + ")");
            }).then(function () { running--; j.xhr = null; emit(); pump(); });
        })(j);
      }
      emit();
    }
    function add(files, folder, live, rejected) {
      Array.prototype.forEach.call(files, function (f) { jobs.push({ id: ++seq, file: f, folder: folder, live: live, state: "wait", loaded: 0, total: f.size, speed: 0, tries: 0, err: "", retryAt: 0 }); });
      /* 고를 때 뺀 파일도 대기열에 이유와 함께 남긴다 */
      (rejected || []).forEach(function (f) { jobs.push({ id: ++seq, file: f, state: "skip", loaded: 0, total: f.size, speed: 0, tries: 0, err: "사진·동영상이 아니에요", retryAt: 0 }); });
      pump();
    }
    W.addEventListener("beforeunload", function (e) { if (live().length) { e.preventDefault(); e.returnValue = ""; } });

    /* ---- 화면 틀 ---- */
    function screen(title, cls) {
      var back = el("div", "up-screen " + (cls || "")), head = el("div", "up-head"), x = el("button", "up-x"), t = el("b", "up-t", title), body = el("div", "up-body"), foot = el("div", "up-foot");
      x.type = "button"; x.innerHTML = '<svg viewBox="0 0 24 24" width="22" height="22" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M19 12H5M12 19l-7-7 7-7"/></svg>'; x.setAttribute("aria-label", "뒤로"); head.appendChild(x); head.appendChild(t); back.appendChild(head); back.appendChild(body); back.appendChild(foot);
      D.body.appendChild(back); D.documentElement.classList.add("up-open");
      var drop = null, closed = false, hooks = [];
      function close() {
        if (closed) return; closed = true; if (drop) { var d = drop; drop = null; try { d(); } catch (e) {} }
        back.classList.remove("on"); setTimeout(function () { back.remove(); if (!D.querySelector(".up-screen")) D.documentElement.classList.remove("up-open"); }, 200);
        hooks.forEach(function (f) { try { f(); } catch (e) {} });
      }
      if (sh.gxBack) drop = sh.gxBack(close);
      x.onclick = function () { if (W.history && drop) W.history.back(); else close(); };
      requestAnimationFrame(function () { back.classList.add("on"); });
      return { box: back, body: body, foot: foot, title: t, close: close, onClose: function (f) { hooks.push(f); } };
    }

    T.screen = screen; T.fmt = fmt;

    /* 0.82.5 (사용자 요청): 어느 화면에서든 PC 의 파일을 끌어오면 올리기 화면을 연다. 놓는 곳은 올리기 화면의 "사진·동영상 선택" 칸이다.
       칸 밖에 놓으면 아무 일도 없다(브라우저가 파일을 열어 앱을 떠나지 않게 막는다). 앱 안에서 사진을 끄는 것(크롬은 Files 로 보인다)은 무시한다. */
    var innerDrag = false;
    function dragFiles(e) { var t = e.dataTransfer && e.dataTransfer.types; return !innerDrag && !!t && Array.prototype.indexOf.call(t, "Files") >= 0; }
    W.addEventListener("dragstart", function () { innerDrag = true; }, true);
    W.addEventListener("dragend", function () { innerDrag = false; }, true);
    W.addEventListener("dragenter", function (e) {
      if (!dragFiles(e) || !sh.gxA || D.querySelector(".lg-form") || D.querySelector(".up-screen.up-add")) return;
      T.upload();
    });
    W.addEventListener("dragover", function (e) { if (!dragFiles(e) || e.defaultPrevented) return; e.preventDefault(); e.dataTransfer.dropEffect = "none"; });
    W.addEventListener("drop", function (e) { if (e.dataTransfer && Array.prototype.indexOf.call(e.dataTransfer.types || [], "Files") >= 0) e.preventDefault(); innerDrag = false; });

    /* 0.82.0 (사용자 요청): 올린 폴더를 이 기기에 기억한다 (계정마다 최근 5개). 다음에 열면 가장 최근 폴더가 먼저 골라져 있고, '최근 폴더'에서 고를 수 있다. */
    function recKey() { return "gx.uprec." + (sh.gxA || ""); }
    function recents() { try { var v = JSON.parse(localStorage.getItem(recKey()) || "[]"); return Array.isArray(v) ? v.filter(function (x) { return x && x.id && x.path; }) : []; } catch (e) { return []; } }
    function recSave(v) { try { localStorage.setItem(recKey(), JSON.stringify(v.slice(0, 5))); } catch (e) { /* 저장 못 해도 올리기는 그대로 */ } }
    function remember(d) { if (d && d.id) recSave([{ id: d.id, path: d.path }].concat(recents().filter(function (x) { return x.id !== d.id; }))); }
    function forget(id) { recSave(recents().filter(function (x) { return x.id !== id; })); }



    /* ---- 올리기 화면 ---- */
    /* 올릴 위치에 같은 이름·크기의 파일이 있는지. 물어 보지 못하면 없는 것으로 본다 (앱 existsOnServer) */
    function existsAt(f, d) {
      return fetch("/api/upload/exists?name=" + encodeURIComponent(f.name) + "&size=" + f.size + (d ? "&folder_id=" + d.id : ""), { credentials: "same-origin" })
        .then(function (r) { return r.ok ? r.json() : {}; }).then(function (r) { return !!r.exists; }, function () { return false; });
    }
    /* 사진 안에 영상이 붙은 모션 포토인지 (앱 hasMotion 과 같은 기준): JPEG 은 앞 100바이트 뒤의 ftyp, HEIC 는 mpvd. 200MB 넘으면 보지 않는다 */
    function hasMotion(f) {
      var nm = (f.name || "").toLowerCase(), jpeg = f.type === "image/jpeg" || /\.jpe?g$/.test(nm);
      if (!(f.type.indexOf("image/") === 0 || /\.(jpe?g|heic|heif)$/.test(nm)) || f.size >= 200 * 1048576 || !f.stream) return Promise.resolve(false);
      var want = jpeg ? [0x66, 0x74, 0x79, 0x70] : [0x6d, 0x70, 0x76, 0x64], m = 0, at = 0, rd = f.stream().getReader();
      function step(r) {
        if (r.done) return false;
        var b = r.value;
        for (var i = 0; i < b.length; i++) {
          m = b[i] === want[m] ? m + 1 : b[i] === want[0] ? 1 : 0;
          if (m === 4) { if (!jpeg || at + i > 100) { rd.cancel().catch(function () {}); return true; } m = 0; }
        }
        at += b.length; return rd.read().then(step);
      }
      return rd.read().then(step).catch(function () { return false; });
    }
    /* list 의 항목마다 f 를 n 개씩 동시에 돌려 같은 차례의 결과 배열을 준다 */
    function limit(list, n, f) {
      var out = new Array(list.length), next = 0;
      function worker() { if (next >= list.length) return Promise.resolve(); var i = next++; return f(list[i]).then(function (v) { out[i] = v; return worker(); }); }
      var ws = []; for (var k = 0; k < Math.min(n, list.length); k++) ws.push(worker());
      return Promise.all(ws).then(function () { return out; });
    }
    T.upload = function (opts) {
      opts = opts || {};
      var r0 = !opts.folder && recents()[0];
      var S = screen("업로드", "up-add"), picked = [], urls = [], dest = opts.folder ? { id: opts.folder, path: "고른 폴더" } : r0 ? { id: r0.id, path: r0.path } : null;
      var inp = el("input"); inp.type = "file"; inp.multiple = true; inp.accept = PICK_ACCEPT; inp.style.display = "none";
      /* 0.79.0: 안드로이드 크롬은 accept 가 사진·동영상뿐이면 '사진 선택 도구'를 띄우는데, 이 도구는 파일 이름을 번호(예: 48300.heic)로 바꾸고
         모션포토 영상 부분을 빼고 줄 수 있다. 그래서 '파일' 선택 창(원본 그대로)을 쓴다.
         iOS 사파리는 accept 에 HEIC 가 있어야 HEIC 를 JPEG 로 바꾸지 않는다. */
      /* 0.80.5: "갤러리에서 고르기"는 뺐다 (사용자 요청). 안드로이드도 원본 파일 선택 창 하나만. */
      var info = el("p", "up-note", "확인하는 중…"), where = el("button", "up-where"), list = el("div", "up-files"), empty = el("button", "up-drop"), go = el("button", "up-go"), more = el("button", "up-more"); more.innerHTML = svg("M12 5v14M5 12h14", 20) + "<span>더 추가</span>";
      where.type = "button"; empty.type = "button"; go.type = "button"; more.type = "button";
      empty.innerHTML = '<span class="up-drop-i">'+svg("M21 12.5V19a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h6.5M3 17l5-5 4 4 3-3 6 6M18 2v6M15 5h6",24)+'</span><b>사진·동영상 선택</b><small>여러 장을 한꺼번에 고를 수 있어요 · 크기 제한 없음</small>';
      var rejected = [];
      var rec = el("div", "up-rec"), gw = el("p", "up-gwarn"); gw.setAttribute("role", "status"); gw.style.display = "none";
      S.body.appendChild(inp); S.body.appendChild(info); S.body.appendChild(where); S.body.appendChild(rec); S.body.appendChild(empty); S.body.appendChild(gw);
      /* 0.87.5: 만들기 > 업로드 가 이 화면을 바로 열므로, 올린 기록이 있으면 대기열로 가는 줄을 둔다 */
      if (jobs.length) { var qr = el("button", "up-drop up-qrow"); qr.type = "button"; qr.innerHTML = '<span class="up-drop-i">' + svg("M4 6h16M4 12h16M4 18h10", 24) + "</span><b>업로드 대기열</b><small>" + jobs.length + "개 항목 · " + live().length + "개 진행 중</small>"; qr.onclick = function () { T.uploadQueue(); }; S.body.insertBefore(qr, gw); }
      S.body.appendChild(list); S.foot.appendChild(more); S.foot.appendChild(go);
      S.onClose(function () { urls.forEach(function (u) { URL.revokeObjectURL(u); }); });
      function drawWhere(c) { where.textContent = ""; var i = el("span", "up-wi"), a = el("span", "up-wl", "올릴 위치"), b = el("span", "up-wv", dest ? dest.path : c.dest + " / 연-월 폴더 (자동)"), s = el("span", "up-wc", "바꾸기"); i.innerHTML = svg("M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z", 24); where.appendChild(i); where.appendChild(a); where.appendChild(b); where.appendChild(s); drawRec(c); }
      /* 최근 폴더 고르기: 접힌 한 줄을 누르면 목록이 펼쳐진다. 지금 고른 폴더는 빼고, 맨 아래에 '자동(연-월 폴더)' */
      var recOpen = false;
      function drawRec(c) {
        rec.textContent = "";
        var others = recents().filter(function (x) { return !dest || x.id !== dest.id; });
        if (!others.length) return;
        var h = el("button", "up-rec-h"); h.type = "button"; h.setAttribute("aria-expanded", String(recOpen));
        h.innerHTML = svg("M12 8v4l3 2M12 3a9 9 0 1 0 0 18 9 9 0 0 0 0-18", 18) + "<span>최근 폴더 " + others.length + "곳</span>" + svg(recOpen ? "M6 15l6-6 6 6" : "M6 9l6 6 6-6", 18);
        h.onclick = function () { recOpen = !recOpen; drawRec(c); };
        rec.appendChild(h);
        if (!recOpen) return;
        var L = el("div", "up-rec-l"); L.setAttribute("role", "list");
        others.forEach(function (x) { var b = el("button", "up-rec-i", x.path); b.type = "button"; b.setAttribute("role", "listitem"); b.onclick = function () { dest = { id: x.id, path: x.path }; recOpen = false; drawWhere(c); check(c); }; L.appendChild(b); });
        if (dest) { var au = el("button", "up-rec-i up-rec-auto", c.dest + " / 연-월 폴더 (자동)"); au.type = "button"; au.onclick = function () { dest = null; recOpen = false; drawWhere(c); }; L.appendChild(au); }
        rec.appendChild(L);
      }
      /* 기억해 둔 폴더가 아직 있는지 보고(DB 만 읽음) 경로 이름을 새로 맞춘다. 없어졌으면 목록에서 빼고 자동으로 */
      function check(c) {
        if (!dest || opts.folder) return;
        var id = dest.id;
        fetch("/api/folders/" + id + "/contents?limit=1&show=folders", { credentials: "same-origin" }).then(function (r) { if (!r.ok) throw r.status; return r.json(); }).then(function (r) {
          if (!dest || dest.id !== id) return;
          var bc = T.upCrumbs ? T.upCrumbs(r) : (r.breadcrumbs || []).map(function (x) { return x.name; });
          dest.path = bc.length ? bc.join(" / ") : r.folder.name; remember(dest); drawWhere(c);
        }).catch(function (e) { if (e === 404 || e === 403) { forget(id); if (dest && dest.id === id) dest = null; drawWhere(c); } });
      }
      function draw() {
        list.textContent = ""; var total = 0;
        picked.forEach(function (f, i) {
          total += f.size; var r = el("div", "up-file"), th = el("div", "up-th"), nm = el("div", "up-fn", f.name), sz = el("div", "up-fs", fmt(f.size)), rm = el("button", "up-rm"); rm.innerHTML = svg(UI.x, 18);
          rm.type = "button"; rm.setAttribute("aria-label", "빼기"); rm.onclick = function () { picked.splice(i, 1); draw(); };
          if (f.type.indexOf("image/") === 0 && picked.length <= 300 && !/heic|heif/i.test(f.type + f.name)) { var im = el("img"); im.loading = "lazy"; im.decoding = "async"; var u = URL.createObjectURL(f); urls.push(u); im.src = u; im.onerror = function () { im.remove(); th.innerHTML = kind(f); }; th.appendChild(im); } else th.innerHTML = kind(f);
          var mid = el("div", "up-fm"); mid.appendChild(nm); mid.appendChild(sz); r.appendChild(th); r.appendChild(mid); r.appendChild(rm); list.appendChild(r);
        });
        empty.style.display = picked.length ? "none" : ""; more.style.display = picked.length ? "" : "none"; go.style.display = picked.length ? "" : "none";
        go.textContent = picked.length ? picked.length + "개 올리기 · " + fmt(total) : ""; go.disabled = !picked.length;
        drawGps();
      }
      /* 0.82.5 (사용자 요청): 위치(GPS)가 지워진 사진 경고. 이 기기에서 파일의 EXIF 만 읽는다 (올리기는 막지 않는다).
         안드로이드는 위치 권한이 없는 앱(크롬)에 사진을 건넬 때 GPS 값을 0 으로 덮는다. 한 장씩 차례로 본다. */
      var gpsOf = new WeakMap(), gpsBusy = false;
      function drawGps() {
        var n = picked.filter(function (f) { return gpsOf.get(f) === true; }).length;
        gw.style.display = n ? "" : "none";
        gw.textContent = n ? "위치 정보가 지워진 사진이 " + n + "장 있어요. 휴대폰이 사진을 브라우저에 넘길 때 위치(GPS)를 지웠어요. 위치를 남기려면 PC에서 올려 주세요." : "";
      }
      function scanGps() {
        if (gpsBusy) return;
        var f = picked.filter(function (x) { return !gpsOf.has(x); })[0];
        if (!f) return;
        gpsBusy = true; gpsOf.set(f, null);
        gpsRedacted(f).then(function (r) { gpsOf.set(f, r); gpsBusy = false; if (r) drawGps(); scanGps(); });
      }
      /* 0.62.3: 서버가 받는 확장자(사진·동영상)만 목록에 넣는다. 나머지(.pdf 등)는 빼고 안내한다. 서버도 같은 기준으로 다시 거른다(415). */
      var MEDIA_EXT = /\.(jpe?g|png|gif|webp|heic|heif|avif|bmp|tiff?|dng|mp4|mov|m4v|mkv|avi|webm|3gp)$/i;
      function addFiles(fs) {
        var bad = [];
        Array.prototype.forEach.call(fs, function (f) {
          if (!MEDIA_EXT.test(f.name)) { bad.push(f.name); rejected.push(f); return; }
          if (!picked.some(function (p) { return p.name === f.name && p.size === f.size && p.lastModified === f.lastModified; })) picked.push(f);
        });
        scanGps();
        if (bad.length) toast(bad.length === 1 ? "사진·동영상이 아니라서 제외했어요: " + bad[0] : "사진·동영상이 아닌 파일 " + bad.length + "개는 제외했어요 (" + bad[0] + " 등)");
        draw();
      }
      empty.onclick = more.onclick = function () { inp.click(); };
      /* 0.82.5 (사용자 요청): PC 끌어다 놓기. "사진·동영상 선택" 칸에 놓으면 칸을 강조하고 목록에 넣는다. 이미 고른 파일이 있어 그 칸이 숨었으면 파일 목록이 그 칸 노릇을 한다 */
      function zone() { return picked.length ? list : empty.style.display === "none" ? null : empty; }
      [empty, list].forEach(function (z) {
        z.addEventListener("dragover", function (e) { if (!dragFiles(e) || zone() !== z) return; e.preventDefault(); e.dataTransfer.dropEffect = "copy"; z.classList.add("up-dz-on"); });
        z.addEventListener("dragleave", function (e) { if (!z.contains(e.relatedTarget)) z.classList.remove("up-dz-on"); });
        z.addEventListener("drop", function (e) { z.classList.remove("up-dz-on"); if (!dragFiles(e) || zone() !== z) return; e.preventDefault(); addFiles(e.dataTransfer.files); });
      });
      inp.onchange = function () { addFiles(inp.files); inp.value = ""; };
      /* 0.88.9 (앱 enqueueUpload 와 같게): 설정 대신 올릴 때 묻는다. 먼저 올릴 위치에 같은 이름·크기가 있는지 보고 건너뛸지 묻고,
         이어서 모션 포토가 있으면 라이브 포토로 바꿀지 묻는다. 묻는 중에 취소하면 아무것도 담지 않고 이 화면에 남는다. */
      var busy = false;
      go.onclick = function () {
        if (!picked.length || busy) return;
        var all = picked.slice(), d = dest, label = go.textContent;
        busy = true; go.disabled = true; go.textContent = "확인하는 중…";
        function done() { busy = false; go.disabled = false; go.textContent = label; }
        function enqueue(list, live) {
          done(); remember(d); add(list, d, live, rejected); picked = []; rejected = []; S.close();
        }
        function askLive(list) {
          if (!list.length) { enqueue(list, false); return; }
          limit(list, 2, hasMotion).then(function (mo) {
            var n = mo.filter(Boolean).length;
            if (!n) { enqueue(list, false); return; }
            done();
            T.choose("모션 포토 " + n + "장이 있어요", "아이폰 라이브 포토 형식으로 변환해서 올릴까요? 아이폰 유저가 라이브 포토로 다운받을 수 있게 돼요.", [["변환하기", function () { enqueue(list, true); }]], ["변환하지 않기", function () { enqueue(list, false); }]);
          });
        }
        limit(all, 4, function (f) { return existsAt(f, d); }).then(function (has) {
          var dup = all.filter(function (f, i) { return has[i]; });
          if (!dup.length) { askLive(all); return; }
          done();
          T.choose("이미 있는 사진 " + dup.length + "장", "올리려는 " + all.length + "장 중 " + dup.length + "장은 올릴 위치에 같은 이름과 크기의 파일이 있어요. 그래도 올리면 이름 뒤에 (1) 을 붙여 따로 저장해요.", [
            [dup.length === all.length ? "모두 건너뛰기" : "이미 있는 것은 건너뛰기", function () {
              toast("이미 있는 " + dup.length + "장은 건너뛰었어요"); busy = true; go.disabled = true;
              askLive(all.filter(function (f, i) { return !has[i]; }));
            }],
            ["그래도 모두 올리기", function () { busy = true; go.disabled = true; askLive(all); }],
          ]);
        });
      };
      draw();
      T.config().then(function (c) {
        if (!c.enabled) { info.textContent = "올리기가 꺼져 있어요. 관리자가 .env 에 UPLOAD_ENABLED=1 을 넣어야 해요."; empty.style.display = "none"; return; }
        info.textContent = "내 NAS 계정 권한으로 올라가요. 같은 이름이 있으면 (1) 을 붙여요.";
        drawWhere(c); check(c); where.onclick = function () { T.pickFolder(dest && dest.id, function (d) { dest = { id: d.id, path: d.path }; drawWhere(c); if (d.recent) check(c); }, { recents: opts.folder ? [] : recents() }); };
        if (opts.folder) fetch("/api/folders/" + opts.folder + "/contents?limit=1&show=folders", { credentials: "same-origin" }).then(function (r) { return r.json(); }).then(function (r) { var bc = T.upCrumbs ? T.upCrumbs(r) : (r.breadcrumbs || []).map(function (x) { return x.name; }); dest.path = bc.length ? bc.join(" / ") : r.folder.name; drawWhere(c); }).catch(function () {});
        if (opts.files && opts.files.length) addFiles(opts.files);
      }).catch(function () { info.textContent = "설정을 불러오지 못했어요."; });
    };
    /* 0.86.3: 알림은 스낵바 하나로 */
    function toast(t) { notice(t); }

    /* ---- 업로드 요청 링크 (0.62.4): 로그인 없는 외부인이 지정한 앨범에 올리게 하는 주소 ---- */
    function jfetch(url, method, body) {
      var o = { method: method || "GET", credentials: "same-origin", headers: {} };
      if (method && method !== "GET") { o.headers["X-CSRF-Token"] = csrfToken || ""; }
      if (body) { o.headers["Content-Type"] = "application/json"; o.body = JSON.stringify(body); }
      return fetch(url, o).then(function (r) { return r.text().then(function (t) { var j = null; try { j = JSON.parse(t); } catch (e) {} if (!r.ok) { var er = new Error("HTTP " + r.status); er.status = r.status; er.body = j; throw er; } return j; }); });
    }
    function ymd(t) { var d = new Date(t); return d.getFullYear() + "." + (d.getMonth() + 1) + "." + d.getDate(); }
    var ST = { active: "사용 중", expired: "만료", revoked: "폐기" };
    var lkCaps = { file_mb: 2048, total_mb: 20480 };
    var UNLIM = 1125899906842624 / 2; /* 서버가 "무제한"으로 저장하는 값(1 PB)의 절반 이상이면 무제한으로 본다 */
    function lim(n) { return n >= UNLIM ? "무제한" : fmt(n); }
    /* 목록을 host 에 그린다 (업로드 요청 링크 화면과 프로필 > 내 공유 링크가 함께 쓴다). onCount(n) 은 개수가 정해질 때 불린다. */
    T.uploadLinkList = function (host, onCount) {
      function empty(txt) { host.textContent = ""; host.appendChild(el("p", "ft-note", txt)); }
      function draw(links) {
        if (onCount) onCount(links.length);
        if (!links.length) { empty("만든 업로드 요청 링크가 없어요"); return; }
        host.textContent = "";
        links.forEach(function (l) {
          var row = el("div", "up-lk"), top = el("div", "up-lk-t"), nm = el("b", "", l.title || l.folder || l.album), chip = el("span", "up-lk-s up-lk-" + l.status, ST[l.status] || l.status), meta = el("div", "up-lk-m"), use = el("div", "up-lk-m"), acts = el("div", "up-lk-a"), hist = el("div", "up-lk-h");
          top.appendChild(nm); top.appendChild(chip);
          meta.textContent = (l.folder ? "폴더 " + l.folder : "") + (l.album ? (l.folder ? " · " : "") + "앨범 " + l.album : "") + " · 만료 " + ymd(l.expires_at) + " · 만든 날 " + ymd(l.created_at) + (l.has_password ? " · 비밀번호" : "");
          use.textContent = "올라온 파일 " + l.files + "개 · " + fmt(l.bytes) + " / " + lim(l.max_total_bytes) + (l.max_files ? " · 최대 " + l.max_files + "개" : "") + " · 파일당 " + lim(l.max_file_bytes) + (l.max_rate_kbps ? " · 속도 " + fmt(l.max_rate_kbps * 1024) + "/초" : "");
          var hb = el("button", "up-lk-b", "업로드 현황"), db = el("button", "up-lk-b up-lk-d", l.status === "active" ? "링크 폐기" : "삭제");
          hb.type = "button"; db.type = "button";
          hb.onclick = function () {
            if (hist.textContent) { hist.textContent = ""; return; }
            hist.textContent = "불러오는 중…";
            jfetch("/api/upload-links/" + l.id + "/files").then(function (r) {
              hist.textContent = ""; if (!r.files.length) { hist.textContent = "아직 올라온 파일이 없어요"; return; }
              r.files.forEach(function (f) { hist.appendChild(el("div", "up-lk-hr" + (f.status === "ok" ? "" : " up-lk-bad"), ymd(f.at) + " · " + f.name + " · " + fmt(f.size) + " · " + (f.status === "ok" ? "성공" : "실패" + (f.reason === "not_media" ? "(사진·동영상 아님)" : "")))); });
            }).catch(function () { hist.textContent = "불러오지 못했어요"; });
          };
          db.onclick = function () {
            var go = function () { jfetch("/api/upload-links/" + l.id + (l.status === "active" ? "" : "?purge=1"), "DELETE").then(refresh, function () { toast("처리하지 못했어요"); }); };
            if (l.status === "active") { if (T.sure) T.sure("링크를 폐기할까요?", "이 주소로는 더 올릴 수 없어요. 이미 올라온 파일은 그대로예요.", "폐기", go); else go(); } else go();
          };
          acts.appendChild(hb); acts.appendChild(db);
          row.appendChild(top); row.appendChild(meta); row.appendChild(use); row.appendChild(acts); row.appendChild(hist); host.appendChild(row);
        });
      }
      function refresh() { return jfetch("/api/upload-links").then(function (r) { lkCaps = r.caps || lkCaps; draw(r.links); }, function () { empty("불러오지 못했어요"); }); }
      var api = { refresh: refresh }; host.__upRefresh = refresh;
      refresh();
      return api;
    };
    /* 0.72.9: 내 공유 링크 표에서 쓰는 도우미 — 목록, 올라온 파일 현황, 완전히 지우기 */
    T.uploadLinkFetch = function () { return jfetch("/api/upload-links").then(function (r) { return r.links || []; }); };
    T.uploadLinkPurge = function (l) {
      var first = l.status === "active" ? jfetch("/api/upload-links/" + l.id, "DELETE") : Promise.resolve();
      return first.then(function () { return jfetch("/api/upload-links/" + l.id + "?purge=1", "DELETE"); });
    };
    T.uploadLinkNew = function (done) {
      jfetch("/api/upload-links").then(function (r) { lkCaps = r.caps || lkCaps; }, function () {}).then(function () { newLink(lkCaps, done || function () {}); });
    };
    /* 업로드 요청 링크 만들기·고치기 (0.87.7, 앱 UploadLinkScreen 과 같게): 폴더·앨범 고르기 단추, 링크 이름, 만료일 칩, 비밀번호 스위치,
       용량·개수 입력칸, 속도 칩. init 이 있으면 고치기 (폴더·앨범은 바꿀 수 없다) */
    var KEEP = -1, RATES = [["제한 없음", null], ["1 MB/초", 1024], ["5 MB/초", 5120], ["20 MB/초", 20480]];
    function linkScreen(caps, init, done) {
      var edit = !!init, S = screen(edit ? "업로드 링크" : "새 업로드 링크", "up-linknew pt-ul"), body = S.body, go = el("button", "up-go", edit ? "저장" : "링크 만들기"), dest = null, album = "";
      var days = edit ? KEEP : 7, usePw = edit && !!init.has_password, rate = edit && init.max_rate_kbps ? init.max_rate_kbps : null, revoked = edit && init.status === "revoked";
      go.type = "button";
      var f = el("div", "pt-ul-f"); body.appendChild(f);
      if (revoked) f.appendChild(el("p", "pt-tx pt-err", "폐기된 링크예요. 내용은 볼 수만 있어요."));
      if (edit) f.appendChild(el("p", "pt-tx", "올릴 폴더: " + (init.folder || "") + (init.album ? " · 앨범 " + init.album : "")));
      else {
        var fb = el("button", "pt-ob", "올릴 폴더 고르기 (필수)"); fb.type = "button";
        fb.onclick = function () { T.pickFolder(dest && dest.id, function (d) { dest = d; fb.textContent = "올릴 폴더: " + d.path; }); };
        var aw = el("div", "pt-ul-sel"), ab = el("button", "pt-ob", "앨범에도 넣기: 넣지 않음"), as = el("select"); ab.type = "button"; ab.tabIndex = -1; as.setAttribute("aria-label", "앨범에도 넣기");
        as.onchange = function () { album = as.value; ab.textContent = "앨범에도 넣기: " + (album ? as.options[as.selectedIndex].text : "넣지 않음"); };
        jfetch("/api/albums").then(function (r) {
          var o1 = el("option", "", "넣지 않음"); o1.value = ""; as.appendChild(o1);
          (r.albums || []).filter(function (a) { return a.role !== "viewer"; }).forEach(function (a) { var o = el("option", "", a.name); o.value = a.id; as.appendChild(o); });
        }).catch(function () {});
        aw.appendChild(ab); aw.appendChild(as); f.appendChild(fb); f.appendChild(aw);
      }
      var ft = T.ptField("링크 이름 (선택)"); ft.input.maxLength = 80; ft.input.value = edit ? (init.title || "") : ""; f.appendChild(ft.node);
      f.appendChild(el("p", "pt-tx", "만료일" + (edit ? " · 지금 " + T.ptUntil(init) : "")));
      f.appendChild(T.ptPills((edit ? [["그대로", KEEP]] : []).concat([["1일", 1], ["7일", 7], ["30일", 30], ["90일", 90]]), days, function (v) { days = v; }));
      var pf = T.ptField(edit && init.has_password ? "새 비밀번호 (비워 두면 그대로)" : "비밀번호 (6자 이상)", "password"); pf.input.maxLength = 64; pf.node.hidden = !usePw;
      f.appendChild(T.ptSwRow("비밀번호", usePw, function (v) { usePw = v; pf.node.hidden = !v; if (v) pf.input.focus(); })); f.appendChild(pf.node);
      function gb(n) { return !n || n >= UNLIM ? "" : String(Math.round(n / 1073741824 * 1000) / 1000); }
      var fFile = T.ptField("파일당 최대 용량 GB (비우면 무제한)"), fTot = T.ptField("전체 용량 GB (비우면 무제한)"), fMax = T.ptField("최대 파일 개수 (비우면 제한 없음)");
      [fFile, fTot, fMax].forEach(function (x) { x.input.inputMode = "decimal"; f.appendChild(x.node); });
      fMax.input.inputMode = "numeric"; fMax.input.maxLength = 6; fMax.input.oninput = function () { fMax.input.value = fMax.input.value.replace(/\D/g, ""); };
      if (edit) { fFile.input.value = gb(init.max_file_bytes); fTot.input.value = gb(init.max_total_bytes); if (init.max_files) fMax.input.value = init.max_files; }
      f.appendChild(el("p", "pt-tx", "업로드 속도 상한"));
      var rates = RATES.slice(); if (rate != null && !rates.some(function (r) { return r[1] === rate; })) rates.push([fmt(rate * 1024) + "/초", rate]);
      f.appendChild(T.ptPills(rates, rate, function (v) { rate = v; }));
      f.appendChild(el("p", "pt-tx sub", "받는 사람은 로그인 없이 이 폴더에 사진·동영상만 올릴 수 있고, 기존 사진은 볼 수 없어요."));
      if (edit) {
        f.appendChild(el("p", "pt-tx", "업로드 현황 · 파일 " + (init.files || 0) + "개 · " + fmt(init.bytes || 0)));
        var hist = el("div", "pt-ul-h", "불러오는 중…"); f.appendChild(hist);
        jfetch("/api/upload-links/" + init.id + "/files").then(function (r) {
          hist.textContent = ""; if (!r.files.length) { hist.textContent = "아직 올라온 파일이 없어요"; return; }
          r.files.forEach(function (x) { hist.appendChild(el("div", x.status === "ok" ? "" : "pt-err", ymd(x.at) + " · " + x.name + " · " + fmt(x.size) + " · " + (x.status === "ok" ? "성공" : "실패"))); });
        }).catch(function () { hist.textContent = "불러오지 못했어요"; });
      }
      if (!revoked) S.foot.appendChild(go);
      go.onclick = function () {
        var pw = pf.input.value.trim();
        if (!edit && !dest) { toast("올릴 폴더를 골라 주세요"); return; }
        if (usePw && (pw ? pw.length < 6 : !(edit && init.has_password))) { toast("비밀번호는 6자 이상이에요"); pf.input.focus(); return; }
        function mb(i) { var v = parseFloat(i.value); return i.value.trim() === "" || !isFinite(v) ? null : Math.round(v * 1024); }
        var b = { title: ft.input.value.trim(), max_file_mb: mb(fFile.input), max_total_mb: mb(fTot.input) }, mx = fMax.input.value ? +fMax.input.value : null;
        if ((fFile.input.value.trim() && !(b.max_file_mb >= 1)) || (fTot.input.value.trim() && !(b.max_total_mb >= 1))) { toast("용량은 0.001 GB 이상의 숫자로 입력해 주세요"); return; }
        if (b.max_file_mb !== null && b.max_total_mb !== null && b.max_file_mb > b.max_total_mb) { toast("파일당 용량이 전체 용량보다 클 수 없어요"); return; }
        if (b.max_file_mb === null && b.max_total_mb !== null) { toast("전체 용량을 정하면 파일당 용량도 그 안에서 입력해 주세요"); return; }
        if (days !== KEEP) b.days = days;
        if (edit) {
          b.max_rate_kbps = rate; b.max_files = mx;
          if (usePw) { if (pw) b.password = pw; } else if (init.has_password) b.password = null;
          go.disabled = true; go.textContent = "저장하는 중…";
          jfetch("/api/upload-links/" + init.id, "PATCH", b).then(function () { toast("저장했어요"); S.close(); done(); }, function () { go.disabled = false; go.textContent = "저장"; toast("저장하지 못했어요"); });
          return;
        }
        b.folder_id = dest.id;
        if (album) b.album_id = +album; if (rate != null) b.max_rate_kbps = rate; if (mx != null) b.max_files = mx; if (usePw) b.password = pw;
        go.disabled = true; go.textContent = "저장하는 중…";
        jfetch("/api/upload-links", "POST", b).then(function (r) {
          var url = location.origin + r.path; body.textContent = ""; S.foot.textContent = "";
          var m = el("div", "pt-ul-f"); body.appendChild(m);
          m.appendChild(el("p", "pt-tx", "링크를 만들었어요. 복사해서 전해 주세요.")); m.appendChild(el("p", "pt-tx pt-url", url));
          var bs = el("div", "pt-ul-bs"), cp = el("button", "up-go", "복사"); cp.type = "button";
          cp.onclick = function () { (navigator.clipboard && navigator.clipboard.writeText ? navigator.clipboard.writeText(url) : Promise.reject()).then(function () { toast("복사했어요"); }, function () { toast("길게 눌러 복사해 주세요"); }); };
          bs.appendChild(cp);
          if (navigator.share) { var sb = el("button", "pt-ob", "보내기"); sb.type = "button"; sb.onclick = function () { navigator.share({ url: url, title: b.title || "사진 올리기" }).catch(function () {}); }; bs.appendChild(sb); }
          m.appendChild(bs);
          done();
        }, function (e) { go.disabled = false; go.textContent = "링크 만들기"; toast(e.status === 422 ? "설정을 확인해 주세요" : e.status === 404 ? "이 폴더나 앨범에는 만들 수 없어요" : "저장하지 못했어요"); });
      };
    }
    function newLink(caps, done) { linkScreen(caps, null, done); }
    T.uploadLinkEdit = function (l, done) {
      jfetch("/api/upload-links").then(function (r) { lkCaps = r.caps || lkCaps; }, function () {}).then(function () { linkScreen(lkCaps, l, done || function () {}); });
    };

    /* ---- 업로드 대기열 ---- */
    T.uploadQueue = function () {
      if (D.querySelector(".up-queue")) return;
      var S = screen("업로드", "up-queue"), cnt = el("span", "up-cnt"), sub = el("div", "up-sub"), subT = el("span", "up-sub-t", "업로드 대기열"), sum = el("div", "up-sum"), list = el("div", "up-files");
      var clr = el("button", "up-clr"), add2 = el("button", "up-go", "업로드"), req = el("button", "up-more up-req", "업로드 요청 링크 만들기");
      clr.type = "button"; add2.type = "button"; req.type = "button";
      clr.innerHTML = '<svg viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M4 7h16M9 7V4h6v3M6 7l1 13h10l1-13M10 11v6M14 11v6"/></svg><span>완료 항목 지우기</span>';
      /* 0.81.0: 항목 수는 대기열 제목 옆에. (우상단 새 폴더 단추는 사용자 요청으로 뺐다. 새 폴더는 올릴 폴더 고르기 창에서 만든다) */
      subT.appendChild(cnt);
      sub.appendChild(subT); sub.appendChild(clr); S.body.appendChild(sub); S.body.appendChild(sum); S.body.appendChild(list); S.foot.appendChild(add2); S.foot.appendChild(req);
      clr.onclick = function () { jobs = jobs.filter(function (j) { return j.state === "wait" || j.state === "run" || j.state === "fail"; }); draw(); emit(); };
      /* 0.62.0: 하단 "업로드" 는 사진 올리기 화면을 연다. 올릴 곳은 지금 보던 폴더. */
      add2.onclick = function () { var tab = (D.querySelector(".gx-hpill") || {}).dataset, st = fxMem.stack; T.upload({ folder: tab && tab.tab === "folder" && st && st.length ? st[st.length - 1] : null }); };
      req.onclick = function () { T.uploadLinkNew(); };
      /* 0.83.0: 실패·건너뛴 파일만 모아 보기, 실패한 것 한꺼번에 다시 올리기 */
      var onlyBad = false, tools = el("div", "up-tools"), bad = el("button", "up-clr"), again = el("button", "up-clr", "실패 모두 다시 시도");
      bad.type = "button"; again.type = "button"; tools.appendChild(bad); tools.appendChild(again); S.body.insertBefore(tools, list);
      bad.onclick = function () { onlyBad = !onlyBad; draw(); };
      again.onclick = function () { jobs.forEach(function (j) { if (j.state === "fail") { j.state = "wait"; j.tries = 0; j.err = ""; j.retryAt = 0; } }); pump(); };
      var rows = {};
      function draw() {
        var tot = 0, got = 0, sp = 0, nrun = 0, nwait = 0, ndone = 0, nfail = 0, nskip = 0;
        jobs.forEach(function (j) { if (j.state === "skip") { nskip++; return; } tot += j.file.size; got += j.state === "done" ? j.file.size : Math.min(j.loaded, j.file.size); if (j.state === "run") { sp += j.speed || 0; nrun++; } if (j.state === "wait") nwait++; if (j.state === "done") ndone++; if (j.state === "fail") nfail++; });
        cnt.textContent = jobs.length + "개 항목"; clr.disabled = !ndone && !nskip;
        if (!nfail && !nskip) onlyBad = false;
        tools.style.display = nfail || nskip ? "" : "none"; again.style.display = nfail ? "" : "none";
        bad.textContent = onlyBad ? "전체 보기" : "실패·건너뜀만 보기 (" + (nfail + nskip) + ")"; bad.setAttribute("aria-pressed", String(onlyBad));
        if (!jobs.length) { sum.textContent = ""; list.textContent = ""; var em = el("div", "gx-empty"); em.innerHTML = '<svg viewBox="0 0 24 24" width="72" height="72" fill="none" stroke="currentColor" stroke-width="1.2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M3 14l3-8h12l3 8v5a1 1 0 0 1-1 1H4a1 1 0 0 1-1-1v-5z M3 14h5l1 2h6l1-2h5"/></svg>'; em.appendChild(el("p", "", "올리는 파일이 없어요")); list.appendChild(em); rows = {}; return; }
        var oe = list.querySelector(".gx-empty"); if (oe) oe.remove();
        var pct = tot ? Math.round(got * 100 / tot) : 0, eta = sp > 0 ? (tot - got) / sp : NaN;
        sum.textContent = "";
        var a = el("div", "up-sum-t", (nrun + nwait ? "업로드 중 " : "") + ndone + " / " + (jobs.length - nskip) + "개 완료" + (nfail ? " · 실패 " + nfail : "") + (nskip ? " · 건너뜀 " + nskip : "")), bar = el("div", "up-bar"), fill = el("i"); fill.style.width = pct + "%"; bar.appendChild(fill);
        var b = el("div", "up-sum-s", fmt(got) + " / " + fmt(tot) + " · " + pct + "%" + (sp ? " · " + fmt(sp) + "/초" : "") + (eta ? " · 약 " + dur(eta) + " 남음" : ""));
        sum.appendChild(a); sum.appendChild(bar); sum.appendChild(b);
        var seen = {};
        jobs.forEach(function (j) {
          seen[j.id] = 1; var r = rows[j.id];
          if (!r) {
            var row = el("div", "up-file"), th = el("div", "up-th"), mid = el("div", "up-fm"), nm = el("div", "up-fn", j.file.name), st = el("div", "up-fs"), bar2 = el("div", "up-bar up-bar-s"), f2 = el("i"), act = el("button", "up-rm");
            th.innerHTML = kind(j.file); act.type = "button"; bar2.appendChild(f2); mid.appendChild(nm); mid.appendChild(st); mid.appendChild(bar2); row.appendChild(th); row.appendChild(mid); row.appendChild(act);
            act.onclick = function () { if (j.state === "run") { if (j.xhr) j.xhr.abort(); else j.state = "cancel"; } else if (j.state === "wait") { j.state = "cancel"; } else if (j.state === "fail") { j.state = "wait"; j.tries = 0; j.err = ""; pump(); } else jobs = jobs.filter(function (q) { return q !== j; }); emit(); draw(); };
            list.insertBefore(row, list.firstChild); r = rows[j.id] = { row: row, st: st, f: f2, act: act };
          }
          var p = j.state === "done" ? 1 : j.total ? j.loaded / j.total : 0, txt;
          if (j.state === "run") txt = fmt(j.file.size) + " · " + Math.round(p * 100) + "%" + (j.speed ? " · " + fmt(j.speed) + "/초" : ""); else if (j.state === "wait") txt = fmt(j.file.size) + " · 대기" + (j.err ? " · " + j.err : ""); else if (j.state === "done") txt = fmt(j.file.size) + (j.saved ? " · 완료 · 라이브 포토로 저장" : " · 완료"); else if (j.state === "cancel") txt = fmt(j.file.size) + " · 취소됨"; else txt = fmt(j.file.size) + " · " + j.err;
          if (j.state === "skip") txt = fmt(j.file.size) + " · 건너뜀 · " + j.err;
          r.row.style.display = onlyBad && j.state !== "fail" && j.state !== "skip" ? "none" : "";
          r.st.textContent = txt; r.f.style.width = Math.round(p * 100) + "%"; r.row.className = "up-file up-" + j.state;
          r.act.textContent = j.state === "run" || j.state === "wait" ? "취소" : j.state === "fail" ? "재시도" : "지우기"; r.act.setAttribute("aria-label", r.act.textContent);
        });
        Object.keys(rows).forEach(function (k) { if (!seen[k]) { rows[k].row.remove(); delete rows[k]; } });
      }
      listeners.push(draw); S.onClose(function () { listeners = listeners.filter(function (f) { return f !== draw; }); });
      draw();
    };

    /* ---- 올리는 동안 머리의 만들기(+) 단추 둘레 진행 링 (0.88.11, 앱 UploadBadge 와 같게) ----
       전체 진행(바이트)만큼 차고, 다 올리면 가득 찬 링에 체크가 300ms 팝으로 나왔다가 800ms 뒤 + 로 돌아온다 (실패가 남으면 체크 없음).
       단추를 누르면 늘 만들기 시트가 열리고, 올리는 중이면 그 "업로드" 줄에 남은 개수가 붙는다. 끝나면 결과를 스낵바로 알린다 */
    T.upLive = function () { return live().length; };
    var ringSeen = {}, ringBusy = false, ringDone = 0;
    function ringBtn() { return D.querySelector(".gx-upb"); }
    function ringSvg(b) {
      var g = b.querySelector(".up-ring");
      if (!g) {
        g = D.createElementNS("http://www.w3.org/2000/svg", "svg"); g.setAttribute("class", "up-ring"); g.setAttribute("viewBox", "0 0 30 30"); g.setAttribute("aria-hidden", "true");
        g.innerHTML = '<circle class="up-ring-t" cx="15" cy="15" r="13.75"/><circle class="up-ring-p" cx="15" cy="15" r="13.75" pathLength="100"/><path class="up-ring-c" d="M9.5 15.2l3.6 3.6 7.4-7.6"/>';
        b.appendChild(g);
      }
      return g;
    }
    function ringEnd() {
      var ok = 0, failed = 0;
      Object.keys(ringSeen).forEach(function (k) { var j = jobs.find(function (q) { return q.id === +k; }); if (!j) return; if (j.state === "done") ok++; else if (j.state === "fail") failed++; });
      ringSeen = {};
      if (failed && ok) notice((ok + failed) + "장 중 " + ok + "장을 올렸어요 · 실패 " + failed + "장은 올리기 화면에서 다시 시도할 수 있어요", true);
      else if (failed) notice(failed + "장을 올리지 못했어요 · 올리기 화면에서 다시 시도할 수 있어요", true);
      else if (ok) notice(ok + "장을 올렸어요");
      return !jobs.some(function (j) { return j.state === "fail"; });
    }
    function ring() {
      var L = live(), b = ringBtn();
      if (L.length) {
        ringBusy = true; clearTimeout(ringDone); ringDone = 0;
        L.forEach(function (j) { ringSeen[j.id] = 1; });
        if (!b) return;
        var tot = 0, got = 0; jobs.forEach(function (j) { if (j.state === "cancel" || j.state === "skip") return; tot += j.file.size; got += j.state === "done" ? j.file.size : Math.min(j.loaded, j.file.size); });
        var g = ringSvg(b); b.classList.add("up-ring-on"); b.classList.remove("up-ring-done");
        g.querySelector(".up-ring-p").style.strokeDasharray = (tot ? got * 100 / tot : 0) + " 100";
        return;
      }
      if (ringBusy) {
        ringBusy = false;
        var clean = ringEnd();
        if (b && clean) {
          ringSvg(b).querySelector(".up-ring-p").style.strokeDasharray = "100 0";
          b.classList.add("up-ring-on", "up-ring-done");
          ringDone = setTimeout(function () { ringDone = 0; var x = ringBtn(); if (x) x.classList.remove("up-ring-on", "up-ring-done"); }, 1100);
          return;
        }
      }
      if (b && !ringDone) b.classList.remove("up-ring-on", "up-ring-done");
    }

    /* ---- 프로필 메뉴의 '업로드' ---- */
    function menuEntry() {
      D.querySelectorAll(".gx-menu").forEach(function (m) {
        if (m.querySelector("[data-up-queue]")) return;
        var items = m.querySelectorAll(".gx-menu-item"), ref = items[items.length - 1] || null;
        var b = el("button", "gx-menu-item up-menu-i"); b.type = "button"; b.setAttribute("role", "menuitem"); b.setAttribute("data-up-queue", "1");
        var ic = ref && ref.querySelector("svg"); b.innerHTML = '<svg viewBox="0 0 24 24" width="20" height="20" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M12 16V4M7 9l5-5 5 5M4 20h16"/></svg><span>업로드</span><em class="up-menu-n"></em>';
        if (ic) { b.firstChild.setAttribute("class", ic.getAttribute("class") || ""); b.firstChild.setAttribute("width", ic.getAttribute("width") || "20"); b.firstChild.setAttribute("height", ic.getAttribute("height") || "20"); }
        var n = live().length; b.lastChild.textContent = n ? n + "개 진행 중" : "";
        /* 0.62.0: 항상 업로드 화면(대기열)을 연다. 올리기·올리기 요청은 그 화면 아래 단추. */
        b.onclick = function (e) { e.stopPropagation(); T.uploadQueue(); };
        m.appendChild(b);
      });
    }
    new MutationObserver(function () { menuEntry(); if (ringBusy) ring(); }).observe(D.documentElement, { childList: true, subtree: true }); menuEntry();
  }
}

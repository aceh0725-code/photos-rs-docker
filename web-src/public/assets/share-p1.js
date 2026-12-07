/* 링크 공유 화면(받는 사람용). 로그인·앱 번들 없이 /api/s/<토큰> 만 쓴다. 모양과 동작은 앱(PWA)과 맞춘다. */
(function () {
  "use strict";
  var D = document, token = (location.pathname.split("/")[2] || "").replace(/[^0-9A-Za-z]/g, "");
  var base = "/api/s/" + token, items = [], next = null, dl = false, total = null, cur = -1, loading = false;
  var selOn = false, picked = {}, tiles = [], infoOpen = false, infoCache = {};
  function $(id) { return D.getElementById(id); }
  function msg(t) { $("m").textContent = t || ""; }
  function fail() { $("t").textContent = "열 수 없는 링크예요"; $("n").textContent = ""; $("dla").hidden = true; $("sm").hidden = true; msg("링크가 만료됐거나 없어졌어요. 보낸 사람에게 새 링크를 요청해 주세요."); $("more").hidden = true; }
  function fmt(s) { if (s == null) return ""; s = Math.round(s); var m = Math.floor(s / 60), r = s % 60; return m + ":" + (r < 10 ? "0" : "") + r; }
  var tt = 0;
  function toast(t) { var e = $("tt"); e.textContent = t; e.classList.add("on"); clearTimeout(tt); tt = setTimeout(function () { e.classList.remove("on"); }, 2600); }

  /* ---------- 뒤로 가기: 앱의 레이어처럼 위에 열린 것(정보 시트 → 크게 보기 → 선택)부터 하나씩 닫는다 ---------- */
  var layers = [], skipPop = 0;
  function pushLayer(fn) { layers.push(fn); try { history.pushState({ sh: layers.length }, ""); } catch (e) {} return fn; }
  function dropLayer(fn) {   // 화면 안에서 닫을 때: 그 레이어와 그 위 레이어를 걷어 내고 history 를 그만큼 되돌린다 (popstate 는 한 번 건너뛴다)
    var i = layers.indexOf(fn); if (i < 0) return;
    var above = layers.splice(i); above.slice(1).reverse().forEach(function (f) { f(); });
    skipPop++; try { history.go(-above.length); } catch (e) { skipPop--; }
  }
  addEventListener("popstate", function () { if (skipPop > 0) { skipPop--; return; } var fn = layers.pop(); if (fn) fn(); });

  /* ---------- 사진 불러오기: 블러(미리 들어 있는 작은 그림) → 작은 썸네일 → 큰 썸네일 순서로 ---------- */
  var queue = [], active = 0, MAX = 4, paused = false;   // 브라우저의 동시 연결(6개) 중 일부는 크게 보기·정보가 쓸 수 있게 남겨 둔다
  function pump() {
    while (!paused && active < MAX && queue.length) { var job = queue.shift(); active++; job(); }
  }
  function loadImg(src, ok, bad) {
    var i = new Image(), tries = 0;
    i.onload = function () { ok(i.src); };
    i.onerror = function () { if (tries++ < 8) setTimeout(function () { i.src = src + (src.indexOf("?") < 0 ? "?" : "&") + "r=" + tries; }, 500 + tries * 500); else if (bad) bad(); };
    i.src = src;
  }
  function fillTile(b, it) {
    var img = b.querySelector("img"), px = b.clientWidth * (window.devicePixelRatio || 1);
    function show(url) { img.src = url; img.classList.add("in"); }
    queue.push(function () {
      loadImg(base + "/thumb/" + it.id + "?size=160", function (u) {
        show(u); active--;
        if (px > 170) queue.push(function () { loadImg(base + "/thumb/" + it.id + "?size=480", function (u2) { show(u2); active--; pump(); }, function () { active--; pump(); }); });
        pump();
      }, function () { active--; pump(); });
    });
    pump();
  }
  var io = "IntersectionObserver" in window ? new IntersectionObserver(function (es) {
    es.forEach(function (e) { if (e.isIntersecting) { io.unobserve(e.target); fillTile(e.target, items[+e.target.dataset.k]); } });
  }, { rootMargin: "900px 0px" }) : null;

  /* ---------- 날짜별 구역 (앱 타임라인처럼) ---------- */
  var secKey = null, secRow = null, secCount = null, secN = 0, DOW = ["일", "월", "화", "수", "목", "금", "토"];
  function dayOf(it) {
    if (!it.taken_at) return { key: "none", label: "날짜 없음" };
    var d = new Date(it.taken_at); if (isNaN(d)) return { key: "none", label: "날짜 없음" };
    return { key: d.getFullYear() + "-" + d.getMonth() + "-" + d.getDate(), label: d.getFullYear() + "년 " + (d.getMonth() + 1) + "월 " + d.getDate() + "일 " + DOW[d.getDay()] + "요일" };
  }
  function newSection(day) {
    var g = $("g"), head = mk("div", "gx-sec"), t = mk("h2", "gx-sec-t", day.label), c = mk("button", "gx-sec-c", "0");
    c.type = "button"; c.setAttribute("aria-label", day.label + " 전체 선택");
    head.appendChild(t); head.appendChild(c); secRow = mk("div", "sh-row"); g.appendChild(head); g.appendChild(secRow);
    secKey = day.key; secCount = c; secN = 0; c.dataset.sec = day.key + "#" + g.children.length;
    var row = secRow; c.onclick = function () { if (!dl) return; var ks = []; Array.prototype.forEach.call(row.children, function (b) { ks.push(+b.dataset.k); });
      var all = ks.every(function (k) { return picked[items[k].id]; });
      if (!selOn) selMode(true); ks.forEach(function (k) { if (all) delete picked[items[k].id]; else picked[items[k].id] = 1; }); paintSel(); if (!ids().length) selMode(false); };
  }
  function addTiles(from) {
    for (var k = from; k < items.length; k++) (function (k) {
      var it = items[k], day = dayOf(it);
      if (day.key !== secKey || !secRow) newSection(day);
      var b = D.createElement("button"); b.type = "button"; b.className = "sh-tile"; b.dataset.k = k;
      b.setAttribute("aria-label", (it.type === "video" ? "동영상 " : "사진 ") + (k + 1));
      if (it.placeholder) b.style.backgroundImage = "url(" + it.placeholder + ")";
      var im = D.createElement("img"); im.alt = ""; im.decoding = "async"; im.draggable = false; b.appendChild(im);
      if (it.type === "video") { var d = D.createElement("i"); d.className = "gx-badge"; d.textContent = "▶ " + fmt(it.duration); b.appendChild(d); }
      else if (it.live) { var lv = D.createElement("i"); lv.className = "gx-badge"; lv.textContent = "◎ LIVE"; b.appendChild(lv); }
      secRow.appendChild(b); tiles[k] = b; secN++; secCount.textContent = secN.toLocaleString("ko-KR");
      if (io) io.observe(b); else fillTile(b, it);
    })(k);
  }
  var loadAllCb = null;
  function load() {
    if (loading) return; loading = true;
    fetch(base + (next ? "?cursor=" + encodeURIComponent(next) : ""), { credentials: "same-origin" }).then(function (r) {
      if (r.status === 401) { var e = new Error("locked"); e.locked = true; throw e; }
      if (!r.ok) throw new Error(r.status); return r.json();
    }).then(function (j) {
      var from = items.length; items = items.concat(j.items); next = j.next_cursor; dl = j.allow_download; if (j.total != null) total = j.total;
      D.body.classList.toggle("sh-ro", !dl);
      D.title = j.title; $("t").textContent = j.title; $("n").textContent = (total != null ? total : items.length).toLocaleString("ko-KR") + "장";
      $("dla").hidden = !dl || !items.length; $("sm").hidden = !dl || !items.length;
      msg(items.length ? "" : "보여 줄 사진이 없어요"); addTiles(from); $("more").hidden = !next; loading = false;
      if (loadAllCb) loadAllCb();
      else if (next && D.documentElement.scrollHeight <= innerHeight * 1.5) load();   // 처음 화면이 덜 찼으면 이어서 불러온다
    }).catch(function (e) { loading = false; if (e && e.locked) return lock(); if (!items.length) fail(); else msg("더 불러오지 못했어요"); });
  }
  function loadRest(done) {
    if (!next) return done();
    loadAllCb = function () { if (!next) { loadAllCb = null; done(); } else load(); };
    load();
  }
  /* 끝까지 내리면 이어서 불러온다 (앱처럼 "더 보기" 버튼 없이) */
  addEventListener("scroll", function () { if (next && !loading && innerHeight + scrollY > D.documentElement.scrollHeight - 1600) load(); }, { passive: true });
  /* 머리글: 아래로 스크롤하면 숨고 위로 스크롤하면 나온다 */
  var lastY = 0;
  addEventListener("scroll", function () {
    var y = scrollY, h = $("top"); if (selOn || !$("lb").hidden) { lastY = y; return; }
    if (y > lastY + 6 && y > 80) h.classList.add("gx-hide"); else if (y < lastY - 6 || y < 40) h.classList.remove("gx-hide"); lastY = y;
  }, { passive: true });

  /* ---------- 비밀번호 ---------- */
  function lock() { msg(""); $("more").hidden = true; $("pw").hidden = false; $("pwe").textContent = ""; $("pwi").focus(); }
  $("pw").onsubmit = function (ev) {
    ev.preventDefault(); var v = $("pwi").value; if (!v) return; $("pwe").textContent = "";
    fetch(base + "/unlock", { method: "POST", headers: { "content-type": "application/json" }, credentials: "same-origin", body: JSON.stringify({ password: v }) }).then(function (r) {
      if (r.ok) { $("pw").hidden = true; $("pwi").value = ""; msg("불러오는 중…"); load(); }
      else $("pwe").textContent = r.status === 429 ? "시도가 너무 많아요. 잠시 뒤에 다시 해 주세요" : "비밀번호가 맞지 않아요";
    }).catch(function () { $("pwe").textContent = "연결하지 못했어요"; });
  };
  $("more").onclick = load;
  function mk(tag, c, t) { var e = D.createElement(tag); if (c) e.className = c; if (t != null) e.textContent = t; return e; }

  /* ---------- 내려받기 ---------- */
  function ask(text, yes, label, zip, no) {
    $("cft").textContent = text; $("cfy").textContent = label || "받기"; $("cf").hidden = false; $("cfz").hidden = !zip;
    $("cfn").onclick = function () { $("cf").hidden = true; if (no) no(); };
    $("cfy").onclick = function () { $("cf").hidden = true; yes(); };
    $("cfz").onclick = function () { $("cf").hidden = true; zip(); };
  }
  var busy = false;
  /* 한 장은 그대로, 여러 장은 사진 파일 그대로 차례로 받는다.
     컴퓨터는 폴더를 한 번 고르면 모두 거기에 저장하고, 그 밖에는 브라우저 기본 받기 폴더로 하나씩 받는다 (라이브/모션 포토는 기기에 맞게 바꿔서).
     브라우저는 처음 한 번 "여러 파일 받기"를 물을 수 있다 (허용해야 다음 파일이 받아진다). 압축 파일(zip)은 고르는 사람만. */
  var ZIP_N = 250;
  function saveLink(href) { var a = D.createElement("a"); a.href = href; a.download = ""; a.style.display = "none"; D.body.appendChild(a); a.click(); a.remove(); }
  /* 받는 기기에 맞는 라이브/모션 포토: 안드로이드는 모션 포토 HEIC 로, 아이폰·아이패드는 사진 + MOV 로 서버가 바꿔 준다. 바꿀 수 없으면(404) 원본 그대로. 데스크톱("pc")은 바꾸지 않고, 짝 MOV 가 따로 있으면 원본 사진 + 원본 MOV 를 같이 받는다. */
  function liveTarget() {
    var ua = navigator.userAgent || "";
    if (/Android/i.test(ua)) return "galaxy";
    if (/iPhone|iPad|iPod/i.test(ua) || (navigator.platform === "MacIntel" && navigator.maxTouchPoints > 1)) return "iphone";
    return "pc";
  }
  /* 0.56.4 아이폰: 사진 + MOV 를 연달아 받으면 사파리가 하나만 남기고 '파일' 앱에 넣는다. 두 파일을 받아 공유 창에 한 번에 넘기면
     '이미지 저장'으로 사진 앱에 라이브 포토가 들어간다. 받는 동안 누른 효과가 끝나 막히면 확인 창의 버튼으로 다시 연다. */
  var MIME = { heic: "image/heic", heif: "image/heif", jpg: "image/jpeg", jpeg: "image/jpeg", png: "image/png", mov: "video/quicktime", mp4: "video/mp4" };
  function fileFrom(url, fb) {
    return fetch(url, { credentials: "same-origin" }).then(function (r) {
      if (!r.ok) throw new Error("http " + r.status);
      var name = nameOf(r, fb), ext = (name.split(".").pop() || "").toLowerCase(), ct = (r.headers.get("content-type") || "").split(";")[0];
      return r.blob().then(function (b) { return new File([b], name, { type: MIME[ext] || ct || b.type }); });
    });
  }
  function shareLive(urls, id) {
    toast("라이브 포토를 준비하는 중…");
    return Promise.all(urls.map(function (u) { return fileFrom(u, id); })).then(function (files) {
      if (!(navigator.canShare && navigator.canShare({ files: files }))) { urls.forEach(function (u, i) { setTimeout(function () { saveLink(u); }, i * 450); }); return; }
      function go() { return navigator.share({ files: files }).then(function () {}, function (e) { if (e && e.name !== "AbortError") throw e; }); }
      /* 0.85.4: 여러 장을 차례로 받을 때 다음 사진이 이 확인 창을 덮어쓰지 않게, 답할 때까지 기다린다 */
      return go().then(function () {}, function () {
        return new Promise(function (done) {
          ask("준비됐어요. '저장'을 누른 뒤 공유 창에서 '이미지 저장'을 누르면 사진 앱에 라이브 포토로 들어가요.", function () { go().catch(function () { toast("공유하지 못했어요"); }).then(done); }, "저장", null, done);
        });
      });
    }).catch(function () { toast("받지 못했어요"); });
  }
  /* 0.86.4: 라이브 포토 받기 방법 (본 앱과 같은 문구). 고른 사진에 라이브 포토가 있을 때만 한 번 묻고, 라이브가 아닌 사진은 늘 그대로 받는다.
     폴더 고르기 창이 누른 직후에만 열리므로 답은 setTimeout 없이 바로 넘긴다. 압축 파일(zip)은 묻지 않고 예전처럼 기기에 맞게 */
  var dlMode = "pair";
  function isLive(id) { for (var i = 0; i < items.length; i++) if (items[i].id === id) return !!items[i].live; return false; }
  function pickLive(has, note, go) {
    dlMode = "pair";
    if (!has) { go(); return; }
    var t = liveTarget(), sc = mk("div", "lp-scrim"), sh = mk("div", "lp-sheet sh-lvs");
    sc.setAttribute("role", "dialog"); sc.setAttribute("aria-modal", "true");
    sh.appendChild(mk("p", "sh-lvh", "라이브 포토 받기"));
    if (note) sh.appendChild(mk("p", "sh-cft", note));
    function m(label, sub, mode) {
      var b = mk("button", "", label); b.type = "button"; if (sub) b.appendChild(mk("small", "", sub));
      b.onclick = function () { sc.remove(); if (mode) { dlMode = mode; go(); } }; sh.appendChild(b);
    }
    m("라이브 포토 (이 기기에 맞게)", t === "iphone" ? "사진 앱에 라이브 포토로 들어가요" : t === "galaxy" ? "이 기기의 모션 포토로 받아요" : "", "pair");
    m("원본 그대로", "변환하지 않고 받은 그대로 받아요", "orig");
    m("사진만", "", "still");
    m("영상만", "", "video");
    m("취소", "", "");
    sc.appendChild(sh); sc.onclick = function (e) { if (e.target === sc) sc.remove(); }; D.body.appendChild(sc);
  }
  /* 짝 MOV 가 따로 있는 사진(아이폰 라이브 포토)은 motion?dl=1 이 파일 이름을 준다 */
  function movOf(id) {
    var mov = base + "/motion/" + id + "?dl=1";
    return fetch(mov, { method: "HEAD", credentials: "same-origin" }).then(function (r) { return r.ok && /attachment/i.test(r.headers.get("content-disposition") || "") ? mov : null; }, function () { return null; });
  }
  function getMode(id) {
    var orig = base + "/original/" + id + "?dl=1";
    if (dlMode === "still") { saveLink(orig); return Promise.resolve(); }
    if (dlMode === "video") return fileFrom(base + "/motion/" + id + "?dl=1", id).then(function (f) {
      var a = D.createElement("a"), u = URL.createObjectURL(f); a.href = u; a.download = f.name; D.body.appendChild(a); a.click(); a.remove(); setTimeout(function () { URL.revokeObjectURL(u); }, 60000);
    }).catch(function () { toast("영상을 받지 못했어요"); });
    return movOf(id).then(function (mov) {
      if (!mov) { saveLink(orig); return; }
      if (liveTarget() === "iphone" && navigator.share) return shareLive([orig, mov], id);
      saveLink(orig);
      return new Promise(function (ok) { setTimeout(function () { saveLink(mov); ok(); }, 450); });
    });
  }
  /* 0.85.4: 기기 형식으로 바꿀 수 없으면(이미 아이폰 형식인 사진 + MOV 등) "pc" 로 한 번 더 묻는다. 짝 MOV 가 있으면 원본 사진 + 원본 MOV 를 받는다 */
  function getOne(id, t) {
    if (!t && dlMode !== "pair" && isLive(id)) return getMode(id);
    t = t || liveTarget();
    var plain = function () { saveLink(base + "/original/" + id + "?dl=1"); return Promise.resolve(); };
    var cv = base + "/convert/" + id + "?target=" + t;
    return fetch(cv, { method: "HEAD", credentials: "same-origin" }).then(function (r) {
      if (!r.ok) return t !== "pc" ? getOne(id, "pc") : plain();
      if (liveTarget() === "iphone" && (r.headers.get("X-Live-Parts") || "").indexOf("video") >= 0 && navigator.share) return shareLive([cv + "&part=still&dl=1", cv + "&part=video&dl=1"], id);
      saveLink(cv + "&part=still&dl=1");
      if ((r.headers.get("X-Live-Parts") || "").indexOf("video") < 0) return;
      return new Promise(function (ok) { setTimeout(function () { saveLink(cv + "&part=video&dl=1"); ok(); }, 450); });
    }).catch(plain);
  }
  function oneByOne(list) {
    var i = 0;
    (function step() {
      if (i >= list.length) { busy = false; toast(list.length + "장을 모두 받았어요"); return; }
      var cur1 = list[i]; i++;
      toast("받는 중… " + i + " / " + list.length + (i === 1 && list.length > 1 ? " (브라우저가 여러 파일 받기를 물으면 허용해 주세요)" : ""));
      getOne(cur1).then(function () { setTimeout(step, i === 1 ? 1500 : 800); });
    })();
  }
  /* 컴퓨터 브라우저(폴더 쓰기 지원): 폴더를 한 번만 고르면 모두 거기에 저장한다 (아무 폴더나 가능, 같은 이름이 있으면 -1, -2 를 붙이고 덮어쓰지 않는다).
     폴더 선택 창은 누른 직후에만 열 수 있어서 목록을 모으기 전에 먼저 연다. 취소하면 멈추고, 쓸 수 없으면 한 장씩 받기로 넘어간다. */
  function nameOf(r, id) {
    var cd = r.headers.get("content-disposition") || "", m = /filename\*=UTF-8''([^;]+)/i.exec(cd);
    try { if (m) return decodeURIComponent(m[1]); } catch (e) {}
    m = /filename="([^"]+)"/i.exec(cd); if (m) return m[1];
    var ct = (r.headers.get("content-type") || "").split(";")[0];   // 0.86.4: 이름 없는 영상(모션 포토 속 영상)에 확장자
    return "photo-" + id.slice(0, 8) + (ct === "video/quicktime" ? ".mov" : ct === "video/mp4" ? ".mp4" : "");
  }
  function safeName(n) { return String(n).replace(/[\\\/:*?"<>|\u0000-\u001f]/g, "_").replace(/^\.+/, "_").slice(0, 150) || "photo"; }
  function freeName(dir, name) {
    var dot = name.lastIndexOf("."), b = dot > 0 ? name.slice(0, dot) : name, e = dot > 0 ? name.slice(dot) : "", k = 0;
    return (function tryN() {
      var n = k ? b + "-" + k + e : name;
      return dir.getFileHandle(n).then(function () { k++; return tryN(); }, function (er) { if (er && er.name === "NotFoundError") return n; throw er; });
    })();
  }
  function saveTo(dir, url, id) {
    return fetch(url, { credentials: "same-origin" }).then(function (r) {
      if (!r.ok) throw new Error("http " + r.status);
      return freeName(dir, safeName(nameOf(r, id))).then(function (n) {
        return dir.getFileHandle(n, { create: true }).then(function (h) {
          return h.createWritable().then(function (w) {
            return (r.body ? r.body.pipeTo(w) : r.blob().then(function (bl) { return w.write(bl).then(function () { return w.close(); }); }))
              .catch(function (er) { try { w.abort(); } catch (e) {} return dir.removeEntry(n).catch(function () {}).then(function () { throw er; }); });
          });
        });
      });
    });
  }
  function fileOne(dir, id, t) {
    var plain = function () { return saveTo(dir, base + "/original/" + id + "?dl=1", id); };
    if (!t && dlMode !== "pair" && isLive(id)) {
      if (dlMode === "still") return plain();
      if (dlMode === "video") return saveTo(dir, base + "/motion/" + id + "?dl=1", id);
      return plain().then(function () { return movOf(id); }).then(function (mov) { return mov ? saveTo(dir, mov, id) : null; });
    }
    t = t || liveTarget();
    var cv = base + "/convert/" + id + "?target=" + t;
    return fetch(cv, { method: "HEAD", credentials: "same-origin" }).then(function (r) {
      if (!r.ok) return t !== "pc" ? fileOne(dir, id, "pc") : plain();
      var two = (r.headers.get("X-Live-Parts") || "").indexOf("video") >= 0;
      return saveTo(dir, cv + "&part=still&dl=1", id).then(function () { return two ? saveTo(dir, cv + "&part=video&dl=1", id) : null; });
    }, plain);
  }
  function toFolder(dir, list) {
    var i = 0, bad = [];
    (function step() {
      if (i >= list.length) {
        busy = false;
        toast(bad.length ? (list.length - bad.length) + "장 저장, " + bad.length + "장 실패 (" + bad.slice(0, 3).map(function (k) { return k + "번째"; }).join(", ") + (bad.length > 3 ? " 외" : "") + "). 압축 파일로 다시 받아 보세요" : list.length + "장을 모두 저장했어요");
        return;
      }
      var id = list[i++], k = i; toast("저장하는 중… " + k + " / " + list.length);
      fileOne(dir, id).catch(function () { bad.push(k); }).then(step);
    })();
  }
  /* src: 아이디 목록, 또는 (콜백) 으로 목록을 모아 주는 함수. n: 몇 장인지 (한 장이면 폴더를 묻지 않는다) */
  function downloadIds(src, n) {
    if (busy) return;
    var get = function (cb) { if (typeof src === "function") src(cb); else cb(src); };
    busy = true;
    if (n === 1 || (!n && Array.isArray(src) && src.length === 1)) { get(function (l) { if (l.length) getOne(l[0]); toast("받는 중…"); busy = false; }); return; }
    if (!window.showDirectoryPicker) { get(function (l) { if (!l.length) { busy = false; return; } oneByOne(l); }); return; }
    window.showDirectoryPicker({ mode: "readwrite", id: "gx-share-dl" }).then(function (dir) {
      get(function (l) { if (!l.length) { busy = false; return; } toFolder(dir, l); });
    }, function (e) {
      if (e && e.name === "AbortError") { busy = false; toast("취소했어요"); return; }
      get(function (l) { if (!l.length) { busy = false; return; } oneByOne(l); });
    });
  }
  function downloadZip(list) {
    if (busy || !list.length) return; busy = true;
    var parts = Math.ceil(list.length / ZIP_N), i = 0;
    (function step() {
      if (i >= parts) { busy = false; return; }
      saveLink(base + "/zip?ids=" + list.slice(i * ZIP_N, (i + 1) * ZIP_N).join(",") + (liveTarget() ? "&target=" + liveTarget() : ""));
      i++; toast(parts > 1 ? "압축 파일 " + i + " / " + parts + " 받는 중…" : list.length + "장을 압축 파일 하나로 받는 중…");
      setTimeout(step, 1800);
    })();
  }
  $("dla").onclick = function () {
    var n = total != null ? total : items.length;
    function every() { return items.map(function (x) { return x.id; }); }
    ask("이 링크의 사진 " + n + "장을 모두 받을까요?\n사진 파일이 하나씩 저장돼요." + (n > 30 ? "\n(많을수록 오래 걸려요)" : ""), function () {
      pickLive(items.length < n || items.some(function (x) { return x.live; }), n > 1 ? "라이브 포토가 있으면 어떻게 받을지 골라 주세요. 다른 사진은 그대로 받아요." : null, function () {
        downloadIds(function (cb) { toast("목록을 확인하는 중…"); loadRest(function () { cb(every()); }); }, n);
      });
    }, "받기", n > 1 ? function () { toast("목록을 확인하는 중…"); loadRest(function () { downloadZip(every()); }); } : null);
  };

  /* ---------- 선택 (앱과 같다: 길게 눌러 시작, 끌면 지나간 칸이 선택/해제, 위 막대에 ✕ 개수 전체선택 받기) ---------- */
  function ids() { return Object.keys(picked); }
  function allN() { return total != null ? total : items.length; }
  function countSel() { var n = ids().length; $("sn").textContent = n.toLocaleString("ko-KR") + "장 선택됨"; $("sd").disabled = !n; $("sa").setAttribute("aria-pressed", n && n >= allN() ? "true" : "false"); }
  function paintSel() { countSel(); tiles.forEach(function (t) { if (t) t.classList.toggle("on", !!picked[items[+t.dataset.k].id]); }); }
  var selLayer = null;
  function leaveSel() { selOn = false; picked = {}; $("sel").hidden = true; D.body.classList.remove("sh-sel-on"); paintSel(); }
  function selMode(on) {
    if (on === selOn) return;
    if (on) { selOn = true; $("sel").hidden = false; D.body.classList.add("sh-sel-on"); $("top").classList.remove("gx-hide"); selLayer = pushLayer(function () { selLayer = null; leaveSel(); }); countSel(); }
    else { leaveSel(); var l = selLayer; selLayer = null; if (l) dropLayer(l); }
  }
  function applyK(k, mode) { var id = items[k].id; if (mode === "add") picked[id] = 1; else delete picked[id]; if (tiles[k]) tiles[k].classList.toggle("on", mode === "add"); }
  $("sx").onclick = function () { selMode(false); };
  $("sm").onclick = function () { selMode(true); };
  $("sa").onclick = function () {
    var all = items.length && ids().length >= allN();
    if (all) { picked = {}; paintSel(); return; }
    toast("전체를 불러오는 중…"); loadRest(function () { items.forEach(function (it) { picked[it.id] = 1; }); paintSel(); });
  };
  $("sd").onclick = function () {
    var l = ids(); if (!l.length) return;
    ask("선택한 " + l.length + "장을 받을까요?\n사진 파일이 하나씩 저장돼요.", function () { pickLive(l.some(isLive), l.length > 1 ? "고른 사진에 라이브 포토가 있어요. 라이브 포토만 어떻게 받을지 골라 주세요." : null, function () { downloadIds(l); }); selMode(false); }, "받기", l.length > 1 ? function () { downloadZip(l); selMode(false); } : null);
  };
  var HOLD = 350, SLOP = 10, press = null, drag = null, swallowUntil = 0, G = $("g"), edgeRaf = 0;
  function buzz() { if (navigator.vibrate) { try { navigator.vibrate(12); } catch (x) {} } }
  function fire() {
    if (!press) return; var k = +press.t.dataset.k; swallowUntil = Infinity; if (!selOn) selMode(true);
    var mode = picked[items[k].id] ? "del" : "add"; applyK(k, mode); countSel(); drag = { mode: mode, last: k, x: press.x, y: press.y }; press = null; buzz(); edge();
  }
  function endPress() {
    if (press) { clearTimeout(press.h); press = null; }
    if (drag) { drag = null; cancelAnimationFrame(edgeRaf); if (selOn && !ids().length) selMode(false); }
    if (swallowUntil === Infinity) swallowUntil = Date.now() + 400;
  }
  function dragAt(x, y) {
    drag.x = x; drag.y = y;
    var el = D.elementFromPoint(x, y), t = el && el.closest ? el.closest(".sh-tile") : null; if (!t) return;
    var k = +t.dataset.k; if (k === drag.last) return;
    var a = Math.min(k, drag.last), b = Math.max(k, drag.last);
    for (var i = a; i <= b; i++) if (tiles[i]) applyK(i, drag.mode);
    drag.last = k; countSel();
  }
  function edge() {   // 손가락을 화면 위·아래 끝에 대면 그 방향으로 스크롤
    if (!drag) return;
    var dy = drag.y < 90 ? -14 : drag.y > innerHeight - 90 ? 14 : 0;
    if (dy) { scrollBy(0, dy); dragAt(drag.x, drag.y); }
    edgeRaf = requestAnimationFrame(edge);
  }
  G.addEventListener("pointerdown", function (e) {
    var t = e.target.closest(".sh-tile"); if (!t || !dl) return; if (e.pointerType === "mouse" && e.button !== 0) return;
    press = { t: t, x: e.clientX, y: e.clientY, h: setTimeout(fire, HOLD) };
  });
  G.addEventListener("pointermove", function (e) {
    if (press && (Math.abs(e.clientX - press.x) > SLOP || Math.abs(e.clientY - press.y) > SLOP)) { clearTimeout(press.h); press = null; }
    else if (drag && e.pointerType === "mouse") dragAt(e.clientX, e.clientY);
  });
  D.addEventListener("touchmove", function (e) { if (drag && e.touches.length === 1) { e.preventDefault(); dragAt(e.touches[0].clientX, e.touches[0].clientY); } }, { passive: false });
  ["pointerup", "pointercancel", "touchend", "touchcancel"].forEach(function (n) { D.addEventListener(n, endPress); });
  G.addEventListener("click", function (e) {
    var t = e.target.closest(".sh-tile"); if (!t) return;
    if (Date.now() < swallowUntil) { e.preventDefault(); return; }
    var k = +t.dataset.k;
    if (selOn) { applyK(k, picked[items[k].id] ? "del" : "add"); if (!ids().length) selMode(false); else countSel(); }
    else openAt(k);
  });
  G.addEventListener("contextmenu", function (e) {   // 마우스 오른쪽 버튼 = 길게 누르기와 같은 진입
    e.preventDefault(); var t = e.target.closest(".sh-tile"); if (!t || !dl) return;
    if (!selOn) selMode(true); applyK(+t.dataset.k, "add"); countSel();
  });

  /* ---------- 크게 보기 (앱의 사진 보기: 위 막대 · 아래 도구 · 좌우로 넘기기 · 두 손가락 확대 · 아래로 밀어 닫기 · 위로 밀어 정보) ---------- */
  var LB = $("lb"), TR = $("tr"), PANES = Array.prototype.slice.call(TR.children), F = [null, null, null], lbLayer = null, infoLayer = null, midDone = {};
  function W() { return LB.clientWidth || innerWidth; }
  function mkFrame(k) {
    var it = items[k], fr = mk("div", "bx-frame"), st = mk("div", "sh-stage-i"), o = { k: k, it: it, el: fr, big: null, vid: null, live: null, z: { s: 1, x: 0, y: 0 } };
    if (it.placeholder) st.style.backgroundImage = "url(" + it.placeholder + ")";
    var small = D.createElement("img"); small.alt = ""; small.draggable = false; small.src = base + "/thumb/" + it.id + "?size=480"; st.appendChild(small);
    if (it.type !== "video") { var big = D.createElement("img"); big.alt = ""; big.draggable = false; big.className = "sh-big"; st.appendChild(big); o.big = big; if (midDone[it.id]) { big.src = base + "/mid/" + it.id; big.style.transition = "none"; big.classList.add("in"); } }
    if (!dl) st.appendChild(mk("div", "sh-shield"));   // 길게 눌러 저장하기를 막는 투명 덮개 (보기만 허용한 링크)
    fr.appendChild(st); return o;
  }
  function loadBig(o) {
    if (!o || !o.big || o.big.getAttribute("src")) return;
    var b = o.big, tries = 0;
    b.onload = function () { midDone[o.it.id] = 1; b.classList.add("in"); if (F[1] === o) near(); };
    b.onerror = function () { if (tries++ < 6) setTimeout(function () { b.src = base + "/mid/" + o.it.id + "?r=" + tries; }, 800 * tries); };
    b.src = base + "/mid/" + o.it.id;
  }
  function near() { loadBig(F[0]); loadBig(F[2]); }   // 지금 사진이 뜬 다음에야 이웃 사진을 미리 받는다
  function applyZ(o, anim) {
    if (!o) return; var z = o.z; o.el.classList.toggle("anim", !!anim);
    o.el.style.transform = z.s === 1 && !z.x && !z.y ? "" : "translate3d(" + z.x + "px," + z.y + "px,0) scale(" + z.s + ")";
  }
  function setPane(i, k) {
    var p = PANES[i]; if (F[i]) killMedia(F[i]); p.textContent = ""; F[i] = null;
    if (k < 0 || k >= items.length) return;
    F[i] = mkFrame(k); p.appendChild(F[i].el);
  }
  function killMedia(o) {
    if (o.vid) { try { o.vid.pause(); } catch (e) {} var w = o.vid.closest(".bx-vwrap"); if (w && w.parentNode) w.parentNode.removeChild(w); o.vid = null; o.el.firstChild.style.display = ""; }
    if (o.live) { try { o.live.pause(); } catch (e) {} o.live.remove(); o.live = null; }
  }
  function activate(o) {
    var it = o.it, st = o.el.firstChild;
    if (it.type === "video") {
      var wrap = mk("div", "bx-vwrap"), v = D.createElement("video"); v.className = "gx-vid"; v.controls = true; v.playsInline = true; v.setAttribute("playsinline", ""); v.autoplay = true; v.preload = "metadata";
      v.poster = base + "/mid/" + it.id; v.src = base + "/video/" + it.id;
      if (!dl) { v.setAttribute("controlsList", "nodownload noremoteplayback"); v.disablePictureInPicture = true; }
      /* 0.56.4: Media Chrome 컨트롤 (불러오지 못했으면 브라우저 기본 컨트롤) */
      if (window.customElements && customElements.get("media-controller")) {
        var mc = D.createElement("media-controller"); mc.className = "gx-mc gx-mc-sh"; mc.setAttribute("nohotkeys", ""); mc.setAttribute("autohide", "3");
        v.controls = false; v.setAttribute("slot", "media"); v.classList.add("gx-mcv"); mc.appendChild(v);
        mc.insertAdjacentHTML("beforeend", '<media-play-button slot="centered-chrome" class="gx-mc-big"></media-play-button><media-control-bar class="gx-mcbar"><media-play-button></media-play-button><media-time-display showduration></media-time-display><media-time-range></media-time-range><media-mute-button></media-mute-button><media-volume-range class="gx-mc-vol"></media-volume-range><media-playback-rate-button rates="0.5 1 1.5 2"></media-playback-rate-button><media-fullscreen-button></media-fullscreen-button></media-control-bar>');
        wrap.appendChild(mc);
      } else wrap.appendChild(v);
      o.el.appendChild(wrap); o.vid = v; st.style.display = "none";
    } else loadBig(o);
  }
  /* 라이브 포토 / 모션 포토: 아래 LIVE 버튼을 누르면 사진 위에서 영상이 재생되고, 끝나면 사진으로 돌아온다. 영상은 누를 때 처음 받는다. */
  function liveToggle() {
    var o = F[1]; if (!o || !o.it.live) return; var b = $("lv");
    function stop() { if (o.live) { try { o.live.pause(); } catch (e) {} o.live.remove(); o.live = null; } b.classList.remove("on"); }
    if (o.live) return stop();
    var v = D.createElement("video"); v.className = "sh-livev"; v.playsInline = true; v.setAttribute("playsinline", ""); v.preload = "auto"; v.src = base + "/motion/" + o.it.id; o.live = v;
    if (!dl) { v.setAttribute("controlsList", "nodownload noremoteplayback"); v.disablePictureInPicture = true; }
    v.onended = stop; v.onerror = function () { stop(); toast("영상을 재생하지 못했어요"); };
    o.el.firstChild.appendChild(v); b.classList.add("on");
    var p = v.play(); if (p && p.catch) p.catch(function () { stop(); toast("영상을 재생하지 못했어요"); });
  }
  $("lv").onclick = liveToggle;
  function chrome(on) { $("bt").classList.toggle("bx-show", on); $("bf").classList.toggle("bx-show", on); }
  function show(dir) {
    var o = F[1], it = items[cur];
    $("lc").textContent = (cur + 1).toLocaleString("ko-KR") + " / " + allN().toLocaleString("ko-KR");
    $("ld").hidden = !dl; $("lv").hidden = !it.live; $("lv").classList.remove("on");
    $("lp").style.visibility = cur > 0 ? "visible" : "hidden"; $("ln").style.visibility = cur < items.length - 1 || next ? "visible" : "hidden";
    if (next && cur >= items.length - 4) load();
    if (o) activate(o);
    if (infoOpen) fillInfo();
  }
  function build() { setPane(0, cur - 1); setPane(1, cur); setPane(2, cur + 1); TR.style.transition = "none"; TR.style.transform = ""; show(); }
  function openAt(k) {
    cur = k; paused = true; LB.hidden = false; $("lbg").style.opacity = ""; D.body.style.overflow = "hidden"; chrome(true); build();
    lbLayer = pushLayer(function () { lbLayer = null; closeLbInner(); });
  }
  function closeLbInner() {
    closeInfoView(); F.forEach(function (o) { if (o) killMedia(o); }); LB.hidden = true; PANES.forEach(function (p) { p.textContent = ""; }); F = [null, null, null];
    D.body.style.overflow = ""; paused = false; pump();
    if (cur >= 0 && tiles[cur]) { var r = tiles[cur].getBoundingClientRect(); if (r.bottom < 0 || r.top > innerHeight) tiles[cur].scrollIntoView({ block: "center" }); }
  }
  function closeLb() { if (LB.hidden) return; var l = lbLayer; closeLbInner(); lbLayer = null; if (l) dropLayer(l); }
  function slide(d, quick) {   // d: +1 다음, -1 이전
    var k = cur + d; if (k < 0 || k >= items.length) { TR.style.transition = "transform .25s cubic-bezier(.16,1,.3,1)"; TR.style.transform = ""; return; }
    var w = W(), done = false;
    function fin() {
      if (done) return; done = true; TR.removeEventListener("transitionend", fin); cur = k;
      var old = F.slice(); old.forEach(function (o) { if (o) killMedia(o); });
      if (d > 0) { F = [old[1], old[2], null]; } else { F = [null, old[0], old[1]]; }
      PANES.forEach(function (p, i) { p.textContent = ""; if (F[i]) { p.appendChild(F[i].el); } });
      if (d > 0) setPane(2, cur + 1); else setPane(0, cur - 1);
      if (F[0] && d > 0) { /* 이전 칸의 확대 상태 되돌리기 */ F[0].z = { s: 1, x: 0, y: 0 }; applyZ(F[0]); }
      if (F[2] && d < 0) { F[2].z = { s: 1, x: 0, y: 0 }; applyZ(F[2]); }
      TR.style.transition = "none"; TR.style.transform = ""; show();
    }
    TR.style.transition = "transform " + (quick ? ".18s" : ".3s") + " cubic-bezier(.16,1,.3,1)"; TR.style.transform = "translateX(" + (-d * w) + "px)";
    TR.addEventListener("transitionend", fin); setTimeout(fin, 380);
  }
  function go(d) { if (!LB.hidden) slide(d, true); }
  $("lx").onclick = closeLb; $("lp").onclick = function () { go(-1); }; $("ln").onclick = function () { go(1); };
  $("ld").onclick = function () { var it = items[cur]; if (it) pickLive(it.live, null, function () { getOne(it.id); }); };

  /* 제스처: 한 손가락 가로 = 넘기기, 세로 = 아래로 닫기 / 위로 정보, 두 손가락 = 확대, 확대 중 한 손가락 = 이동, 두 번 탭 = 확대 토글 */
  var tg = null, lastTap = 0, tapTimer = 0, lastTouchEnd = 0;
  function zoomOf() { return F[1] && F[1].it.type !== "video" ? F[1] : null; }
  function dist(t) { return Math.hypot(t[0].clientX - t[1].clientX, t[0].clientY - t[1].clientY); }
  function clampZ(o) { var z = o.z, w = W(), h = LB.clientHeight, mx = (z.s - 1) * w / 2, my = (z.s - 1) * h / 2; z.x = Math.max(-mx, Math.min(mx, z.x)); z.y = Math.max(-my, Math.min(my, z.y)); }
  function toggleZoom(x, y) {
    var o = zoomOf(); if (!o) return; var z = o.z;
    if (z.s > 1.05) { z.s = 1; z.x = 0; z.y = 0; } else { z.s = 2.6; z.x = -(x - W() / 2) * (z.s - 1); z.y = -(y - LB.clientHeight / 2) * (z.s - 1); clampZ(o); }
    applyZ(o, true);
  }
  LB.addEventListener("touchstart", function (e) {
    if (e.target.closest(".bx-top,.bx-foot,.bx-sheet,.sh-nav,media-control-bar,.gx-mc-big")) { tg = null; return; }
    var t = e.touches, o = zoomOf();
    if (t.length === 2 && o) { tg = { m: "pinch", d0: dist(t), s0: o.z.s, x0: o.z.x, y0: o.z.y, cx: (t[0].clientX + t[1].clientX) / 2, cy: (t[0].clientY + t[1].clientY) / 2 }; o.el.classList.remove("anim"); return; }
    if (t.length === 1) tg = { m: null, x0: t[0].clientX, y0: t[0].clientY, t0: Date.now(), ox: o ? o.z.x : 0, oy: o ? o.z.y : 0, dx: 0, dy: 0 };
    else tg = null;
  }, { passive: true });
  LB.addEventListener("touchmove", function (e) {
    if (!tg) return; e.preventDefault(); var t = e.touches, o = zoomOf(), w = W();
    if (tg.m === "pinch") {
      if (t.length < 2 || !o) return; var s = Math.max(1, Math.min(5, tg.s0 * dist(t) / tg.d0)), k = s / tg.s0;
      o.z.s = s; o.z.x = (tg.x0 - (tg.cx - w / 2)) * k + (tg.cx - w / 2) + ((t[0].clientX + t[1].clientX) / 2 - tg.cx) - 0; o.z.y = (tg.y0 - (tg.cy - LB.clientHeight / 2)) * k + (tg.cy - LB.clientHeight / 2) + ((t[0].clientY + t[1].clientY) / 2 - tg.cy);
      if (s === 1) { o.z.x = 0; o.z.y = 0; } else clampZ(o); applyZ(o); return;
    }
    if (t.length !== 1) return;
    var dx = t[0].clientX - tg.x0, dy = t[0].clientY - tg.y0; tg.dx = dx; tg.dy = dy;
    if (!tg.m && (Math.abs(dx) > 8 || Math.abs(dy) > 8)) tg.m = o && o.z.s > 1.02 ? "pan" : Math.abs(dx) > Math.abs(dy) ? "h" : "v";
    if (tg.m === "pan") { o.z.x = tg.ox + dx; o.z.y = tg.oy + dy; clampZ(o); applyZ(o); }
    else if (tg.m === "h") { var ed = (dx > 0 && cur === 0) || (dx < 0 && cur >= items.length - 1 && !next); TR.style.transition = "none"; TR.style.transform = "translateX(" + (ed ? dx * 0.3 : dx) + "px)"; }
    else if (tg.m === "v") { var c = F[1]; if (c) { c.el.classList.remove("anim"); c.el.style.transform = "translate3d(0," + (dy < 0 ? dy * 0.35 : dy) + "px,0)" + (dy > 0 ? " scale(" + (1 - Math.min(dy / 900, .25)) + ")" : ""); } $("lbg").style.opacity = dy > 0 ? 1 - Math.min(dy / 420, .75) : ""; }
  }, { passive: false });
  LB.addEventListener("touchend", function (e) {
    lastTouchEnd = Date.now(); if (!tg) return; var g = tg, o = zoomOf(), w = W(), dt = Date.now() - g.t0 || 1;
    if (g.m === "pinch") { if (e.touches.length) { tg = null; return; } if (o && o.z.s < 1.05) { o.z = { s: 1, x: 0, y: 0 }; applyZ(o, true); } tg = null; return; }
    tg = null;
    if (g.m === "h") {
      var fast = Math.abs(g.dx) / dt > 0.5 && Math.abs(g.dx) > 40;
      if ((Math.abs(g.dx) > w * 0.2 || fast) && ((g.dx < 0 && (cur < items.length - 1)) || (g.dx > 0 && cur > 0))) slide(g.dx < 0 ? 1 : -1);
      else { TR.style.transition = "transform .25s cubic-bezier(.16,1,.3,1)"; TR.style.transform = ""; }
    } else if (g.m === "v") {
      var c = F[1], back = function () { if (c) { c.el.classList.add("anim"); c.el.style.transform = o && (o.z.s !== 1) ? "" : ""; } $("lbg").style.opacity = ""; };
      if (g.dy > 110 || (g.dy > 55 && g.dy / dt > 0.5)) closeLb();
      else if (g.dy < -80 || (g.dy < -45 && -g.dy / dt > 0.5)) { back(); openInfo(); }
      else back();
    } else if (g.m == null && dt < 350 && !e.target.closest(".gx-mc")) {
      var x = e.changedTouches[0].clientX, y = e.changedTouches[0].clientY, now = Date.now();
      if (now - lastTap < 300) { clearTimeout(tapTimer); lastTap = 0; toggleZoom(x, y); }
      else { lastTap = now; tapTimer = setTimeout(function () { if (!(F[1] && F[1].it.type === "video")) chrome(!$("bt").classList.contains("bx-show")); }, 290); }
    }
  }, { passive: true });
  LB.addEventListener("click", function (e) {   // 마우스: 한 번 클릭 = 도구 보이기/숨기기
    if (Date.now() - lastTouchEnd < 600 || e.target.closest(".bx-top,.bx-foot,.bx-sheet,.sh-nav,.gx-mc,.sh-livebtn")) return;
    chrome(!$("bt").classList.contains("bx-show"));
  });
  LB.addEventListener("dblclick", function (e) { if (Date.now() - lastTouchEnd < 600 || e.target.closest(".bx-top,.bx-foot,.bx-sheet,.gx-mc")) return; toggleZoom(e.clientX, e.clientY); });
  LB.addEventListener("wheel", function (e) {
    var o = zoomOf(); if (!o || e.target.closest(".bx-sheet")) return; e.preventDefault();
    o.z.s = Math.max(1, Math.min(5, o.z.s * (e.deltaY < 0 ? 1.15 : 1 / 1.15))); if (o.z.s === 1) { o.z.x = 0; o.z.y = 0; } else clampZ(o); applyZ(o);
  }, { passive: false });

  /* ---------- 정보 시트 (보기만 허용한 링크는 날짜·기기·해상도만) ---------- */
  function row(d, k, v) { if (v == null || v === "") return; d.appendChild(mk("dt", "", k)); d.appendChild(mk("dd", "", v)); }
  function bytes(n) { if (n == null) return null; var u = ["B", "KB", "MB", "GB"], i = 0; while (n >= 1024 && i < 3) { n /= 1024; i++; } return (i ? n.toFixed(n < 10 ? 2 : 1) : n) + " " + u[i]; }
  function paintInfo(j) {
    var d = $("id"); d.textContent = "";
    var dt = j.taken_at ? new Date(j.taken_at) : null;
    $("idt").textContent = dt && !isNaN(dt) ? dt.toLocaleDateString("ko-KR", { year: "numeric", month: "long", day: "numeric", weekday: "long" }) : "촬영 일시 정보 없음";
    $("itm").textContent = dt && !isNaN(dt) ? dt.toLocaleTimeString("ko-KR", { hour: "numeric", minute: "2-digit" }) : "";
    row(d, "촬영 기기", j.camera);
    row(d, "해상도", j.width && j.height ? j.width + " × " + j.height + " (" + (Math.round(j.width * j.height / 1e4) / 100) + "MP)" : null);
    if (j.type === "video") row(d, "재생 시간", fmt(j.duration));
    if (j.full) {
      row(d, "렌즈", j.lens);
      var ex = [j.aperture ? "f/" + j.aperture : null, j.shutter ? (j.shutter >= 1 ? j.shutter + "s" : "1/" + Math.round(1 / j.shutter) + "s") : null, j.iso ? "ISO " + j.iso : null, j.focal ? Math.round(j.focal) + "mm" : null].filter(Boolean).join(" · ");
      row(d, "촬영 조건", ex); row(d, "용량", bytes(j.size));
    }
  }
  function fillInfo() {
    var it = items[cur], c = infoCache[it.id]; if (c) return paintInfo(c);
    $("id").textContent = ""; $("idt").textContent = "불러오는 중…"; $("itm").textContent = "";
    fetch(base + "/info/" + it.id, { credentials: "same-origin" }).then(function (r) { if (!r.ok) throw 0; return r.json(); }).then(function (j) { infoCache[it.id] = j; if (items[cur] === it) paintInfo(j); }).catch(function () { $("idt").textContent = "정보를 불러오지 못했어요"; });
  }
  function closeInfoView() { infoOpen = false; $("ib").classList.remove("bx-sheet-open"); $("ib").setAttribute("aria-hidden", "true"); $("lf").classList.remove("on"); }
  function openInfo() {
    if (infoOpen) return; infoOpen = true; $("ib").classList.add("bx-sheet-open"); $("ib").setAttribute("aria-hidden", "false"); $("lf").classList.add("on"); fillInfo();
    infoLayer = pushLayer(function () { infoLayer = null; closeInfoView(); });
  }
  function closeInfo() { if (!infoOpen) return; closeInfoView(); var l = infoLayer; infoLayer = null; if (l) dropLayer(l); }
  $("li").onclick = $("lf").onclick = function () { if (infoOpen) closeInfo(); else openInfo(); };
  $("ig").onclick = closeInfo;
  var sy = null;
  $("ib").addEventListener("touchstart", function (e) { sy = e.touches.length === 1 ? e.touches[0].clientY : null; }, { passive: true });
  $("ib").addEventListener("touchend", function (e) { if (sy != null && e.changedTouches[0].clientY - sy > 70 && $("ib").querySelector(".bx-sheet-body").scrollTop <= 0) closeInfo(); sy = null; }, { passive: true });

  addEventListener("keydown", function (e) {
    if (LB.hidden) { if (e.key === "Escape" && selOn) selMode(false); return; }
    if (e.key === "Escape") { if (infoOpen) closeInfo(); else closeLb(); } else if (e.key === "ArrowLeft") go(-1); else if (e.key === "ArrowRight") go(1); else if (e.key === "i") $("li").onclick();
  });
  D.addEventListener("contextmenu", function (e) { if (!dl) e.preventDefault(); });
  D.addEventListener("dragstart", function (e) { e.preventDefault(); });

  if (!token) fail(); else fetch(base + "/state", { credentials: "same-origin" }).then(function (r) { if (!r.ok) throw 0; return r.json(); }).then(function (j) { if (j.locked) lock(); else load(); }).catch(fail);
})();

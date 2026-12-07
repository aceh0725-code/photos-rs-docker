// 태그·공유·편집·더보기 시트 (sh.GxFt).
// public/assets/ft-p40.js 를 모듈로 옮긴 것이다. 동작은 같고, 시작할 때 lib/core/boot.js 가 install() 을 한 번 부른다.
import { sh } from "../lib/core/shared.js";
import { csrfToken } from "../lib/core/net.js";
import { FX_ICON, fxPlace } from "../lib/core/folders.js";
import { gxMo } from "../lib/core/registry.js";
import { gxFavS, gxFavN } from "../lib/core/backstack.js";
import { snack, notice } from "../lib/snack.js";
/* GxFt: 태그 · 공유 · 편집 · 더보기 · 올리기 (0.40.7). 번들과는 csrfToken(가져오기), sh.gxBack 으로만 닿는다. 원본은 읽기만 한다. */
export function install() {
  var W = window, D = document;
  function el(t, c, x) { var e = D.createElement(t); if (c) e.className = c; if (x != null) e.textContent = x; return e; }
  function csrf() { return csrfToken || ""; }
  function api(url, method, body) {
    var hd = {};
    if (body) hd["content-type"] = "application/json";
    if (method && method !== "GET") hd["X-CSRF-Token"] = csrf();
    return fetch(url, { method: method || "GET", headers: hd, credentials: "same-origin", body: body ? JSON.stringify(body) : undefined })
      .then(function (r) {
        // 0.82.0: 서버가 준 이유(detail)도 함께 넘긴다 (예: 폴더 이름 바꾸기의 busy / exists)
        if (!r.ok) { var e = new Error("HTTP " + r.status); e.status = r.status; return r.json().catch(function () { return null; }).then(function (b) { e.body = b; throw e; }); }
        return r.status === 204 ? null : r.json();
      });
  }
  /* 0.86.3: 알림은 스낵바 하나로 */
  function toast(t) { notice(t); }
  /* 겹쳐 뜨는 창. 뒤로가기 한 번에 맨 위 창부터 닫힌다. */
  function layer(title, cls) {
    var back = el("div", "ft-back" + (/ft-upload-full/.test(cls || "") ? " ft-upload-full" : "")), box = el("div", "ft-box " + (cls || "")), head = el("div", "ft-head");
    var full = /ft-upload-full/.test(cls || ""), t = el("b", "", title), x = el("button", "ft-x"); if (!full) x.innerHTML = '<svg viewBox="0 0 24 24" width="20" height="20" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M6 6l12 12M18 6L6 18"/></svg>'; x.type = "button"; x.setAttribute("aria-label", full ? "뒤로" : "닫기");
    if (full) x.innerHTML = '<svg viewBox="0 0 24 24" width="22" height="22" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M15 5l-7 7 7 7"/></svg>';
    head.appendChild(t); head.appendChild(x); box.appendChild(head);
    var body = el("div", "ft-body"); box.appendChild(body); back.appendChild(box); D.body.appendChild(back);
    var drop = null, closed = false, onClose = null;
    function close() {
      if (closed) return; closed = true;
      if (drop) { var d = drop; drop = null; try { d(); } catch (e) {} }
      back.classList.remove("on"); setTimeout(function () { back.remove(); }, 180);
      if (onClose) onClose();
    }
    if (sh.gxBack) drop = sh.gxBack(close);
    x.onclick = function () { if (W.history && drop) W.history.back(); else close(); };
    back.addEventListener("click", function (e) { if (e.target === back) x.onclick(); });
    requestAnimationFrame(function () { back.classList.add("on"); });
    return { box: box, body: body, head: t, close: close, set onClose(f) { onClose = f; } };
  }
  function ask(title, value, ok) {
    var L = layer(title, "ft-small"), inp = el("input", "ft-in"); inp.type = "text"; inp.value = value || ""; inp.maxLength = 100;
    /* 0.82.1: 폴더·태그 이름 칸이 비밀번호(로그인) 칸처럼 뜨지 않게 (자동 완성·비밀번호 관리 앱 제안 끔) */
    inp.name = "gx-item-name"; inp.autocomplete = "off"; inp.spellcheck = false; inp.enterKeyHint = "done";
    ["autocapitalize:off", "autocorrect:off", "data-form-type:other", "data-lpignore:true", "data-1p-ignore:true", "data-bwignore:true"].forEach(function (a) { var k = a.split(":"); inp.setAttribute(k[0], k[1]); });
    var b = el("button", "ft-btn ft-pri", "확인"); b.type = "button";
    function go() { var v = inp.value.trim(); if (!v) return; L.close(); ok(v); }
    b.onclick = go; inp.onkeydown = function (e) { if (e.key === "Enter") go(); };
    L.body.appendChild(inp); L.body.appendChild(b); setTimeout(function () { inp.focus(); inp.select(); }, 200);
  }
  function sure(title, msg, label, ok) {
    var L = layer(title, "ft-small"); L.body.appendChild(el("p", "ft-note", msg));
    var b = el("button", "ft-btn ft-danger", label); b.type = "button";
    b.onclick = function () { L.close(); ok(); }; L.body.appendChild(b);
  }
  function fname(id, ext) { return "photo-" + id.slice(0, 8) + (ext || ""); }

  /* ---------- 태그 ---------- */
  var T = {};
  sh.gxTg = {};
  function tagsOf(id) { return api("/api/tags/asset/" + id).then(function (r) { sh.gxTg[id] = r.tags.slice(); return r.tags; }); }
  T.tags = function (item, cur, done) {
    var id = item.id, L = layer("태그"), list = (cur || []).slice(), all = [];
    var chips = el("div", "ft-chips"), inp = el("input", "ft-in"), sug = el("div", "ft-chips ft-sug"), st = el("p", "ft-note");
    inp.type = "text"; inp.placeholder = "태그 이름을 입력하고 Enter"; inp.maxLength = 100;
    L.body.appendChild(chips); L.body.appendChild(inp); L.body.appendChild(sug); L.body.appendChild(st);
    var saving = 0;
    function save() {
      var mine = ++saving;
      return api("/api/tags/asset/" + id, "PUT", { tags: list }).then(function (r) {
        if (mine !== saving) return; list = r.tags; sh.gxTg[id] = list.slice(); draw(); if (done) done(list);
      }).catch(function () { st.textContent = "저장하지 못했어요. 다시 시도해 주세요."; });
    }
    function has(n) { return list.some(function (x) { return x.toLowerCase() === n.toLowerCase(); }); }
    function add(n) { n = n.trim().replace(/^#/, ""); if (!n || has(n)) return; list.push(n); inp.value = ""; draw(); save(); }
    function draw() {
      chips.textContent = "";
      list.forEach(function (n) {
        var c = el("button", "ft-chip on", "#" + n + "  ✕"); c.type = "button";
        c.onclick = function () { list = list.filter(function (x) { return x !== n; }); draw(); save(); }; chips.appendChild(c);
      });
      if (!list.length) chips.appendChild(el("span", "ft-note", "아직 태그가 없어요."));
      sug.textContent = "";
      var q = inp.value.trim().toLowerCase().replace(/^#/, "");
      all.filter(function (t) { return !has(t.name) && (!q || t.name.toLowerCase().indexOf(q) >= 0); }).slice(0, 12).forEach(function (t) {
        var c = el("button", "ft-chip", "#" + t.name); c.type = "button"; c.onclick = function () { add(t.name); }; sug.appendChild(c);
      });
    }
    inp.oninput = draw; inp.onkeydown = function (e) { if (e.key === "Enter") { e.preventDefault(); add(inp.value); } };
    draw();
    api("/api/tags").then(function (r) { all = r.tags; draw(); }).catch(function () {});
    if (!cur) tagsOf(id).then(function (t) { list = t; draw(); }).catch(function () {});
  };
  T.renameTag = function (name, done) { ask("태그 이름 바꾸기", name, function (v) { api("/api/tags/rename", "POST", { from: name, to: v }).then(function () { done(v); }).catch(function () { toast("이름을 바꾸지 못했어요"); }); }); };
  T.deleteTag = function (name, done) {
    sure("태그 지우기", "#" + name + " 태그를 모든 사진에서 떼요. 사진 자체는 그대로예요.", "지우기", function () {
      api("/api/tags?name=" + encodeURIComponent(name), "DELETE").then(function () { done(); }).catch(function () { toast("지우지 못했어요"); });
    });
  };

  /* ---------- 원본 가져오기 / 공유 / 저장 ---------- */
  /* 공유는 브라우저가 "손가락을 댄 직후 몇 초" 안에서만 열어 준다 (기다려 달라고 늘릴 수 없는 브라우저 규칙).
     그래서 사진을 크게 보고 잠깐 머물면 원본을 미리 받아 둔다. 공유를 누르는 순간 이미 있으면 기다림 없이 바로 열린다.
     데이터 절약 모드는 받지 않고, 셀룰러에서는 8MB, 그 외 40MB 까지만 미리 받는다. */
  var pre = new Map();
  function original(item) {
    var hit = pre.get(item.id); if (hit) return hit.p;
    return fetchOriginal(item.id, null);
  }
  function fetchOriginal(id, limit, signal) {
    return fetch("/api/assets/" + id + "/original", { credentials: "same-origin", signal: signal }).then(function (r) {
      if (!r.ok) throw new Error("HTTP " + r.status);
      var n = +r.headers.get("content-length") || 0;
      if (limit && n > limit) { try { r.body && r.body.cancel(); } catch (e) {} throw new Error("big"); }
      var ct = (r.headers.get("content-type") || "").split(";")[0];
      return r.blob().then(function (b) { return { blob: b, type: ct || b.type }; });
    });
  }
  function prefetch(id) {
    if (pre.has(id)) return;
    var cn = navigator.connection || {}, lim = cn.saveData ? 0 : (cn.type === "cellular" ? 8 : 40) * 1048576;
    if (!lim) return;
    var ac = new AbortController(), p = fetchOriginal(id, lim, ac.signal);
    pre.set(id, { p: p, ac: ac });
    p.catch(function () { pre.delete(id); });
    while (pre.size > 3) { var k = pre.keys().next().value, e = pre.get(k); pre.delete(k); try { e.ac.abort(); } catch (x) {} }
  }
  (function watch() {
    var cur = null, since = 0;
    setInterval(function () {
      var r = D.querySelector(".bx-root"); if (!r || D.hidden) { cur = null; return; }
      var rr = r.getBoundingClientRect(), best = null, bd = 1e9;
      r.querySelectorAll(".bx-pane").forEach(function (p) { var d = Math.abs(p.getBoundingClientRect().left - rr.left); if (d < bd) { bd = d; best = p; } });
      if (!best || bd > 4 || best.querySelector("video")) { cur = null; return; }
      var im = best.querySelector(".bx-zm img"), m = im && /\/assets\/([0-9a-f-]{36})\//.exec(im.currentSrc || im.src || "");
      var id = m && m[1];
      if (id !== cur) { cur = id; since = Date.now(); return; }
      if (id && Date.now() - since > 1500) prefetch(id);
    }, 600);
  })();
  var EXT = { "image/jpeg": ".jpg", "image/png": ".png", "image/webp": ".webp", "image/heic": ".heic", "image/heif": ".heif", "image/gif": ".gif", "video/mp4": ".mp4", "video/quicktime": ".mov" };
  function saveBlob(blob, name) {
    var a = el("a"), u = URL.createObjectURL(blob); a.href = u; a.download = name; D.body.appendChild(a); a.click(); a.remove();
    setTimeout(function () { URL.revokeObjectURL(u); }, 30000);
  }
  function dlOne(url) { var a = el("a"); a.href = url; a.download = ""; a.style.display = "none"; D.body.appendChild(a); a.click(); a.remove(); }
  function wait(ms) { return new Promise(function (r) { setTimeout(r, ms); }); }
  /* 아이폰 라이브 포토: 사진(HEIC)과 짝 MOV 는 따로 저장된 파일이다. 짝 MOV 가 있으면(/motion?dl=1 이 파일명 헤더를 줄 때) 같은 이름으로 함께 받는다.
     안드로이드 모션 포토는 영상이 사진 파일 안에 있어 서버가 파일명을 주지 않으므로 추가로 받지 않는다. */
  function dlPlain(id) {
    var orig = "/api/assets/" + id + "/original?dl=1", mov = "/api/assets/" + id + "/motion?dl=1";
    return fetch(mov, { method: "HEAD", credentials: "same-origin" }).then(function (r) {
      var pair = r.ok && /attachment/i.test(r.headers.get("content-disposition") || "");
      if (pair && liveTarget() === "iphone" && navigator.share) return shareLive([orig, mov], id);
      dlOne(orig);
      if (pair) return wait(450).then(function () { dlOne(mov); return true; });
      return false;
    }).catch(function () { dlOne(orig); return false; });
  }
  /* 받는 기기에 맞는 라이브/모션 포토: 안드로이드(갤럭시)는 영상이 사진 안에 든 모션 포토로, 아이폰·아이패드는 사진(HEIC) + MOV 로 서버가 바꿔 준다.
     이미 그 기기 형식이거나 바꿀 수 없으면 서버가 404 를 주고, 그때는 원본을 그대로 받는다. 데스크톱("pc")은 바꾸지 않고, 짝 MOV 가 따로 있으면 원본 사진 + 원본 MOV 를 같이 받는다. */
  function liveTarget() {
    var ua = navigator.userAgent || "";
    if (/Android/i.test(ua)) return "galaxy";
    if (/iPhone|iPad|iPod/i.test(ua) || (navigator.platform === "MacIntel" && navigator.maxTouchPoints > 1)) return "iphone";
    return "pc";
  }
  /* 0.56.4 아이폰: 사진 + MOV 를 따로 받으면 사파리가 하나만 남기고 '파일' 앱에 넣는다. 두 파일을 받아 공유 창에 "한 번에" 넘겨
     '이미지 저장'을 누르면 사진 앱이 라이브 포토로 합친다. 받는 동안 누른 효과가 끝나 공유 창이 막히면 버튼을 한 번 더 누르게 한다. */
  var MIME = { heic: "image/heic", heif: "image/heif", jpg: "image/jpeg", jpeg: "image/jpeg", png: "image/png", mov: "video/quicktime", mp4: "video/mp4" };
  function fileFrom(url, fallback) {
    return fetch(url, { credentials: "same-origin" }).then(function (r) {
      if (!r.ok) throw new Error("HTTP " + r.status);
      var cd = r.headers.get("content-disposition") || "", m = /filename\*=UTF-8''([^;]+)/i.exec(cd) || /filename="?([^";]+)/i.exec(cd), name = fallback;
      try { if (m) name = decodeURIComponent(m[1]); } catch (e) {}
      var ext = (name.split(".").pop() || "").toLowerCase(), ct = (r.headers.get("content-type") || "").split(";")[0];
      return r.blob().then(function (b) { return new File([b], name, { type: MIME[ext] || ct || b.type }); });
    });
  }
  function shareLive(urls, id) {
    dlProg(0, 0, "라이브 포토를 준비하는 중…");
    return Promise.all(urls.map(function (u, i) { return fileFrom(u, fname(id, i ? ".mov" : ".heic")); })).then(function (files) {
      if (!(navigator.canShare && navigator.canShare({ files: files }))) { files.forEach(function (f) { saveBlob(f, f.name); }); return true; }
      function go() { return navigator.share({ files: files }); }
      return go().then(function () { return "live"; }, function (e) {
        if (e && e.name === "AbortError") return "live";
        var L = layer("라이브 포토 저장", "ft-small"), st = el("p", "ft-note", "준비됐어요. 아래 버튼을 누른 뒤 공유 창에서 '이미지 저장'을 누르면 사진 앱에 라이브 포토로 들어가요.");
        var b = el("button", "ft-btn ft-pri", "저장하기"); b.type = "button";
        b.onclick = function () { go().then(function () { L.close(); }, function (er) { if (er && er.name === "AbortError") L.close(); else toast("공유하지 못했어요"); }); };
        L.body.appendChild(st); L.body.appendChild(b);
        return "live";
      });
    });
  }
  function dlWithPair(id) {
    var t = liveTarget();
    if (!t) return dlPlain(id);
    var base = "/api/assets/" + id + "/convert?target=" + t;
    return fetch(base, { method: "HEAD", credentials: "same-origin" }).then(function (r) {
      if (!r.ok) return dlPlain(id);
      var parts = (r.headers.get("X-Live-Parts") || "still").split(",");
      if (t === "iphone" && parts.indexOf("video") >= 0 && navigator.share) return shareLive([base + "&part=still&dl=1", base + "&part=video&dl=1"], id);
      dlOne(base + "&part=still&dl=1");
      if (parts.indexOf("video") < 0) return "conv";
      return wait(450).then(function () { dlOne(base + "&part=video&dl=1"); return true; });
    }).catch(function () { return dlPlain(id); });
  }
  /* 내려받기 진행 막대: 앱 위쪽(상태 표시줄 아래)에 뜬다. 브라우저에 한 장씩 넘기는 진행(n/전체)을 보여 준다.
     파일 하나하나의 바이트 진행은 브라우저가 쥐고 있어서(<a download>) 웹에서는 읽을 수 없다. 그건 기기의 다운로드 알림에서 본다. */
  var dlBar = null, dlT = 0;
  function dlProg(n, total, msg) {
    if (!dlBar) {
      dlBar = el("div", "ft-dlbar"); dlBar.setAttribute("role", "progressbar");
      dlBar.innerHTML = "<span class='ft-dlt'></span><i><b></b></i>";
      D.body.appendChild(dlBar);
    }
    clearTimeout(dlT);
    dlBar.classList.remove("end"); dlBar.classList.add("on");
    dlBar.querySelector(".ft-dlt").textContent = msg;
    dlBar.querySelector("b").style.width = (total ? Math.round(n / total * 100) : 100) + "%";
    dlBar.classList.toggle("ind", !total);
    dlBar.setAttribute("aria-valuemin", "0"); dlBar.setAttribute("aria-valuemax", String(total || 0)); dlBar.setAttribute("aria-valuenow", String(n));
  }
  function dlEnd(msg) {
    if (!dlBar) return;
    dlBar.querySelector(".ft-dlt").textContent = msg; dlBar.classList.remove("ind"); dlBar.classList.add("end"); dlBar.querySelector("b").style.width = "100%";
    clearTimeout(dlT); dlT = setTimeout(function () { dlBar && dlBar.classList.remove("on"); }, 3200);
  }
  function dlRun(item, done, plain) {
    dlProg(0, 0, "원본을 받는 중…");
    (plain ? dlPlain : dlWithPair)(item.id).then(function (p) {
      dlEnd(p === "live" ? "공유 창에서 '이미지 저장'을 누르면 라이브 포토로 저장돼요" : p === "conv" ? "이 기기에 맞는 모션 포토로 바꿔 받았어요" : p ? "받기 시작: 사진 + 라이브 포토 동영상(.MOV)" : "받기 시작했어요 · 진행은 기기의 다운로드 알림에서 봐요");
      if (done) done();
    }, function () { dlEnd("받지 못했어요"); });
  }
  /* 0.62.0: 라이브/모션 포토는 받을 때 고른다 — 이 기기에 맞는 라이브 포토 / 사진만 / 영상만 */
  function dlVideoOnly(id, done) {
    dlProg(0, 0, "영상을 받는 중…");
    fileFrom("/api/assets/" + id + "/motion?dl=1", fname(id, ".mp4")).then(function (f) {
      var n = f.name; if (!/\.[a-z0-9]{2,4}$/i.test(n)) n = fname(id, f.type === "video/quicktime" ? ".mov" : ".mp4");
      saveBlob(f, n); dlEnd("영상을 받았어요"); if (done) done();
    }, function () { dlEnd("영상을 받지 못했어요"); });
  }
  T.download = function (item, done) {
    fetch("/api/assets/" + item.id + "/motion", { method: "HEAD", credentials: "same-origin" }).then(function (r) { return r.ok; }, function () { return false; }).then(function (live) {
      if (!live) { dlRun(item, done); return; }
      liveMenu(null, function (mode) {
        if (mode === "pair" || mode === "orig") dlRun(item, done, mode === "orig");
        else if (mode === "video") dlVideoOnly(item.id, done);
        else { dlProg(0, 0, "사진을 받는 중…"); dlOne("/api/assets/" + item.id + "/original?dl=1"); setTimeout(function () { dlEnd("사진 받기 시작했어요"); if (done) done(); }, 400); }
      });
    });
  };
  /* 0.86.4: 라이브 포토 받기 방법. 문구는 앱의 받기 창과 같고, 앱에 없는 "원본 그대로"(바꾸지 않고 저장된 파일 그대로)를 더했다 */
  function liveMenu(note, pick) {
    var L = layer("라이브 포토 받기", "ft-small ft-menu"), t = liveTarget();
    if (note) L.body.appendChild(el("p", "ft-note", note));
    function m(label, sub, mode) {
      var b = el("button", "ft-mi"), col = el("span", "ft-mi-c"); b.type = "button";
      col.appendChild(el("span", "", label)); if (sub) col.appendChild(el("small", "ft-mi-s", sub)); b.appendChild(col);
      b.onclick = function () { L.close(); setTimeout(function () { pick(mode); }, 220); }; L.body.appendChild(b);
    }
    m("라이브 포토 (이 기기에 맞게)", t === "iphone" ? "사진 앱에 라이브 포토로 들어가요" : t === "galaxy" ? "이 기기의 모션 포토로 받아요" : "", "pair");
    m("원본 그대로", "변환하지 않고 받은 그대로 받아요", "orig");
    m("사진만", "", "still");
    m("영상만", "", "video");
  }
  /* 여러 장 원본 받기: 브라우저가 한꺼번에 여러 내려받기를 막는 경우가 있어 한 장씩 간격을 두고 시작한다 (처음 한 번 '여러 파일 허용' 확인이 뜰 수 있다).
     모두 브라우저에 넘기고 나면 done(다중선택 해제) 을 부른다. */
  // 0.66.0: 목록에서 이미 알려 준 사진(motion 표시)은 서버에 묻지 않는다. 모르는 사진만 HEAD 로 확인.
  function isLive(id) {
    var k = gxMo.get(id);
    if (k !== undefined) return Promise.resolve(k);
    return fetch("/api/assets/" + id + "/motion", { method: "HEAD", credentials: "same-origin" }).then(function (r) { return r.ok; }, function () { return false; });
  }
  /* 0.63.0: 여러 장에도 라이브 포토가 하나라도 있으면 받기 전에 한 번 묻는다 (이 기기에 맞게 / 사진만 / 영상만). 라이브가 아닌 사진·동영상은 늘 원본 그대로 받는다. */
  function anyLive(ids) {
    return new Promise(function (res) {
      var i = 0, found = false, active = 0;
      function pump() {
        if (found) return;
        while (active < 8 && i < ids.length) {
          (function (id) { active++; isLive(id).then(function (ok) { active--; if (ok && !found) { found = true; res(true); return; } pump(); }); })(ids[i++]);
        }
        if (!active && i >= ids.length && !found) res(false);
      }
      pump();
    });
  }
  function dlMany(ids, done, mode) {
    var total = ids.length, n = 0, live = 0;
    dlProg(0, total, "원본 받는 중 0/" + total.toLocaleString("ko-KR"));
    ids.reduce(function (p, id) {
      return p.then(function () {
        if (mode === "pair") return dlWithPair(id);
        if (mode === "orig") return dlPlain(id);
        return isLive(id).then(function (lv) {
          if (!lv) return dlWithPair(id);
          if (mode === "still") { dlOne("/api/assets/" + id + "/original?dl=1"); return false; }
          return fileFrom("/api/assets/" + id + "/motion?dl=1", fname(id, ".mp4")).then(function (f) {
            var nm = f.name; if (!/\.[a-z0-9]{2,4}$/i.test(nm)) nm = fname(id, f.type === "video/quicktime" ? ".mov" : ".mp4");
            saveBlob(f, nm); return false;
          }, function () { return false; });
        });
      }).then(function (r) { if (r === true) live++; n++; dlProg(n, total, "원본 받는 중 " + n.toLocaleString("ko-KR") + "/" + total.toLocaleString("ko-KR")); return wait(450); });
    }, Promise.resolve()).then(function () {
      dlEnd(total.toLocaleString("ko-KR") + "장 받기 시작했어요" + (live ? " (라이브 포토 " + live + "개는 .MOV 도 함께)" : "") + " · 진행은 기기의 다운로드 알림에서 봐요");
      if (done) done();
    }, function () { dlEnd("받다가 멈췄어요"); });
  }
  T.downloadMany = function (ids, done) {
    if (!ids || !ids.length) return;
    if (ids.length === 1) { T.download({ id: ids[0] }, done); return; }
    dlProg(0, 0, "라이브 포토가 있는지 확인하는 중…");
    anyLive(ids).then(function (has) {
      if (dlBar) dlBar.classList.remove("on");
      if (!has) { dlMany(ids, done, "pair"); return; }
      liveMenu("고른 사진에 라이브 포토가 있어요. 라이브 포토만 어떻게 받을지 골라 주세요.", function (mode) { dlMany(ids, done, mode); });
    });
  };
  /* 0.63.0: 여러 장 선택에서 즐겨찾기 담기/빼기, 태그 달기를 한 번에 */
  function favMany(ids, on, done) {
    var n = 0, bad = 0, i = 0, total = ids.length;
    dlProg(0, total, (on ? "즐겨찾기에 담는 중 " : "즐겨찾기에서 빼는 중 ") + "0/" + total.toLocaleString("ko-KR"));
    function worker() {
      if (i >= ids.length) return Promise.resolve();
      var id = ids[i++];
      return api("/api/favorites/" + id, on ? "PUT" : "DELETE").catch(function () { bad++; }).then(function () { n++; dlProg(n, total, (on ? "즐겨찾기에 담는 중 " : "즐겨찾기에서 빼는 중 ") + n.toLocaleString("ko-KR") + "/" + total.toLocaleString("ko-KR")); return worker(); });
    }
    Promise.all([worker(), worker(), worker(), worker()]).then(function () {
      dlEnd((total - bad).toLocaleString("ko-KR") + "장을 즐겨찾기" + (on ? "에 담았어요" : "에서 뺐어요") + (bad ? " (" + bad + "장은 실패)" : ""));
      ids.forEach(function (x) { on ? gxFavS.ids.add(x) : gxFavS.ids.delete(x); }); gxFavN();
      try { W.dispatchEvent(new CustomEvent("gx:refresh")); } catch (e) {}
      if (done) done();
    });
  }
  T.tagMany = function (ids, done) {
    var L = layer("태그 달기", "ft-small"), inp = el("input", "ft-in"), sug = el("div", "ft-chips ft-sug"), st = el("p", "ft-note", ids.length.toLocaleString("ko-KR") + "장에 태그를 달아요");
    inp.type = "text"; inp.placeholder = "태그 이름을 입력하고 Enter"; inp.maxLength = 100;
    L.body.appendChild(st); L.body.appendChild(inp); L.body.appendChild(sug);
    function apply(name) {
      name = String(name || "").trim().replace(/^#/, ""); if (!name) return;
      st.textContent = "태그를 다는 중…";
      api("/api/tags/bulk", "POST", { asset_ids: ids, add: [name] }).then(function () { L.close(); toast("#" + name + " 태그를 " + ids.length.toLocaleString("ko-KR") + "장에 달았어요"); try { W.dispatchEvent(new CustomEvent("gx:refresh")); } catch (e) {} if (done) done(); }, function () { st.textContent = "달지 못했어요. 다시 시도해 주세요."; });
    }
    inp.onkeydown = function (e) { if (e.key === "Enter") apply(inp.value); };
    api("/api/tags").then(function (r) { (r.tags || []).forEach(function (t) { var c = el("button", "ft-chip", "#" + t.name); c.type = "button"; c.onclick = function () { apply(t.name); }; sug.appendChild(c); }); }).catch(function () {});
    setTimeout(function () { inp.focus(); }, 250);
  };
  /* 여러 장 선택의 ⋮ 메뉴 (0.69.1): 사진·앨범·폴더 어디서든 같은 메뉴. pre = 호출한 쪽이 넣는 앞쪽 항목, 화면 전용 항목은 sh.gxSelExtra() 가 뒤에 붙인다.
     항목 = { label, f, icon, danger } 이고 왼쪽에 아이콘이 붙는다. */
  var MI = {
    album: "M5 7a3 3 0 0 1 3-3h6M5 7v10a3 3 0 0 0 3 3h11v-7M5 17a3 3 0 0 1 3-3h11M18 2.5v6M15 5.5h6",
    all: "M4 7a3 3 0 0 1 3-3h10a3 3 0 0 1 3 3v10a3 3 0 0 1-3 3H7a3 3 0 0 1-3-3zM8 12.2l3 3 5-6",
    down: "M12 4v11M7 11l5 5 5-5M5 20h14",
    link: "M10 14a4 4 0 0 0 5.7 0l3-3a4 4 0 0 0-5.7-5.7l-1 1M14 10a4 4 0 0 0-5.7 0l-3 3a4 4 0 0 0 5.7 5.7l1-1",
    star: "M12 3.5l2.6 5.4 5.9.8-4.3 4.1 1 5.9L12 16.9 6.8 19.7l1-5.9L3.5 9.7l5.9-.8z",
    starOff: "M12 3.5l2.6 5.4 5.9.8-4.3 4.1 1 5.9L12 16.9 6.8 19.7l1-5.9L3.5 9.7l5.9-.8zM4 4l16 16",
    tag: "M3 12V4h8l10 10-8 8zM7.5 8.5h.01",
    minus: "M12 3.5a8.5 8.5 0 1 0 0 17 8.5 8.5 0 0 0 0-17zM8 12h8",
    trash: "M4 7h16M10 11v6M14 11v6M6 7l1 12a2 2 0 0 0 2 2h6a2 2 0 0 0 2-2l1-12M9 7V4h6v3",
    move: "M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2zM10 13h6M13 10l3 3-3 3",
    rename: "M4 20h4L19 9l-4-4L4 16zM13.5 6.5l4 4",
    live: "M12 9a3 3 0 1 0 0 6 3 3 0 0 0 0-6zM12 5.5a6.5 6.5 0 1 0 0 13 6.5 6.5 0 0 0 0-13zM12 2h.01M12 22h.01M2 12h.01M22 12h.01M5 5h.01M19 19h.01M5 19h.01M19 5h.01"
  };
  T.menuIcon = function (k) { return MI[k] || MI.all; };
  T.moreMany = function (ids, done, pre) {
    var ready = gxFavS.loaded ? Promise.resolve() : api("/api/favorites/ids").then(function (r) { gxFavS.ids = new Set(r.ids || []); gxFavS.loaded = true; }).catch(function () {});
    ready.then(function () { moreManyShow(ids, done, pre); });
  };
  function moreManyShow(ids, done, pre) {
    var L = layer(ids.length.toLocaleString("ko-KR") + "장 선택", "ft-small ft-menu");
    function m(label, f, icon, danger) {
      var b = el("button", "ft-mi" + (danger ? " ft-mi-d" : "")); b.type = "button";
      var ic = D.createElementNS("http://www.w3.org/2000/svg", "svg");
      ic.setAttribute("viewBox", "0 0 24 24"); ic.setAttribute("width", "22"); ic.setAttribute("height", "22"); ic.setAttribute("fill", "none"); ic.setAttribute("stroke", "currentColor");
      ic.setAttribute("stroke-width", "1.9"); ic.setAttribute("stroke-linecap", "round"); ic.setAttribute("stroke-linejoin", "round"); ic.setAttribute("aria-hidden", "true"); ic.setAttribute("class", "ft-mi-i");
      var pth = D.createElementNS("http://www.w3.org/2000/svg", "path"); pth.setAttribute("d", MI[icon] || MI.all); ic.appendChild(pth);
      b.appendChild(ic); b.appendChild(el("span", "", label));
      b.onclick = function () { L.close(); setTimeout(f, 220); }; L.body.appendChild(b);
    }
    (pre || []).forEach(function (x) { m(x.label, x.f, x.icon); });
    /* 즐겨찾기는 한 줄만: 선택한 사진이 모두 즐겨찾기에 있으면 "빼기", 모두 없거나 일부만 있으면 "담기" */
    var allFav = ids.length > 0 && ids.every(function (x) { return gxFavS.ids.has(x); });
    if (allFav) m("즐겨찾기에서 빼기", function () { favMany(ids, false, done); }, "starOff");
    else m("즐겨찾기에 담기", function () { favMany(ids, true, done); }, "star");
    m("태그 달기", function () { T.tagMany(ids, done); }, "tag");
    var ex = sh.gxSelExtra ? sh.gxSelExtra() : [];
    (ex || []).forEach(function (x) { m(x.label, function () { x.f(ids, done); }, x.icon, x.danger); });
    /* 0.82.0: 폴더로 옮기기 (올릴 폴더 고르기 창으로 고른다) */
    m("폴더로 옮기기", function () { moveMany(ids, done); }, "move");
    m("라이브 포토 변환", function () { convertMany(ids, done); }, "live");
    /* 0.80.0: 삭제. 고른 사진이 든 폴더 중 하나라도 쓸 수 없으면 회색 + "삭제 권한이 없습니다". 확인하는 동안도 누를 수 없다. */
    m("삭제", function () { delMany(ids, done); }, "trash", true);
    var row = L.body.lastChild, sub = el("small", "ft-mi-s", "확인하는 중…"), lab = row.lastChild;
    var col = el("span", "ft-mi-c"); row.replaceChild(col, lab); col.appendChild(lab); col.appendChild(sub);
    row.disabled = true; row.classList.add("ft-mi-off");
    api("/api/assets/delete/check", "POST", { ids: ids }).then(function (r) {
      if (r && r.ok) {
        row.disabled = false; row.classList.remove("ft-mi-off");
        if (r.unknown_write) sub.textContent = "권한을 확인하지 못한 폴더가 있어요. 지울 때 NAS가 다시 확인해요"; else sub.remove();
      } else sub.textContent = r && r.disabled ? "삭제가 꺼져 있어요 (관리자 설정)" : r && r.read_only_mount ? "읽기 전용으로 연결된 폴더라 삭제할 수 없어요" : r && r.denied ? "삭제 권한이 없습니다" : "삭제할 수 없는 사진이 있어요" + unkText(r);
      /* 판정 근거(진단): 메뉴 아래 작은 링크로 본다. 0.82.1: 지울 수 없거나 권한을 확인하지 못했을 때만 */
      if (r && r.ok && !r.unknown_write) return;
      var why = el("button", "ft-mi-why", "권한 판정 보기"); why.type = "button";
      why.onclick = function () { var D2 = layer("삭제 권한 판정", "ft-small"), pre = el("pre", "ft-pk-pre", JSON.stringify(r, null, 1)); D2.body.appendChild(pre); };
      L.body.appendChild(why);
    }).catch(function () { sub.textContent = "삭제 권한을 확인하지 못했어요"; });
  }
  /* 0.81.0: 폴더 칸을 길게 누르면 폴더 메뉴: 이 안에 새 폴더, 폴더 삭제.
     폴더 삭제 안전장치: 맨 위 폴더·읽기 전용(:ro)·쓰기 권한 없음·사진 외 파일·링크·색인 안 된 사진이 있으면 회색 + 이유. 확인 창에 사진 수를 보여 주고, 그 수가 그 사이 바뀌면 서버가 거절한다. */
  var FREASON = { top: "맨 위 사진 폴더는 지울 수 없어요", read_only_mount: "읽기 전용으로 연결된 폴더라 삭제할 수 없어요", denied: "삭제 권한이 없습니다", unknown_write: "쓰기 권한을 확인하지 못해 지울 수 없어요", other_files: "사진·동영상이 아닌 파일이 있어 지울 수 없어요", links: "바로가기(링크)가 있어 지울 수 없어요", not_indexed: "아직 색인되지 않은 사진이 있어요. 잠시 뒤 다시 해 주세요", too_many: "파일이 너무 많아 앱에서는 지울 수 없어요", not_found: "폴더를 찾지 못했어요" };
  function menuRow(L, label, icon, danger, f) {
    var b = el("button", "ft-mi" + (danger ? " ft-mi-d" : "")); b.type = "button";
    var ic = D.createElementNS("http://www.w3.org/2000/svg", "svg");
    ic.setAttribute("viewBox", "0 0 24 24"); ic.setAttribute("width", "22"); ic.setAttribute("height", "22"); ic.setAttribute("fill", "none"); ic.setAttribute("stroke", "currentColor");
    ic.setAttribute("stroke-width", "1.9"); ic.setAttribute("stroke-linecap", "round"); ic.setAttribute("stroke-linejoin", "round"); ic.setAttribute("aria-hidden", "true"); ic.setAttribute("class", "ft-mi-i");
    var pth = D.createElementNS("http://www.w3.org/2000/svg", "path"); pth.setAttribute("d", icon); ic.appendChild(pth);
    var col = el("span", "ft-mi-c"); col.appendChild(el("span", "", label));
    b.appendChild(ic); b.appendChild(col); b.onclick = f; L.body.appendChild(b); b._col = col; return b;
  }
  /* 0.82.0: 폴더 이름 바꾸기. 지우기와 같은 막음(맨 위 폴더, 읽기 전용 연결, 쓰기 권한 없음)이면 회색 + 이유 */
  var RREASON = { top: "맨 위 사진 폴더는 이름을 바꿀 수 없어요", read_only_mount: "읽기 전용으로 연결된 폴더라 바꿀 수 없어요", denied: "이름을 바꿀 권한이 없습니다", not_found: "폴더를 찾지 못했어요" };
  T.folderMenu = function (id, name) {
    id = +id; if (!id) return;
    var L = layer(name || "폴더", "ft-small ft-menu");
    var ren = menuRow(L, "이름 바꾸기", MI.rename, false, function () {
      L.close();
      setTimeout(function () { ask("폴더 이름 바꾸기", name || "", function (nm) {
        if (nm === name) return;
        api("/api/folders/rename", "POST", { folder_id: id, name: nm }).then(function () { toast("“" + nm + "”(으)로 이름을 바꿨어요"); try { W.dispatchEvent(new CustomEvent("gx:refresh", { detail: { tl: true } })); } catch (e) {} })
          .catch(function (e) { var w = e && e.body && e.body.detail; toast(e && e.status === 409 ? (w === "busy" ? "이 폴더는 다른 작업 중이에요. 잠시 뒤 다시 해 주세요" : "같은 이름의 폴더가 있어요") : e && e.status === 422 ? "쓸 수 없는 이름이에요" : e && e.status === 403 ? (RREASON[w] || "이름을 바꿀 권한이 없습니다") : "이름을 바꾸지 못했어요"); });
      }); }, 220);
    });
    var rsub = el("small", "ft-mi-s", "확인하는 중…"); ren._col.appendChild(rsub); ren.disabled = true; ren.classList.add("ft-mi-off");
    menuRow(L, "이 안에 새 폴더", "M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z M12 10v6 M9 13h6", false, function () {
      L.close();
      setTimeout(function () { ask("새 폴더 이름", "", function (nm) {
        api("/api/folders/create", "POST", { parent_id: id, name: nm }).then(function () { toast("“" + nm + "” 폴더를 만들었어요"); try { W.dispatchEvent(new CustomEvent("gx:refresh")); } catch (e) {} })
          .catch(function (e) { toast(e && e.status === 409 ? "같은 이름의 폴더가 있어요" : e && e.status === 422 ? "쓸 수 없는 이름이에요" : e && e.status === 403 ? "이 폴더에는 만들 권한이 없어요" : "폴더를 만들지 못했어요"); });
      }); }, 220);
    });
    var res = null;
    var del = menuRow(L, "폴더 삭제", MI.trash, true, function () {
      if (!res || !res.ok) return;
      L.close();
      var n = res.media;
      setTimeout(function () { sure("“" + (name || "폴더") + "” 삭제", "이 폴더와 안의 사진·동영상 " + n.toLocaleString("ko-KR") + "개를 지워요. 시놀로지 폴더는 휴지통이 켜져 있으면 휴지통으로, library 는 내 폴더의 #recycle 로 옮겨요.", "폴더 삭제", function () {
        api("/api/folders/delete", "POST", { folder_id: id, media: n }).then(function () {
          toast("“" + (name || "폴더") + "” 폴더를 삭제했어요"); try { W.dispatchEvent(new CustomEvent("gx:refresh", { detail: { tl: true } })); } catch (e) {}
        }).catch(function (e) { toast(e && e.status === 403 ? "삭제 권한이 없습니다. 아무것도 지우지 않았어요" : e && e.status === 409 ? "그 사이 폴더 내용이 바뀌어 지우지 않았어요" : "폴더를 지우지 못했어요"); });
      }); }, 220);
    });
    var sub = el("small", "ft-mi-s", "확인하는 중…"); del._col.appendChild(sub); del.disabled = true; del.classList.add("ft-mi-off");
    api("/api/folders/delete/check", "POST", { folder_id: id }).then(function (r) {
      res = r;
      if (RREASON[r.reason]) rsub.textContent = RREASON[r.reason]; else { ren.disabled = false; ren.classList.remove("ft-mi-off"); rsub.remove(); }
      if (r.ok) { del.disabled = false; del.classList.remove("ft-mi-off"); sub.textContent = "사진·동영상 " + (r.media || 0).toLocaleString("ko-KR") + "개"; }
      else sub.textContent = FREASON[r.reason] || "삭제할 수 없어요";
      if (r.ok && !RREASON[r.reason]) return; /* 0.82.1: 문제가 있을 때만 판정 근거 링크 */
      var why = el("button", "ft-mi-why", "판정 근거 보기"); why.type = "button";
      why.onclick = function () { var D2 = layer("폴더 삭제 판정", "ft-small"); var pre = el("pre", "ft-pk-pre", JSON.stringify(r, null, 1)); D2.body.appendChild(pre); };
      L.body.appendChild(why);
    }).catch(function () { sub.textContent = "확인하지 못했어요"; ren.disabled = false; ren.classList.remove("ft-mi-off"); rsub.remove(); });
  };
  W.addEventListener("gx:lp", function (e) { var x = e.detail || {}; if (x.kind === "folder") T.folderMenu(x.id, x.name); });
  /* 0.82.0: 고른 사진을 다른 폴더로 옮기기. 먼저 서버가 모두 옮길 수 있는지 보고(권한·읽기 전용·같은 이름), 하나라도 안 되면 아무것도 옮기지 않는다. */
  function moveMany(ids, done) {
    if (!ids || !ids.length) return;
    ids = ids.slice();
    if (ids.length > 500) { toast("한 번에 500장까지 옮길 수 있어요"); return; }
    var n = ids.length.toLocaleString("ko-KR");
    T.pickFolder(null, function (d) {
      if (!d || !d.id) return;
      api("/api/assets/move/check", "POST", { ids: ids, folder_id: d.id }).then(function (r) {
        if (!r || !r.ok) {
          toast(!r ? "옮길 수 없어요" : r.read_only_mount ? "읽기 전용으로 연결된 폴더의 사진이 있어 옮길 수 없어요" : r.denied ? "옮길 권한이 없는 사진이 있어요" : r.dest_denied ? "그 폴더에는 쓸 권한이 없어요" : r.same_folder ? "이미 그 폴더에 있는 사진이 있어요" : r.conflict_count ? "그 폴더에 같은 이름이 있어요: " + r.conflicts.join(", ") + (r.conflict_count > r.conflicts.length ? " 등" : "") : "옮길 수 없는 사진이 섞여 있어요");
          return;
        }
        sure(n + "장 옮기기", "“" + d.path + "” 폴더로 옮겨요. 시놀로지 폴더와 library 사이는 복사한 뒤 원본을 지워요(시놀로지는 휴지통이 켜져 있으면 휴지통으로, library 는 내 폴더의 #recycle 로). 라이브 포토의 영상도 함께 옮겨요.", "옮기기", function () {
          dlProg(0, 1, n + "장 옮기는 중…");
          api("/api/assets/move", "POST", { ids: ids, folder_id: d.id }).then(function (r) {
            var k = r.moved || 0, left = r.skipped || 0;
            var why = { denied: "권한이 없어", session: "로그인이 끝나", exists: "같은 이름이 생겨", copied: "복사는 했지만 원본을 지우지 못해", failed: "오류로" }[r.stopped] || "";
            dlEnd(k.toLocaleString("ko-KR") + "장을 옮겼어요" + (left ? ". " + why + " 멈췄고, 나머지 " + left.toLocaleString("ko-KR") + "장은 옮기지 않았어요" : ""));
            try { W.dispatchEvent(new CustomEvent("gx:refresh", { detail: { tl: true } })); } catch (e) {}
            if (done) done();
          }).catch(function (e) { dlEnd(e && e.status === 403 ? "옮길 권한이 없습니다. 아무것도 옮기지 않았어요" : e && e.status === 409 ? "옮길 수 없는 사진이 섞여 있어 아무것도 옮기지 않았어요" : "옮기지 못했어요"); });
        });
      }).catch(function () { toast("옮길 수 있는지 확인하지 못했어요"); });
    }, { title: "옮길 폴더 고르기", use: "이 폴더로 옮기기" });
  }
  /* 0.85.0 (사용자 요청): 라이브 포토 변환. 어떤 기기에 맞출지 고르고 확인하면, 바꿀 수 있는 사진을 알려 준 뒤 원본을 변환본으로 바꾼다. */
  var CV = [["apple", "아이폰 · Synology Photos", "라이브 포토 (사진 + MOV 두 파일)"], ["android", "갤럭시 · 안드로이드", "모션 포토 (영상이 든 사진 한 파일)"]];
  var CVSKIP = { already: "이미 그 형식", not_motion: "모션·라이브 포토가 아님", format: "HEIC·JPEG 가 아님", too_big: "너무 큼", name_taken: "같은 이름의 MOV 가 있음" };
  function convertMany(ids, done) {
    if (!ids || !ids.length) return;
    ids = ids.slice();
    var L = layer("라이브 포토 변환", "ft-small ft-cv"), pick = "", list = el("div", "ft-cv-l"), go = el("button", "ft-btn ft-pri", "확인"), note = el("p", "ft-note", "어떤 기기에 맞게 바꿀까요?");
    list.setAttribute("role", "radiogroup"); go.type = "button"; go.disabled = true;
    CV.forEach(function (c) {
      var b = el("button", "ft-cv-o"); b.type = "button"; b.setAttribute("role", "radio"); b.setAttribute("aria-checked", "false");
      b.appendChild(el("i")); var tx = el("span"); tx.appendChild(el("b", "", c[1])); tx.appendChild(el("small", "", c[2])); b.appendChild(tx);
      b.onclick = function () { pick = c[0]; go.disabled = false; Array.prototype.forEach.call(list.children, function (x) { x.setAttribute("aria-checked", String(x === b)); }); };
      list.appendChild(b);
    });
    L.body.appendChild(note); L.body.appendChild(list); L.body.appendChild(go);
    go.onclick = function () {
      go.disabled = true; go.textContent = "확인하는 중…";
      api("/api/assets/live/check", "POST", { ids: ids, target: pick }).then(function (r) {
        var sk = Object.keys(r.skipped || {}).map(function (k) { return (CVSKIP[k] || k) + " " + r.skipped[k] + "장"; });
        if (r.missing) sk.push("찾을 수 없음 " + r.missing + "장");
        list.remove(); go.remove();
        if (!r.ok) {
          note.textContent = r.disabled ? "삭제가 꺼져 있어 변환할 수 없어요 (변환은 원본을 바꿔요)." : r.too_many ? "한 번에 " + r.too_many + "장까지 변환할 수 있어요." : r.denied ? "쓰기 권한이 없는 폴더의 사진이 있어요. 아무것도 바꾸지 않았어요." : "변환할 수 있는 사진이 없어요" + (sk.length ? " (" + sk.join(", ") + ")" : "") + ".";
          return;
        }
        var n = r.ids.length;
        note.textContent = n + "장을 변환해요" + (sk.length ? " · 제외: " + sk.join(", ") : "") + ".";
        L.body.appendChild(el("p", "ft-note", "원본은 변환본으로 바뀌어요. 원본은 시놀로지 휴지통(꺼져 있으면 완전히 삭제) 또는 내 폴더의 #recycle 로 가요. 즐겨찾기·태그·앨범은 그대로예요." + (pick === "android" ? " 영상의 소리는 다시 압축돼요." : "")));
        var run = el("button", "ft-btn ft-danger", n + "장 변환 (원본 교체)"); run.type = "button"; L.body.appendChild(run);
        run.onclick = function () {
          L.close(); dlProg(0, 0, n + "장 변환하는 중…");
          api("/api/assets/live", "POST", { ids: r.ids, target: pick, ticket: r.ticket }).then(function (x) {
            var k = x.converted || 0;
            dlEnd(x.stopped === "prepare" ? "변환하지 못해 아무것도 바꾸지 않았어요" + (x.name ? " (" + x.name + ")" : "") : x.stopped === "rename" ? k + "장 변환 뒤 멈췄어요. “" + x.left + "” 의 이름을 바꾸지 못했어요" : x.stopped ? k + "장을 변환하고 멈췄어요. 나머지는 그대로예요" : k + "장을 변환했어요. 목록에 반영되기까지 잠시 걸려요");
            try { W.dispatchEvent(new CustomEvent("gx:refresh", { detail: { tl: true } })); } catch (e) {}
            if (done) done();
          }).catch(function (e) {
            var why = e && e.body && e.body.detail;
            dlEnd(e && e.status === 403 ? (/^confirmation/.test(why) ? "확인이 오래되어 아무것도 바꾸지 않았어요. 다시 해 주세요" : "권한이 없어 아무것도 바꾸지 않았어요") : e && e.status === 409 ? "그 사이 사진이 바뀌어 아무것도 바꾸지 않았어요" : "응답을 받지 못했어요. 잠시 뒤 새로 고쳐 확인해 주세요");
          });
        };
      }).catch(function () { note.textContent = "변환할 수 있는지 확인하지 못했어요."; go.textContent = "확인"; go.disabled = false; });
    };
  }
  function delMany(ids, done) {
    if (!ids || !ids.length) return; // 빈 선택은 아무 일도 하지 않는다 (서버도 빈 목록을 거절한다)
    ids = ids.slice();
    var n = ids.length.toLocaleString("ko-KR");
    sure(n + "장 삭제", "NAS에서 파일을 지워요. 시놀로지 폴더는 휴지통이 켜져 있으면 휴지통으로, 앱 폴더는 내 폴더의 #recycle 로 옮겨요. 라이브 포토의 영상도 함께 지워요.", "삭제", function () {
      dlProg(0, 1, n + "장 확인하는 중…");
      /* 0.82.4: 지우기 직전에 한 번 더 확인하고(DSM 쓰기 권한), 서버가 주는 확인표가 있어야만 지운다. 확인표는 이 사진들 전용이고 2분 안에 한 번만 쓸 수 있다 */
      api("/api/assets/delete/check", "POST", { ids: ids }).then(function (c) {
        if (!c || !c.ok) {
          dlEnd(c && c.disabled ? "삭제가 꺼져 있어요. 아무것도 지우지 않았어요" : c && c.denied ? "삭제 권한이 없는 사진이 있어요. 아무것도 지우지 않았어요" : "지울 수 없는 사진이 섞여 있어 아무것도 지우지 않았어요" + unkText(c));
          return null;
        }
        dlProg(0, 1, n + "장 지우는 중…");
        return api("/api/assets/delete", "POST", { ids: ids, ticket: c.ticket });
      }).then(function (r) {
        if (!r) return;
        var d = r.deleted || 0, left = r.skipped || 0;
        var why = { denied: "권한이 없어", changed: "파일이 바뀌어", session: "로그인이 끝나", failed: "오류로" }[r.stopped] || "";
        dlEnd(d.toLocaleString("ko-KR") + "장을 삭제했어요" + (left ? ". " + why + " 멈췄고, 나머지 " + left.toLocaleString("ko-KR") + "장은 지우지 않았어요" : ""));
        try { W.dispatchEvent(new CustomEvent("gx:refresh", { detail: { tl: true } })); } catch (e) {}
        if (done) done();
      }).catch(function (e) {
        var why = e && e.body && e.body.detail;
        dlEnd(e && e.status === 403 ? (/^confirmation/.test(why) ? "확인이 오래되었거나 맞지 않아 아무것도 지우지 않았어요. 다시 눌러 주세요" : why === "deletion disabled" ? "삭제가 꺼져 있어요. 아무것도 지우지 않았어요" : "삭제 권한이 없습니다. 아무것도 지우지 않았어요")
          : e && e.status === 409 ? (why === "files changed" ? "파일이 바뀐 사진이 있어 아무것도 지우지 않았어요. 새로 고친 뒤 다시 해 주세요" : why === "already deleting" ? "같은 사진을 이미 지우는 중이에요. 잠시 뒤에 다시 해 주세요" : "지울 수 없는 사진이 섞여 있어 아무것도 지우지 않았어요 (서버가 지울 사진을 다시 찾지 못했어요)")
          : e && e.status === 502 ? "파일을 확인하지 못해 아무것도 지우지 않았어요" : "삭제하지 못했어요");
      });
    });
  }
  /* 0.82.6: 지울 수 없는 사진이 섞였을 때 까닭을 말한다 (서버 check 의 unknown_why / unknown_names). 예전에는 "섞여 있어요" 뿐이라 까닭을 알 수 없었다. */
  var UNK = { not_found: "목록에서 사라졌거나 사진이 아닌", folder: "볼 수 없는 폴더의", source: "NAS 경로를 모르는 폴더의", size: "크기 정보가 없는", name: "이름에 쓸 수 없는 글자가 든" };
  function unkText(c) {
    var w = c && c.unknown_why; if (!w) return "";
    var t = Object.keys(w).map(function (k) { return (UNK[k] || k) + " 사진 " + w[k] + "장"; }).join(", ");
    var n = (c.unknown_names || []).map(function (x) { return x.name; }).filter(Boolean).slice(0, 2).join(", ");
    return " (" + t + (n ? ": " + n + (c.unknown > 2 ? " 등" : "") : "") + ")";
  }
  /* 0.81.0: 설정 > 저장공간 절약에서 고른 사진 지우기. 먼저 권한·읽기 전용을 확인하고, 하나라도 안 되면 아무것도 지우지 않는다. */
  T.delChecked = function (ids, done) {
    if (!ids || !ids.length) return;
    if (ids.length > 20000) { toast("한 번에 20000장까지 지울 수 있어요"); return; }
    api("/api/assets/delete/check", "POST", { ids: ids }).then(function (r) {
      if (r && r.ok) delMany(ids, done);
      else toast(r && r.read_only_mount ? "읽기 전용으로 연결된 폴더의 사진이 있어 지울 수 없어요" : r && r.denied ? "삭제 권한이 없는 사진이 있어요" : "지울 수 없는 사진이 섞여 있어요" + unkText(r));
    }).catch(function () { toast("삭제 권한을 확인하지 못했어요"); });
  };
  function shareFile(blob, name, type) {
    var f = new File([blob], name, { type: type });
    if (navigator.canShare && navigator.canShare({ files: [f] })) return navigator.share({ files: [f] });
    saveBlob(blob, name); toast("이 기기는 바로 공유를 지원하지 않아 파일로 저장했어요"); return Promise.resolve();
  }
  var SHARE_GESTURE_MS = 3500;
  function shareErr(e) { return "공유하지 못했어요" + (e && e.name ? " (" + e.name + ")" : ""); }
  T.share = function (item) {
    var t0 = Date.now(), L = layer("공유", "ft-small"), st = el("p", "ft-note", "원본을 불러오는 중…");
    L.body.appendChild(st);
    var maxMB = 2048; // 0.56.4: 200MB 제한을 2GB 로 (큰 동영상 공유)
    original(item).then(function (o) {
      if (o.blob.size > maxMB * 1048576) { st.textContent = "파일이 커서(" + Math.round(o.blob.size / 1048576) + "MB) 앱으로 바로 공유할 수 없어요. 원본 받기를 쓰세요."; return; }
      var name = fname(item.id, EXT[o.type] || "");
      // 불러오자마자 공유 창을 연다. 브라우저가 터치 직후 몇 초만 공유를 허용해서, 너무 늦어 거부되면 그때만 버튼을 보여 준다.
      function manual(msg) {
        st.textContent = msg;
        var b = el("button", "ft-btn ft-pri", "공유하기"); b.type = "button";
        b.onclick = function () { shareFile(o.blob, name, o.type).then(function () { L.close(); }).catch(function (e) { if (e && e.name !== "AbortError") toast(shareErr(e)); }); };
        L.body.appendChild(b);
      }
      /* 0.79.0: 브라우저는 터치 뒤 약 5초만 공유 창을 허용한다. 그보다 오래 걸렸으면 자동으로 열지 않고 바로 단추를 보여 준다.
         자동 시도가 어떤 이유로든 거부되면(기기마다 오류 이름이 다르다) 닫지 않고 단추를 보여 준다. */
      if (Date.now() - t0 > SHARE_GESTURE_MS) { manual("준비됐어요. 버튼을 눌러 공유해 주세요."); return; }
      shareFile(o.blob, name, o.type).then(function () { L.close(); }).catch(function (e) {
        if (e && e.name === "AbortError") { L.close(); return; }
        manual("준비됐어요. 버튼을 눌러 공유해 주세요.");
      });
    }).catch(function () { st.textContent = "원본을 불러오지 못했어요."; });
  };

  /* 여러 장 공유: 원본을 차례로 불러와 한 번에 보낸다. 불러오자마자 공유 창을 열고, 거부되면 버튼을 보여 준다. */
  T.shareMany = function (ids, done) {
    var t0 = Date.now(), MAXN = 30, MAXMB = 2048, L = layer("공유", "ft-small"), st = el("p", "ft-note", ""), files = [], total = 0, i = 0;
    L.body.appendChild(st);
    if (ids.length > MAXN) { st.textContent = "한 번에 " + MAXN + "장까지 공유할 수 있어요."; return; }
    function send() { return navigator.share({ files: files }); }
    function manual(msg) {
      st.textContent = msg;
      var b = el("button", "ft-btn ft-pri", "공유하기"); b.type = "button";
      b.onclick = function () { send().then(function () { L.close(); if (done) done(); }).catch(function (e) { if (e && e.name !== "AbortError") toast(shareErr(e)); }); };
      L.body.appendChild(b);
    }
    (function next() {
      if (i >= ids.length) {
        if (!(navigator.canShare && navigator.canShare({ files: files }))) { st.textContent = "이 기기는 여러 장을 바로 공유할 수 없어요. 한 장씩 공유해 주세요."; return; }
        if (Date.now() - t0 > SHARE_GESTURE_MS) { manual("준비됐어요. 버튼을 눌러 공유해 주세요."); return; }
        send().then(function () { L.close(); if (done) done(); }).catch(function (e) {
          if (e && e.name === "AbortError") { L.close(); return; }
          manual("준비됐어요. 버튼을 눌러 공유해 주세요.");
        });
        return;
      }
      st.textContent = "원본을 불러오는 중… (" + (i + 1) + "/" + ids.length + ")";
      original({ id: ids[i] }).then(function (o) {
        total += o.blob.size;
        if (total > MAXMB * 1048576) { st.textContent = "합계가 " + MAXMB + "MB를 넘어 앱으로 바로 공유할 수 없어요. 장수를 줄여 주세요."; return; }
        files.push(new File([o.blob], fname(ids[i], EXT[o.type] || ""), { type: o.type })); i++; next();
      }).catch(function () { st.textContent = "원본을 불러오지 못했어요."; });
    })();
  };

  /* ---------- 편집 ----------
     0.56.4 (사용자 요청): 예전 편집기(자르기·보정·필터, 사본 저장)는 쓸모가 적어 뺐다. 버튼은 남기고 "개발 중"만 알린다. */
  T.edit = function () { toast("개발 중입니다"); };

  /* ---------- 올리기 ---------- */
  var cfgP = null;
  T.config = function () { return cfgP || (cfgP = api("/api/upload/config").catch(function (e) { cfgP = null; throw e; })); };
  function putFile(file, onp, folderId) {
    return new Promise(function (ok, no) {
      var x = new XMLHttpRequest();
      x.open("PUT", "/api/upload?name=" + encodeURIComponent(file.name) + (folderId ? "&folder_id=" + folderId : "")); x.withCredentials = true;
      x.setRequestHeader("X-CSRF-Token", csrf());
      x.upload.onprogress = function (e) { if (e.lengthComputable) onp(e.loaded / e.total, e.loaded, e.total); };
      x.onload = function () { x.status >= 200 && x.status < 300 ? ok() : no(x.status); };
      x.onerror = function () { no(0); };
      x.send(file);
    });
  }
  var ERR = { 401: "다시 로그인해 주세요", 403: "NAS에서 쓸 권한이 없어요", 404: "올리기가 꺼져 있거나 올릴 수 없는 폴더예요", 413: "파일이 너무 커요", 415: "지원하지 않는 형식이에요", 503: "NAS에 연결하지 못했어요" };
  /* 폴더 고르기: 맨 위는 사진 폴더 목록, 들어갈수록 하위 폴더. "이 폴더에 올리기"로 정한다. */
  /* 0.80.3: 올릴 위치는 경로명 그대로 (homes/<아이디>, photo, library). 맨 앞 폴더 이름만 서버가 준 경로명으로 바꾼다. */
  function upCrumbs(r) { var bc = (r.breadcrumbs || []).map(function (x) { return x.name; }); if (r.root_path && bc.length) bc[0] = r.root_path; return bc; }
  T.upCrumbs = upCrumbs;
  function pickFolder(start, done, opt) {
    opt = opt || {};
    // 0.62.9: 폴더 화면과 같은 폴더 아이콘(FX_ICON)을 쓰고, "이 폴더에 올리기"는 아래쪽 고정 버튼으로 둔다
    // 0.82.0: 옮기기에서도 쓴다 (opt.title, opt.use 로 글자만 바꾼다)
    var L = layer(opt.title || "올릴 폴더 고르기", "ft-upload-full ft-pick"), crumb = el("div", "ft-pk-crumb"), list = el("div", "ft-pk-list"), use = el("button", "ft-btn ft-pri", opt.use || "이 폴더에 올리기");
    use.type = "button"; use.disabled = true;
    /* 0.81.0: 새 폴더 = 지금 보는 폴더 안에 만든다 (맨 위 목록에서는 먼저 폴더를 고른다) */
    var mk = el("button", "ft-btn ft-pk-mk"); mk.type = "button"; mk.disabled = true;
    mk.innerHTML = '<svg viewBox="0 0 24 24" width="18" height="18" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M12 5v14M5 12h14"/></svg><span>새 폴더</span>';
    var foot = el("div", "ft-foot ft-pk-foot"); foot.appendChild(mk); foot.appendChild(use); L.box.appendChild(foot);
    mk.onclick = function () {
      var at = cur; if (!at || !at.id) return;
      ask("새 폴더 이름", "", function (name) {
        mk.disabled = true;
        api("/api/folders/create", "POST", { parent_id: at.id, name: name }).then(function (r) {
          toast("“" + name + "” 폴더를 만들었어요"); try { W.dispatchEvent(new CustomEvent("gx:refresh")); } catch (e) {}
          enter(r.id);
        }).catch(function (e) {
          mk.disabled = false;
          toast(e && e.status === 409 ? "같은 이름의 폴더가 있어요" : e && e.status === 422 ? "쓸 수 없는 이름이에요 (/ \\ : * ? \" < > | 와 . @ # 로 시작하는 이름)" : e && e.status === 403 ? "이 폴더에는 만들 권한이 없어요" : "폴더를 만들지 못했어요");
        });
      });
    };
    L.body.appendChild(crumb); L.body.appendChild(list);
    var cur = null;
    function ico(d, cls) { var s2 = D.createElementNS("http://www.w3.org/2000/svg", "svg"); s2.setAttribute("viewBox", "0 0 24 24"); s2.setAttribute("width", "22"); s2.setAttribute("height", "22"); s2.setAttribute("fill", "none"); s2.setAttribute("stroke", "currentColor"); s2.setAttribute("stroke-width", "1.8"); s2.setAttribute("stroke-linecap", "round"); s2.setAttribute("stroke-linejoin", "round"); s2.setAttribute("aria-hidden", "true"); if (cls) s2.setAttribute("class", cls); var pa = D.createElementNS("http://www.w3.org/2000/svg", "path"); pa.setAttribute("d", d); s2.appendChild(pa); return s2; }
    // 뒤로가기 공통 규칙(gxSteps): 폴더에 들어갈 때마다 한 단계. 뒤로가기는 들어간 역순으로 되돌리고, 더 없으면 이 화면이 닫혀 업로드 화면으로 간다.
    var steps = sh.gxSteps ? sh.gxSteps() : null, trail = [];
    function row(name, id, icon, extra) {
      var b = el("button", "ft-pk-row"); b.type = "button";
      var tx = el("span", "ft-pk-n"); tx.appendChild(el("span", "ft-pk-t", name)); b._tx = tx;
      b.appendChild(ico(icon || FX_ICON.folder, "ft-pk-ic")); b.appendChild(tx);
      if (extra) b.appendChild(el("small", "", extra));
      if (id !== undefined) { b.appendChild(ico(FX_ICON.chev, "ft-pk-go")); b.onclick = function () { enter(id); }; }
      list.appendChild(b); return b;
    }
    // 쓰기 권한이 없는 폴더: 회색 글씨 + 작은 안내. 들어가 볼 수는 있다 (아래에 쓸 수 있는 폴더가 있을 수 있다).
    function markRO(b) { if (!b || b._ro) return; b._ro = 1; b.classList.add("ft-pk-ro"); b._tx.appendChild(el("small", "ft-pk-rot", "쓰기 권한이 없는 폴더에요")); }
    var seq = 0;
    function perms(id, rows, isCur) {
      var my = seq;
      api("/api/upload/writable?folder_id=" + id).then(function (w) {
        if (my !== seq || !w) return;
        if (isCur) {
          if (w.writable === false) { use.disabled = true; mk.disabled = true; note.textContent = "쓰기 권한이 없는 폴더에요"; note.style.display = ""; }
          var all = w.all_children, ch = w.children || {};
          Object.keys(rows).forEach(function (n) { var v = all != null ? all : ch[n]; if (v === false) markRO(rows[n]); });
        } else if (w.writable === false) markRO(rows);
      }).catch(function () { /* 의도: 권한을 못 물어봤으면 표시 없이 둔다 (올릴 때 서버가 판정한다) */ });
    }
    // 한 단계 들어가기: 지금 자리를 기억하고 뒤로가기 한 단계를 쌓는다
    function step(from) { trail.push(from); if (steps) steps.push(function () { trail.pop(); show(from); }); }
    function enter(id) { step(cur ? cur.id : null); show(id); }
    function back() { if (steps && steps.length) history.back(); else if (trail.length) show(trail.pop()); }
    /* 0.81.0: 경로를 눌러 바로 그 폴더로. 위로 n 단계 = 뒤로가기 기록도 n 단계 걷어 낸다 (뒤로가기는 계속 들어간 역순) */
    function jump(id) {
      var k = trail.lastIndexOf(id);
      if (k < 0) return;
      var n = trail.length - k;
      trail.splice(k, n);
      if (steps) steps.up(n);
      show(id);
    }
    function drawCrumbs(r, bc) {
      crumb.textContent = "";
      var ids = (r.breadcrumbs || []).map(function (x) { return x.id; });
      var top = el("button", "ft-pk-cr", "맨 위"); top.type = "button"; top.onclick = function () { jump(null); }; crumb.appendChild(top);
      bc.forEach(function (name, i) {
        crumb.appendChild(el("span", "ft-pk-sep", "›"));
        var last = i === bc.length - 1, b = el(last ? "span" : "button", "ft-pk-cr" + (last ? " ft-pk-cur" : ""), name);
        if (!last) { b.type = "button"; b.onclick = function () { jump(ids[i]); }; }
        crumb.appendChild(b);
      });
    }
    function show(id) {
      seq++; list.textContent = ""; crumb.textContent = "불러오는 중…"; note.style.display = "none";
      if (id == null) {
        use.disabled = true; mk.disabled = true; cur = null;
        api("/api/folders").then(function (r) {
          crumb.textContent = "사진 폴더 중에서 고르세요";
          /* 0.82.5 (사용자 요청): 최근 올린 폴더는 맨 위에 두고 한 번 누르면 바로 고른다 (opt.recents: [{id, path}]) */
          var rc = (opt.recents || []).filter(function (x) { return x && x.id && x.path; });
          if (rc.length) {
            list.appendChild(el("p", "ft-pk-rh", "최근 올린 폴더"));
            rc.forEach(function (x) {
              var b = row(x.path, undefined, "M12 8v4l3 2M12 3a9 9 0 1 0 0 18 9 9 0 0 0 0-18"); b.classList.add("ft-pk-rec");
              b.onclick = function () { if (steps) steps.clear(); L.close(); done({ id: x.id, path: x.path, recent: true }); };
            });
            list.appendChild(el("p", "ft-pk-rh", "사진 폴더"));
          }
          /* 0.80.2: 맨 위 사진 폴더는 머티리얼3 익스프레시브 카드: 톤 아이콘 상자 + 이름 + 한 줄 설명 */
          (r.sections || []).forEach(function (sec) {
            if (!sec.visible) return;
            var pl = fxPlace(sec);
            var b = row(sec.path_label || sec.label, sec.id, pl.icon); b.classList.add("ft-pk-sec", "ft-pk-" + (sec.place || sec.kind));
            b._tx.appendChild(el("small", "ft-pk-sub", pl.sub));
            perms(sec.id, b, false);
          });
          // 0.78.1: 폴더가 왜 이렇게 보이는지(library 가 없다, 쓰기 권한 표시가 다르다 등) 앱 안에서 확인한다
          var dg = el("button", "ft-pk-dg", "폴더 상태 보기"); dg.type = "button";
          dg.onclick = function () {
            dg.disabled = true; dg.textContent = "확인하는 중…";
            api("/api/upload/diag").then(function (d) { var pre = el("pre", "ft-pk-pre"); pre.textContent = JSON.stringify(d, null, 1); list.appendChild(pre); dg.remove(); })
              .catch(function () { dg.disabled = false; dg.textContent = "확인하지 못했어요. 다시 누르세요"; });
          };
          list.appendChild(dg);
        }).catch(function () { crumb.textContent = "불러오지 못했어요"; });
        return;
      }
      api("/api/folders/" + id + "/contents?limit=1&show=folders").then(function (r) {
        var bc = upCrumbs(r); cur = { id: id, name: r.folder.name, path: bc.length ? bc.join(" / ") : r.folder.name };
        drawCrumbs(r, bc); use.disabled = false; mk.disabled = false;
        if (trail.length) { var up = row("위 폴더로", undefined, "M15 18l-6-6 6-6"); up.classList.add("ft-pk-up"); up.onclick = back; }
        var rows = {};
        (r.folders || []).forEach(function (f) { rows[f.name] = row(f.name, f.id); });
        if (!(r.folders || []).length) list.appendChild(el("p", "ft-note", "하위 폴더가 없어요."));
        perms(id, rows, true);
      }).catch(function () { crumb.textContent = "불러오지 못했어요"; });
    }
    var note = el("p", "ft-pk-note"); note.style.display = "none"; foot.insertBefore(note, use);
    L.onClose = function () { if (steps) steps.clear(); };
    use.onclick = function () { var c = cur; if (c && c.id && !use.disabled) { if (steps) steps.clear(); L.close(); done(c); } };
    // 전에 고른 폴더에서 다시 열면: 맨 위 목록에서 그 폴더까지 한 폴더씩 들어간 것으로 쌓는다 (뒤로가기는 위 폴더로 하나씩)
    /* 0.82.5: 최근 올린 폴더가 있으면 맨 위 목록에서 연다 (지금 폴더도 그 목록의 맨 앞에 있다) */
    if (start && !(opt.recents && opt.recents.length)) {
      crumb.textContent = "불러오는 중…";
      api("/api/folders/" + start + "/contents?limit=1&show=folders").then(function (r) {
        var ids = (r.breadcrumbs || []).map(function (x) { return x.id; }), prev = null;
        if (!ids.length || ids[ids.length - 1] !== start) ids = [start];
        ids.forEach(function (id) { step(prev); prev = id; });
        show(start);
      }).catch(function () { show(null); });
    } else show(null);
  }
  var uploadJobs = [], queueButton = null;
  function updateQueueButton(){
    var live=uploadJobs.filter(function(j){return j.state==="대기"||j.state==="업로드 중";}).length;
    if(!live){if(queueButton){queueButton.remove();queueButton=null;}return;}
    if(!queueButton){queueButton=el("button","ft-queue-open","업로드 대기열");queueButton.type="button";queueButton.onclick=function(){T.uploadQueue();};D.body.appendChild(queueButton);}
    queueButton.textContent="업로드 대기열 · "+live;
  }
  function sizeText(n) { if (!Number.isFinite(n)) return "-"; if (n < 1048576) return Math.max(1, Math.round(n / 1024)) + " KB"; return (n / 1048576).toFixed(n >= 10 * 1048576 ? 0 : 1) + " MB"; }
  T.uploadQueue = function () {
    var L = layer("업로드 대기열", "ft-queue"); var summary = el("p", "ft-note", "이 화면을 닫아도 현재 페이지가 열려 있는 동안 업로드는 계속됩니다."); var list = el("div", "ft-ups"); L.body.appendChild(summary); L.body.appendChild(list);
    function draw() { list.textContent = ""; var active = uploadJobs.filter(function(j){return j.state === "업로드 중";}).length, waiting = uploadJobs.filter(function(j){return j.state === "대기";}).length; summary.textContent = "전체 " + uploadJobs.length + "개 · 업로드 중 " + active + "개 · 대기 " + waiting + "개"; uploadJobs.slice().reverse().forEach(function(j){ var row=el("div","ft-up"+(j.state==="완료"?" ok":j.state==="실패"?" bad":"")), name=el("span","ft-un",j.file.name), meta=el("span","ft-um",sizeText(j.file.size)+" · "+j.state+(j.speed?" · "+sizeText(j.speed)+"/초":"")), bar=el("i","ft-ub"); bar.style.width=Math.round((j.progress||0)*100)+"%"; row.appendChild(name);row.appendChild(meta);row.appendChild(bar);list.appendChild(row); }); }
    draw(); var timer=setInterval(function(){if(!L.box.isConnected){clearInterval(timer);return;}draw();},700); L.onClose=function(){clearInterval(timer);};
  };
  T.upload = function (opts) {
    opts = opts || {};
    var L = layer("사진 올리기", "ft-upload-full"), info = el("p", "ft-note", "확인하는 중…"), list = el("div", "ft-ups");
    L.body.appendChild(info);
    T.config().then(function (c) {
      if (!c.enabled) { info.textContent = "올리기가 꺼져 있어요. 관리자가 .env 에 UPLOAD_ENABLED=1 을 넣어야 해요."; return; }
      var dest = opts.folder ? { id: opts.folder, name: "", path: "" } : null;
      var where = el("div", "ft-where"), wt = el("span", "ft-note"), wb = el("button", "ft-btn", "바꾸기"); wb.type = "button";
      where.appendChild(wt); where.appendChild(wb);
      function drawWhere() { wt.textContent = "올릴 위치: " + (dest ? (dest.path || "고른 폴더") : c.dest + " / 연-월"); }
      drawWhere();
      if (dest && !dest.path) api("/api/folders/" + dest.id + "/contents?limit=1&show=folders").then(function (r) { var bc = upCrumbs(r); dest.path = bc.length ? bc.join(" / ") : r.folder.name; drawWhere(); }).catch(function () {});
      wb.onclick = function () { pickFolder(dest && dest.id, function (d) { dest = d; drawWhere(); }); };
      info.textContent = "내 NAS 계정으로 올라요. 앱의 파일별 용량 제한은 없어요. 실제 업로드 가능 크기는 NAS 임시 디스크와 프록시 제한의 영향을 받아요. 같은 이름이 있으면 (1) 을 붙여요.";
      var inp = el("input"); inp.type = "file"; inp.multiple = true; inp.accept = /Android/i.test(navigator.userAgent || "") ? "*/*" : "image/*,video/*,image/heic,image/heif,.heic,.heif"; inp.style.display = "none";
      var pick = el("button", "ft-btn", "사진·동영상 고르기"); pick.type = "button"; pick.onclick = function () { inp.click(); };
      var go = el("button", "ft-btn ft-pri", "올리기 시작"); go.type = "button"; go.style.display = "none";
      L.body.appendChild(inp); L.body.appendChild(where); L.body.appendChild(pick); L.body.appendChild(go); L.body.appendChild(list);
      var busy = false, q = [], wait = [];
      function pump() {
        if (busy) return; var j = q.shift(); if (!j) { go.disabled = false; return; } busy = true;
        j.row.classList.add("run");
        j.state = "업로드 중"; updateQueueButton(); j.startedAt = Date.now(); j.lastLoaded = 0; j.lastAt = Date.now();
        putFile(j.file, function (p, loaded) { j.progress = p; j.bar.style.width = Math.round(p * 100) + "%"; var now=Date.now(), dt=now-j.lastAt; if(dt>=500){j.speed=Math.max(0,(loaded-j.lastLoaded)*1000/dt);j.lastLoaded=loaded;j.lastAt=now;} j.set(Math.round(p*100)+"% · "+sizeText(j.file.size*p)+" / "+sizeText(j.file.size)+(j.speed?" · "+sizeText(j.speed)+"/초":"")); }, dest && dest.id).then(function () { j.progress=1;j.state="완료";updateQueueButton();j.bar.style.width = "100%"; j.row.classList.add("ok"); j.set("완료 · "+sizeText(j.file.size)); W.dispatchEvent(new CustomEvent("gx:uploaded")); })
          .catch(function (s) { j.state="실패";updateQueueButton();j.set(ERR[s] || "실패 (" + s + ")", true); }).then(function () { busy = false; pump(); });
      }
      function add(files) {
        Array.prototype.forEach.call(files, function (f) {
          var r = el("div", "ft-up"), n = el("span", "ft-un", f.name), m = el("span", "ft-um", "대기"), bar = el("i", "ft-ub");
          r.appendChild(n); r.appendChild(m); r.appendChild(bar); list.appendChild(r);
          var job={file:f,row:r,bar:bar,progress:0,speed:0,state:"대기",set:function(t,bad){m.textContent=t;if(bad)r.classList.add("bad");}};wait.push(job);uploadJobs.push(job);updateQueueButton();
        });
        go.style.display = wait.length ? "" : "none"; go.textContent = wait.length + "장 올리기 시작";
      }
      inp.onchange = function () { add(inp.files); inp.value = ""; };
      go.onclick = function () { q = q.concat(wait); wait.forEach(function(j){j.state="대기";}); wait = []; go.style.display = "none"; pump(); };
      if (opts.files && opts.files.length) add(opts.files);
    }).catch(function () { info.textContent = "설정을 불러오지 못했어요."; });
  };
  /* 다른 앱의 공유 창에서 이 앱을 골랐을 때: 서비스 워커가 보관해 둔 파일로 올리기 창을 연다 */
  function shareIntake() {
    var q = new URLSearchParams(location.search);
    if (q.get("share") !== "1" || !W.caches) return;
    try { history.replaceState(history.state, "", "/"); } catch (e) {}
    caches.open("gallery-share").then(function (c) {
      return c.keys().then(function (ks) {
        return Promise.all(ks.map(function (k) { return c.match(k).then(function (r) { return r.blob().then(function (b) { return new File([b], decodeURIComponent(r.headers.get("x-name") || "photo"), { type: r.headers.get("content-type") || b.type }); }); }); }))
          .then(function (files) { return Promise.all(ks.map(function (k) { return c.delete(k); })).then(function () { return files; }); });
      });
    }).then(function (files) {
      if (!files.length) return;
      var n = 0; (function wait() { if (csrfToken) return T.upload({ files: files }); if (n++ < 240) setTimeout(wait, 500); })();
    }).catch(function () {});
  }
  if (D.readyState === "loading") D.addEventListener("DOMContentLoaded", shareIntake); else shareIntake();


  /* ---------- 링크 공유: 로그인 없이 열리는 읽기 전용 주소 ---------- */
  var LINK_MAX = 200;
  /* 링크 주소의 앞부분: 사용자가 바꿔 둔 값이 있으면 그것, 없으면 지금 앱을 연 주소 (테일넷 주소로 열고 있으면 그대로 테일넷 주소가 된다) */
  function linkBase() { var v = ""; try { v = W.localStorage.getItem("gx.shareBase") || ""; } catch (e) {} return (v || W.location.origin).replace(/\/+$/, ""); }
  function localHost(u) { var h = ""; try { h = new URL(u).hostname; } catch (e) {} return /^(localhost|127\.|10\.|192\.168\.|172\.(1[6-9]|2\d|3[01])\.)/.test(h) || /\.local$/.test(h); }
  function linkUrl(l) { return linkBase() + l.path; }
  function copyText(t) {
    if (navigator.clipboard && navigator.clipboard.writeText) return navigator.clipboard.writeText(t);
    return new Promise(function (ok, no) {
      var i = el("textarea"); i.value = t; i.style.cssText = "position:fixed;opacity:0;left:0;top:0"; D.body.appendChild(i); i.select();
      var r = false; try { r = D.execCommand("copy"); } catch (e) {} i.remove(); r ? ok() : no(new Error("copy"));
    });
  }
  var IC = {
    copy: '<rect x="9" y="9" width="11" height="11" rx="2"/><path d="M5 15V6a2 2 0 0 1 2-2h9"/>',
    send: '<circle cx="18" cy="5" r="2.6"/><circle cx="6" cy="12" r="2.6"/><circle cx="18" cy="19" r="2.6"/><path d="M8.3 10.8l7.4-4.4M8.3 13.2l7.4 4.4"/>',
    trash: '<path d="M4 7h16M10 11v6M14 11v6M6 7l1 12a2 2 0 0 0 2 2h6a2 2 0 0 0 2-2l1-12M9 7V4h6v3"/>',
    lock: '<rect x="5" y="11" width="14" height="9" rx="2"/><path d="M8 11V8a4 4 0 0 1 8 0v3"/>',
    eye: '<path d="M2 12s4-7 10-7 10 7 10 7-4 7-10 7S2 12 2 12z"/><circle cx="12" cy="12" r="3"/>',
    dl: '<path d="M12 4v11M7 11l5 5 5-5M5 20h14"/>',
    album: '<rect x="4" y="3" width="16" height="18" rx="2"/><path d="M8 3v8l2.5-2 2.5 2V3"/>',
    up: '<path d="M12 16V5M7 9l5-5 5 5M5 20h14"/>',
    back: '<path d="M18 6L6 18M6 6l12 12"/>',
    photo: '<rect x="3" y="4" width="18" height="16" rx="2"/><circle cx="9" cy="10" r="1.6"/><path d="M21 16l-5-5-8 9"/>'
  };
  function svg(n, sz) { var w = sz || 20; return '<svg viewBox="0 0 24 24" width="' + w + '" height="' + w + '" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">' + IC[n] + "</svg>"; }
  function ib(n, label, cls) { var b = el("button", "ft-ib " + (cls || "")); b.type = "button"; b.setAttribute("aria-label", label); b.title = label; b.innerHTML = svg(n); return b; }
  function shareBtn(url, focusEl) {
    var sb = ib("send", "링크 공유");
    sb.onclick = function () { if (navigator.share) navigator.share({ url: url }).catch(function () {}); else copyText(url).then(function () { toast("링크를 복사했어요"); }).catch(function () { if (focusEl) focusEl.focus(); }); };
    return sb;
  }
  function copyBtn(url, focusEl) {
    var c = ib("copy", "링크 복사");
    c.onclick = function () { copyText(url).then(function () { toast("링크를 복사했어요"); }).catch(function () { if (focusEl) focusEl.focus(); toast("길게 눌러 복사해 주세요"); }); };
    return c;
  }
  function ymd(t) { if (!t) return "무제한"; var d = new Date(t); return d.getFullYear() + "." + ("0" + (d.getMonth() + 1)).slice(-2) + "." + ("0" + d.getDate()).slice(-2); }
  /* 복사 · 보내기 · 폐기 아이콘 버튼 묶음 */
  function linkActs(l, onGone, focusEl, onBack) {
    var url = linkUrl(l), box = el("div", "ft-acts");
    var c = ib("copy", "링크 복사");
    c.onclick = function () { copyText(url).then(function () { toast("링크를 복사했어요"); }).catch(function () { if (focusEl) focusEl.focus(); toast("길게 눌러 복사해 주세요"); }); };
    box.appendChild(c);
    box.appendChild(shareBtn(url, focusEl));
    var d = ib("trash", "링크 폐기", "ft-ib-d");
    /* 0.72.8: 묻지 않고 바로 폐기하고, 스낵바의 "되돌리기"로 살린다 (서버는 폐기 뒤 30분 안에만 복원) */
    d.onclick = function () {
      d.disabled = true;
      api("/api/links/" + l.id, "DELETE").then(function () {
        if (onGone) onGone();
        snack("링크를 폐기했어요", { ms: 8000, doneMsg: "링크를 되살렸어요", onAction: function () { return api("/api/links/" + l.id + "/restore", "POST").then(function () { if (onBack) onBack(); }); } });
      }, function () { d.disabled = false; toast("폐기하지 못했어요"); });
    };
    box.appendChild(d); return box;
  }
  function linkWhat(l) { return l.kind === "album" ? "앨범" + (l.album_name ? " · " + l.album_name : "") : "사진 " + l.count + "장"; }
  function linkRow(host, l, base, onGone) {
    var row = el("div", "ft-lk"), inp = el("input", "ft-in"), line = el("div", "ft-lk-line"), par = host, nx = null;
    inp.type = "text"; inp.readOnly = true; inp.value = linkUrl(l); inp.onfocus = function () { inp.select(); };
    var meta = el("p", "ft-note", linkWhat(l) + " · " + (l.expires_at ? new Date(l.expires_at).toLocaleDateString("ko-KR") + "까지" : "기간 제한 없음") + " · " + (l.allow_download ? "다운로드 가능" : "열람만") + (l.has_password ? " · 비밀번호 있음" : "") + (l.views ? " · 열람 " + l.views + "회" : ""));
    line.appendChild(inp);
    line.appendChild(linkActs(l, function () { nx = row.nextSibling; par = row.parentNode || host; row.remove(); if (onGone) onGone(); }, inp, function () { par.insertBefore(row, nx && nx.parentNode === par ? nx : null); }));
    row.appendChild(line); row.appendChild(meta);
    host.appendChild(row);
  }
  function iso(d) { return d.getFullYear() + "-" + ("0" + (d.getMonth() + 1)).slice(-2) + "-" + ("0" + d.getDate()).slice(-2); }
  function tmr() { var d = new Date(); d.setDate(d.getDate() + 1); return d; }
  /* 오늘부터 고른 날짜까지 며칠인지 (오늘 0시 기준) */
  function daysTo(v) { var t0 = new Date(); t0.setHours(0, 0, 0, 0); return Math.round((new Date(v + "T00:00:00") - t0) / 86400000); }
  /* 0.72.9: 링크 만들기 창과 링크 수정 창이 함께 쓰는 설정 폼 (만료일 설정 · 다운로드 · 비밀번호). init = {exp: "YYYY-MM-DD"|null, dl, hasPw} */
  function linkForm(init) {
    var form = el("div", "ftk-f"), exp = init.exp || null;
    function sw(on, label, f) {
      var b = el("button", "gs-sw" + (on ? " on" : "")); b.type = "button"; b.setAttribute("role", "switch"); b.setAttribute("aria-checked", on ? "true" : "false"); b.setAttribute("aria-label", label);
      b.appendChild(el("span", "gs-sw-k")); b.onclick = function () { var v = !b.classList.contains("on"); b.classList.toggle("on", v); b.setAttribute("aria-checked", v ? "true" : "false"); f(v, b); };
      return b;
    }
    function toggleRow(label, sub0) {
      var r = el("div", "ftk-r"), top = el("div", "ftk-rt"), tx = el("div", "ftk-tx"), s = el("span", "ftk-sub", sub0);
      tx.appendChild(el("b", "", label)); tx.appendChild(s); top.appendChild(tx); r.appendChild(top);
      return { row: r, top: top, sub: s };
    }
    /* 만료일 설정: 끄면 만료일 없음. 켜는 순간 날짜를 고르고, 다시 정하려면 껐다가 켠다 (날짜 칸은 눈에 보이지 않는다) */
    var r1 = toggleRow("만료일 설정", exp ? exp.replace(/-/g, ".") + " 까지" : "만료일 없음"), di = el("input", "ft-in ftk-datehid");
    di.type = "date"; di.min = iso(tmr()); di.setAttribute("aria-label", "만료일"); di.tabIndex = -1; if (exp) di.value = exp;
    function dateOn() { var v = di.value; if (!v) { exp = null; r1.sub.textContent = "만료일 없음"; return; } exp = v; r1.sub.textContent = v.replace(/-/g, ".") + " 까지"; }
    di.onchange = dateOn;
    if (init.expReq) { var mx = new Date(); mx.setDate(mx.getDate() + 90); di.max = iso(mx); }
    r1.top.appendChild(sw(!!exp, "만료일 설정", function (on, b) {
      di.classList.remove("ftk-datevis");
      /* 업로드 요청 링크는 만료일이 꼭 있어야 한다: 끄려 하면 켠 채로 날짜를 다시 고르게 한다 */
      if (!on && init.expReq && b) { on = true; b.classList.add("on"); b.setAttribute("aria-checked", "true"); }
      if (!on) { exp = null; di.value = ""; r1.sub.textContent = "만료일 없음"; return; }
      var d = new Date(); d.setDate(d.getDate() + 7); di.value = iso(d); dateOn();
      try { if (di.showPicker) di.showPicker(); else { di.classList.add("ftk-datevis"); di.focus(); } } catch (e) { di.classList.add("ftk-datevis"); di.focus(); }
    }));
    r1.row.appendChild(di); form.appendChild(r1.row);
    /* 다운로드: 기본 꺼짐 = 열람만 */
    var dl = !!init.dl, r2 = toggleRow("다운로드", "");
    if (init.noDl) r2.row.hidden = true;
    function dlSub() { r2.sub.textContent = dl ? "내려받을 수 있어요" : "열람만 가능해요"; }
    dlSub();
    r2.top.appendChild(sw(dl, "다운로드", function (on) { dl = on; dlSub(); }));
    r2.row.appendChild(el("p", "ftk-note", "내려받은 원본에는 촬영 위치가 들어 있을 수 있어요. 링크 화면에는 위치·파일 이름이 나오지 않아요.")); form.appendChild(r2.row);
    /* 비밀번호: 켜면 입력칸, 눈 버튼으로 보이기 */
    var sub3 = init.hasPw ? "설정돼 있어요 · 새로 입력하면 바꿔요" : "끄면 링크만 있으면 열려요", r3 = toggleRow("비밀번호", sub3), pwW = el("div", "ftk-pw"), pw = el("input", "ft-in"), eye = ib("eye", "비밀번호 보기");
    pw.type = "password"; pw.placeholder = init.hasPw ? "새 비밀번호 (비워 두면 그대로)" : "6자 이상"; pw.maxLength = 64; pw.autocomplete = "new-password"; pw.setAttribute("autocapitalize", "off"); pw.spellcheck = false;
    eye.classList.add("ftk-eye"); eye.onclick = function () { var show = pw.type === "password"; pw.type = show ? "text" : "password"; eye.classList.toggle("on", show); eye.setAttribute("aria-label", show ? "비밀번호 숨기기" : "비밀번호 보기"); };
    pwW.appendChild(pw); pwW.appendChild(eye); pwW.hidden = !init.hasPw;
    r3.top.appendChild(sw(!!init.hasPw, "비밀번호", function (on) { pwW.hidden = !on; if (on) { r3.sub.textContent = "6자 이상. 링크와 따로 알려 주세요"; pw.focus(); } else { r3.sub.textContent = "끄면 링크만 있으면 열려요"; pw.value = ""; } }));
    r3.row.appendChild(pwW); form.appendChild(r3.row);
    return { node: form, pw: pw, di: di, get: function () { return { exp: exp, dl: dl, pwOn: !pwW.hidden, pw: pw.value.trim() }; } };
  }
  T.linkForm = linkForm; T.iso = iso; T.daysTo = daysTo;
  function linkDialog(kind, ids, albumId, name, done) {
    var L = layer("링크 만들기", "ft-small ftk"), base = "";
    var many = kind === "assets" ? Math.min(ids.length, LINK_MAX) : 0;
    /* 맨 위: 지금 고른 사진 장수 */
    var sel = el("div", "ftk-sel"), ttl = el("b", "ftk-t", kind === "album" ? "앨범 · " + (name || "이 앨범") : "선택한 사진 " + many + "장");
    sel.appendChild(ttl);
    if (kind === "assets" && ids.length > LINK_MAX) sel.appendChild(el("span", "ftk-s", "한 링크에는 최대 " + LINK_MAX + "장까지 담겨요"));
    if (kind === "album") sel.appendChild(el("span", "ftk-s", "앨범에 사진을 더하거나 빼면 링크에도 바로 반영돼요"));
    L.body.appendChild(sel);
    var warn = localHost(linkBase()) ? el("p", "ft-note ft-lk-w", "집 안 주소라 같은 네트워크에서만 열려요. 설정 › 내 사진 › 공유 링크 주소에서 바꿀 수 있어요.") : null;
    var F = linkForm({ exp: null, dl: false, hasPw: false }), form = F.node, list = el("div", "ft-lk-l");
    if (warn) form.appendChild(warn);
    var go = el("button", "ft-btn ft-pri ftk-go", "링크 만들기"); go.type = "button"; form.appendChild(go);
    L.body.appendChild(form); L.body.appendChild(list);
    function loadOld(skip) {
      if (kind !== "album") return;
      api("/api/links?album_id=" + albumId).then(function (r) { var old = r.links.filter(function (l) { return l.id !== skip; }); if (old.length) { list.appendChild(el("b", "ft-lk-h", "만들어 둔 링크")); old.forEach(function (l) { linkRow(list, l, base); }); } }).catch(function () {});
    }
    go.onclick = function () {
      var f = F.get(), pv = f.pwOn ? f.pw : "";
      if (f.pwOn && pv.length < 6) { toast("비밀번호는 6자 이상이어야 해요"); F.pw.focus(); return; }
      var days = null;
      if (f.exp) { days = daysTo(f.exp); if (days < 1) { toast("만료일은 내일 이후로 골라 주세요"); return; } }
      go.disabled = true; go.textContent = "만드는 중…";
      var body = { kind: kind, days: days, allow_download: f.dl }; if (pv) body.password = pv;
      if (kind === "album") body.album_id = albumId; else body.asset_ids = ids.slice(0, LINK_MAX);
      api("/api/links", "POST", body).then(function (l) {
        form.remove(); list.textContent = "";
        list.appendChild(el("p", "ft-note", "링크를 만들었어요. 복사해서 보내 주세요."));
        linkRow(list, l, null, null);
        if (pv) list.appendChild(el("p", "ft-note", "비밀번호는 링크와 따로 알려 주세요."));
        if (navigator.clipboard && navigator.clipboard.writeText) copyText(linkUrl(l, l.base)).then(function () { toast("링크를 복사했어요"); }, function () {});
        loadOld(l.id);
        if (done) done();   // 링크를 만들었으면 다중선택은 풀린다 (창은 그대로 남아 복사할 수 있다)
      }).catch(function (e) { go.disabled = false; go.textContent = "링크 만들기"; toast(e && e.status === 404 ? "공유할 수 있는 사진이 없어요" : "링크를 만들지 못했어요"); });
    };
    loadOld();
  }
  /* 큰 미리보기 */
  function preview(it) {
    var L = layer(it.type === "video" ? "동영상" : "사진", "ft-upload-full ft-pv"), m;
    if (it.type === "video") { m = el("video"); m.controls = true; m.playsInline = true; m.src = "/api/assets/" + it.id + "/video"; }
    else { m = el("img"); m.alt = ""; m.src = "/api/assets/" + it.id + "/mid"; }
    L.body.appendChild(m);
  }
  function section(title) { var w = el("div", "ft-lk-o"); w.appendChild(el("b", "", title)); return w; }
  /* 사진 고르기: 타임라인을 최신순으로 불러와 눌러서 고른다. 이미 든 사진(have)은 표시만 하고 고를 수 없다. */
  function pickPhotos(have, room, done) {
    var L = layer("더할 사진 고르기", "ft-upload-full ft-links"), g = el("div", "ft-pg"), more = el("button", "ft-btn", "더 보기"), ok = el("button", "ft-btn ft-pri", "더하기"), sel = {}, order = [], next = null, busy = false;
    more.type = ok.type = "button"; ok.disabled = true;
    var foot = el("div", "ft-foot"); L.box.appendChild(foot); foot.appendChild(ok);
    L.body.appendChild(el("p", "ft-note", "누르면 선택돼요. 최대 " + Math.max(0, room) + "장 더 담을 수 있어요.")); L.body.appendChild(g); L.body.appendChild(more);
    function paint() { ok.disabled = !order.length; ok.textContent = order.length ? order.length + "장 더하기" : "더하기"; }
    function load() {
      if (busy) return; busy = true; more.disabled = true;
      api("/api/timeline?limit=120" + (next ? "&cursor=" + encodeURIComponent(next) : "")).then(function (j) {
        busy = false; more.disabled = false; next = j.next_cursor; more.hidden = !next;
        j.items.forEach(function (it) {
          var c = el("div", "ft-pt"), b = el("button", "ft-pi"), im = el("img");
          b.type = "button"; im.alt = ""; im.loading = "lazy"; im.decoding = "async"; im.src = "/api/assets/" + it.id + "/thumbnail?size=160"; b.appendChild(im);
          if (it.type === "video") { var pi = el("i"); pi.innerHTML = '<svg viewBox="0 0 24 24" width="14" height="14" fill="currentColor" stroke="none" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M8 5v14l11-7z"/></svg>'; b.appendChild(pi); }
          if (have[it.id]) { c.classList.add("off"); b.disabled = true; b.appendChild(el("i", "ft-has", "담김")); }
          b.onclick = function () {
            if (sel[it.id]) { delete sel[it.id]; order = order.filter(function (x) { return x.id !== it.id; }); c.classList.remove("pick"); }
            else { if (order.length >= room) { toast("더 담을 수 없어요"); return; } sel[it.id] = 1; order.push({ id: it.id, type: it.type }); c.classList.add("pick"); }
            paint();
          };
          c.appendChild(b); g.appendChild(c);
        });
      }).catch(function () { busy = false; more.disabled = false; toast("사진을 불러오지 못했어요"); });
    }
    more.onclick = load;
    ok.onclick = function () { var r = order.slice(); L.close(); done(r); };
    load();
  }
  /* 링크 하나 관리: 어떤 사진인지 보고, 만료일·비밀번호·내려받기·담긴 사진을 고치거나 폐기한다 */
  T.linkDetail = function (id, changed) {
    var L = layer("링크 관리", "ft-upload-full ft-links ftk"), host = L.body, foot = el("div", "ft-foot"); L.box.appendChild(foot);
    host.appendChild(el("p", "ft-note", "불러오는 중…"));
    api("/api/links/" + id).then(function (d) {
      host.textContent = "";
      var url = linkUrl(d), line = el("div", "ft-lk-line"), inp = el("input", "ft-in");
      inp.type = "text"; inp.readOnly = true; inp.value = url; inp.onfocus = function () { inp.select(); };
      line.appendChild(inp); line.appendChild(copyBtn(url, inp)); line.appendChild(shareBtn(url, inp)); host.appendChild(line);
      var drop = {}, exp0 = d.expires_at ? iso(new Date(d.expires_at)) : null;
      var F = linkForm({ exp: exp0, dl: !!d.allow_download, hasPw: !!d.has_password }); host.appendChild(F.node);
      var left = d.items.length;
      if (d.kind === "album") { var s4 = section("대상"); s4.appendChild(el("p", "ft-note", "앨범 · " + (d.album_name || "") + "\n앨범에 사진을 더하거나 빼면 이 링크에도 바로 반영돼요.")); host.appendChild(s4); }
      else {
        var s4b = section("사진 " + left + "장"), note = el("p", "ft-note", "사진을 누르면 크게 보여요. 오른쪽 위 ✕ 로 이 링크에서 뺄 수 있고, ＋ 타일로 더할 수 있어요."), g = el("div", "ft-pg"), adds = [];
        var addt = el("div", "ft-pt ft-padd"), addb = el("button", "ft-pi"); addb.type = "button"; addb.setAttribute("aria-label", "사진 더하기");
        addb.innerHTML = '<svg viewBox="0 0 24 24" width="30" height="30" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" aria-hidden="true"><path d="M12 5v14M5 12h14"/></svg>';
        addt.appendChild(addb); g.appendChild(addt);
        s4b.appendChild(note); s4b.appendChild(g); host.appendChild(s4b);
        function all() { return d.items.concat(adds); }
        function kept() { return all().filter(function (x) { return !drop[x.id]; }); }
        function count() {
          var n = kept().length, removed = d.items.length - d.items.filter(function (x) { return !drop[x.id]; }).length, extra = adds.filter(function (x) { return !drop[x.id]; }).length;
          s4b.firstChild.textContent = "사진 " + n + "장" + (removed || extra ? " (" + (extra ? extra + "장 더함" : "") + (extra && removed ? ", " : "") + (removed ? removed + "장 뺌" : "") + ")" : "");
        }
        function tile(it, isNew) {
          var c = el("div", "ft-pt"), b = el("button", "ft-pi"), im = el("img"), x = el("button", "ft-px"); x.innerHTML = '<svg viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M6 6l12 12M18 6L6 18"/></svg>';
          b.type = "button"; b.setAttribute("aria-label", "크게 보기"); im.alt = ""; im.loading = "lazy"; im.decoding = "async"; im.src = "/api/assets/" + it.id + "/thumbnail?size=160"; b.appendChild(im);
          if (it.type === "video") { var pi = el("i"); pi.innerHTML = '<svg viewBox="0 0 24 24" width="14" height="14" fill="currentColor" stroke="none" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M8 5v14l11-7z"/></svg>'; b.appendChild(pi); }
          if (isNew) c.classList.add("new");
          b.onclick = function () { preview(it); };
          x.type = "button"; x.setAttribute("aria-label", "이 링크에서 빼기");
          x.onclick = function () {
            if (isNew) { adds = adds.filter(function (y) { return y.id !== it.id; }); c.remove(); count(); return; }
            if (!drop[it.id] && kept().length <= 1) { toast("사진이 한 장은 남아 있어야 해요"); return; }
            drop[it.id] = !drop[it.id]; c.classList.toggle("off", !!drop[it.id]); x.innerHTML = drop[it.id] ? '<svg viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M9 7L4 12l5 5 M4 12h10a5 5 0 0 1 0 10h-2"/></svg>' : '<svg viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M6 6l12 12M18 6L6 18"/></svg>'; count();
          };
          c.appendChild(b); c.appendChild(x); g.appendChild(c);
        }
        d.items.forEach(function (it) { tile(it, false); });
        addb.onclick = function () {
          var have = {}; all().forEach(function (x) { have[x.id] = 1; });
          pickPhotos(have, LINK_MAX - kept().length, function (picked) {
            picked.forEach(function (it) { if (!have[it.id]) { adds.push(it); tile(it, true); } });
            count();
          });
        };
        d.__adds = function () { return adds.filter(function (x) { return !drop[x.id]; }).map(function (x) { return x.id; }); };
      }
      var ok = el("button", "ft-btn ft-pri", "저장"); ok.type = "button";
      ok.onclick = function () {
        var body = {}, f = F.get();
        if (f.exp !== exp0) { if (f.exp) { var dd = daysTo(f.exp); if (dd < 1) { toast("만료일은 내일 이후로 골라 주세요"); return; } body.days = dd; } else body.days = null; }
        if (f.dl !== !!d.allow_download) body.allow_download = f.dl;
        if (f.pwOn) { if (f.pw) { if (f.pw.length < 6) { toast("비밀번호는 6자 이상이어야 해요"); F.pw.focus(); return; } body.password = f.pw; } else if (!d.has_password) { toast("비밀번호는 6자 이상이어야 해요"); F.pw.focus(); return; } }
        else if (d.has_password) body.password = null;
        if (d.kind === "assets" && Object.keys(drop).some(function (k) { return drop[k]; })) body.asset_ids = d.items.filter(function (x) { return !drop[x.id]; }).map(function (x) { return x.id; });
        var more = d.__adds ? d.__adds() : []; if (more.length) body.add_asset_ids = more;
        if (!Object.keys(body).length) { L.close(); return; }
        ok.disabled = true; ok.textContent = "저장하는 중…";
        api("/api/links/" + id, "PATCH", body).then(function (u) { toast("저장했어요"); L.close(); if (changed) changed(u); }, function () { ok.disabled = false; ok.textContent = "저장"; toast("저장하지 못했어요"); });
      };
      foot.appendChild(ok);
    }).catch(function () { host.textContent = ""; host.appendChild(el("p", "ft-note", "링크를 불러오지 못했어요. 이미 폐기됐거나 만료됐을 수 있어요.")); });
  };
  /* 프로필 메뉴 › 내 공유 링크: 사진·앨범 링크와 업로드 요청 링크를 한 표에서 본다 (0.72.9).
     줄을 누르면 열어서 고치고(업로드 요청 링크는 업로드 현황), 길게 누르면 여러 개를 골라 한 번에 지운다. 지우면 바로 사라지고 스낵바에서 되돌릴 수 있다. */
  T.myLinks = function () {
    var L = layer("내 공유 링크", "ft-upload-full ft-links"), host = L.body, items = [], loaded = false, selMode = false, picked = {}, lastFire = 0;
    var hd = L.box.querySelector(".ft-head"), bar = null;
    host.appendChild(el("p", "ft-note", "불러오는 중…"));
    function key(it) { return it.t + it.l.id; }
    function pickedItems() { return items.filter(function (it) { return picked[key(it)]; }); }
    function setSel(on) {
      selMode = on; if (!on) picked = {};
      L.box.classList.toggle("ft-lsel", on);
      if (on && !bar) buildBar();
      if (bar) bar.hidden = !on;
      draw();
    }
    function buildBar() {
      bar = el("div", "ftk-selbar");
      var x = ib("back", "선택 끝내기"), n = el("b", "ftk-seln", "0개 선택"), all = el("button", "ftk-all", "전체 선택"), del = ib("trash", "선택한 링크 삭제", "ft-ib-d");
      all.type = "button"; x.onclick = function () { setSel(false); };
      all.onclick = function () { var every = items.length && items.every(function (it) { return picked[key(it)]; }); picked = {}; if (!every) items.forEach(function (it) { picked[key(it)] = 1; }); draw(); };
      del.onclick = function () { var sel = pickedItems(); if (!sel.length) { toast("지울 링크를 골라 주세요"); return; } remove(sel); setSel(false); };
      bar.appendChild(x); bar.appendChild(n); bar.appendChild(all); bar.appendChild(del); hd.appendChild(bar);
    }
    /* 지우기: 사진·앨범 링크는 바로 폐기(서버가 30분 동안 복원을 받는다), 업로드 요청 링크는 되돌리기 시간이 끝나면 확정한다 */
    function remove(sel) {
      var gone = {}; sel.forEach(function (it) { gone[key(it)] = 1; });
      items = items.filter(function (it) { return !gone[key(it)]; }); draw();
      var shares = sel.filter(function (it) { return it.t === "s"; }), ups = sel.filter(function (it) { return it.t === "u"; }), failed = false, undone = false;
      var done = Promise.all(shares.map(function (it) { return api("/api/links/" + it.l.id, "DELETE").catch(function () { failed = true; }); }));
      snack(sel.length === 1 ? "링크를 폐기했어요" : "링크 " + sel.length + "개를 폐기했어요", {
        ms: 8000, doneMsg: "링크를 되살렸어요",
        onAction: function () {
          undone = true;
          return done.then(function () { return Promise.all(shares.map(function (it) { return api("/api/links/" + it.l.id + "/restore", "POST"); })); }).then(function () { return load(); });
        },
        onEnd: function () { if (!undone && T.uploadLinkPurge) ups.forEach(function (it) { T.uploadLinkPurge(it.l).catch(function () {}); }); }
      });
      done.then(function () { if (failed) { toast("일부 링크를 폐기하지 못했어요"); load(); } });
    }
    function draw() {
      if (!loaded) return;
      host.textContent = "";
      var cn = hd.querySelector(".ft-cnt");
      if (!cn) { cn = el("span", "ft-cnt"); hd.insertBefore(cn, hd.firstChild); }
      cn.textContent = items.length + "개";
      if (bar) { bar.querySelector(".ftk-seln").textContent = Object.keys(picked).length + "개 선택"; bar.querySelector(".ftk-all").textContent = items.length && items.every(function (it) { return picked[key(it)]; }) ? "선택 해제" : "전체 선택"; }
      if (!items.length) {
        var em = el("div", "gx-empty"); em.innerHTML = '<svg viewBox="0 0 24 24" width="72" height="72" fill="none" stroke="currentColor" stroke-width="1.2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M10 13a5 5 0 0 0 7.5.5l3-3a5 5 0 0 0-7-7l-1.7 1.7M14 11a5 5 0 0 0-7.5-.5l-3 3a5 5 0 0 0 7 7l1.7-1.7M3 3l18 18"/></svg>'; em.appendChild(el("p", "", "공유된 링크가 없어요")); host.appendChild(em);
        if (selMode) setSel(false);
        return;
      }
      var tb = el("div", "ft-lt"), head = el("div", "ft-lt-r ft-lt-h");
      ["대상", "만료일", "열람", "복사", "공유", "삭제"].forEach(function (t) { head.appendChild(el("span", "", t)); }); tb.appendChild(head);
      items.forEach(function (it) {
        var l = it.l, up = it.t === "u", row = el("div", "ft-lt-r ft-lt-go" + (picked[key(it)] ? " sel" : "")), what = el("div", "ft-lt-w"), opts = el("span", "ft-lt-o"), url = up ? (l.path ? linkBase() + l.path : "") : linkUrl(l);
        what.innerHTML = '<i class="ft-lt-ck"></i><i class="ft-lt-i' + (up ? " ft-lt-up" : "") + '">' + svg(up ? "up" : l.kind === "album" ? "album" : "photo", 18) + "</i>";
        var t = el("div", "ft-lt-t");
        if (up) {
          t.appendChild(el("b", "", l.title || l.folder || l.album || "업로드 링크"));
          opts.innerHTML = (l.has_password ? '<i title="비밀번호">' + svg("lock", 13) + "</i>" : "") + '<i title="올라온 파일">' + svg("photo", 13) + "</i><em>" + l.files + "</em>" + (l.status === "active" ? "" : "<em>" + (ST_UP[l.status] || "") + "</em>");
        } else {
          t.appendChild(el("b", "", l.kind === "album" ? (l.album_name || "앨범") : "사진 " + l.count + "장"));
          opts.innerHTML = (l.has_password ? '<i title="비밀번호">' + svg("lock", 13) + "</i>" : "") + (l.allow_download ? '<i title="내려받기 허용">' + svg("dl", 13) + "</i>" : '<i title="보기만" class="ft-lt-ro">' + svg("eye", 13) + "</i>");
        }
        t.appendChild(opts); what.appendChild(t); row.appendChild(what);
        row.appendChild(el("span", "ft-lt-d", ymd(l.expires_at))); row.appendChild(el("span", "ft-lt-v", up ? "-" : String(l.views || 0)));
        var d = ib("trash", "링크 삭제", "ft-ib-d");
        d.onclick = function (e) { e.stopPropagation(); remove([it]); };
        {
          var c = copyBtn(url), sb = shareBtn(url);
          if (up && !l.path) { c.onclick = sb.onclick = function () { toast("이전에 만든 링크는 주소를 다시 볼 수 없어요"); }; c.style.opacity = sb.style.opacity = ".35"; }
          [c, sb].forEach(function (b) { var f = b.onclick; b.onclick = function (e) { e.stopPropagation(); f(e); }; });
          row.appendChild(c); row.appendChild(sb);
        }
        row.appendChild(d);
        /* 길게 누르면 선택 모드, 선택 모드에서는 누를 때마다 고르고 뺀다 */
        var tm = 0, sx = 0, sy = 0, fired = false;
        function stop() { clearTimeout(tm); tm = 0; }
        row.addEventListener("pointerdown", function (e) { if (e.target.closest && e.target.closest(".ft-ib")) return; fired = false; sx = e.clientX; sy = e.clientY; stop(); tm = setTimeout(function () { tm = 0; fired = true; lastFire = Date.now(); picked[key(it)] = 1; if (navigator.vibrate) { try { navigator.vibrate(12); } catch (er) {} } if (selMode) draw(); else setSel(true); }, 480); });
        row.addEventListener("pointermove", function (e) { if (tm && (Math.abs(e.clientX - sx) > 8 || Math.abs(e.clientY - sy) > 8)) stop(); });
        ["pointerup", "pointercancel", "pointerleave"].forEach(function (n) { row.addEventListener(n, stop); });
        row.addEventListener("contextmenu", function (e) { if (fired || tm) e.preventDefault(); });
        row.onclick = function () {
          if (fired) { fired = false; return; }
          if (Date.now() - lastFire < 700) return;
          if (selMode) { if (picked[key(it)]) delete picked[key(it)]; else picked[key(it)] = 1; draw(); return; }
          if (up) { if (T.uploadLinkEdit) T.uploadLinkEdit(l, function () { load(); }); return; }
          T.linkDetail(l.id, function (u) { if (u) items = items.map(function (x) { return x.t === "s" && x.l.id === u.id ? { t: "s", l: Object.assign({}, x.l, u) } : x; }); else items = items.filter(function (x) { return !(x.t === "s" && x.l.id === l.id); }); draw(); });
        };
        tb.appendChild(row);
      });
      host.appendChild(tb);
    }
    var ST_UP = { active: "사용 중", expired: "만료", revoked: "폐기" };
    function load() {
      var p1 = api("/api/links").then(function (r) { return r.links || []; }), p2 = T.uploadLinkFetch ? T.uploadLinkFetch().catch(function () { return []; }) : Promise.resolve([]);
      return Promise.all([p1, p2]).then(function (r) {
        items = r[0].map(function (l) { return { t: "s", l: l }; }).concat(r[1].map(function (l) { return { t: "u", l: l }; }));
        items.sort(function (a, b) { return String(b.l.created_at || "").localeCompare(String(a.l.created_at || "")); });
        loaded = true; draw();
      });
    }
    load().then(function () { if (items.length) toast("줄을 누르면 열어서 고칠 수 있고, 길게 누르면 여러 개를 고를 수 있어요"); }).catch(function () { host.textContent = ""; host.appendChild(el("p", "ft-note", "링크 목록을 불러오지 못했어요.")); });
  };
  function profileEntry() {
    D.querySelectorAll(".gx-menu").forEach(function (m) {
      if (m.querySelector("[data-ft-links]")) return;
      var items = m.querySelectorAll(".gx-menu-item"), ref = items[items.length - 1] || null;
      var b = el("button", "gx-menu-item"); b.type = "button"; b.setAttribute("role", "menuitem"); b.setAttribute("data-ft-links", "1");
      b.innerHTML = '<svg viewBox="0 0 24 24" width="20" height="20" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M10 13a5 5 0 0 0 7.5.5l3-3a5 5 0 0 0-7-7l-1.7 1.7M14 11a5 5 0 0 0-7.5-.5l-3 3a5 5 0 0 0 7 7l1.7-1.7"/></svg><span>내 공유 링크</span>';
      var ic = ref && ref.querySelector("svg"); if (ic) { b.firstChild.setAttribute("class", ic.getAttribute("class") || ""); b.firstChild.setAttribute("width", ic.getAttribute("width") || "20"); b.firstChild.setAttribute("height", ic.getAttribute("height") || "20"); }
      b.onclick = function (e) { e.stopPropagation(); T.myLinks(); };
      m.appendChild(b);
    });
  }
  new MutationObserver(profileEntry).observe(D.documentElement, { childList: true, subtree: true }); profileEntry();
  T.link = function (item) { linkDialog("assets", [item.id]); };
  T.linkMany = function (ids, done) { if (ids && ids.length) linkDialog("assets", ids, null, null, done); };
  T.linkAlbum = function (id, name) { linkDialog("album", null, id, name); };

  /* ---------- 더보기 ---------- */
  T.more = function (item, ctx) {
    var L = layer("더보기", "ft-small ft-menu");
    function m(label, f) { var b = el("button", "ft-mi", label); b.type = "button"; b.onclick = function () { L.close(); setTimeout(f, 220); }; L.body.appendChild(b); }
    if (item.type !== "video" && sh.GxHist) m(sh.GxHist.isOn() ? "히스토그램 숨기기" : "히스토그램 표시", function () { sh.GxHist.toggle(); });
    if (ctx && ctx.album) m("앨범에 추가", ctx.album);
    if (item.motion && item.type !== "video") m("라이브 포토 변환", function () { convertMany([item.id]); });
    m("원본 받기", function () { T.download(item); });   // 0.69.0: 하단 막대는 3개(공유·앨범에 추가·정보)만 두고 앨범에 추가는 여기로 옮겼다 (링크 공유는 하단 막대로, 편집은 아직 "개발 중" 자리표시라 뺐다)
  };
  T.pickFolder = pickFolder;
  T.sure = sure;
  sh.GxFt = T;
  function installQueueEntry(){
    var selectors='button[aria-label*="프로필"],button[title*="프로필"],button[aria-label*="계정"],button[title*="계정"],button[aria-label*="사용자"],button[title*="사용자"],button[aria-label*="profile" i],button[title*="profile" i],button[data-testid*="profile" i]';
    var nodes=D.querySelectorAll(selectors);nodes.forEach(function(n){if(n.__gxQueueAdded)return;n.__gxQueueAdded=1;n.addEventListener("click",function(){setTimeout(function(){var menus=D.querySelectorAll('[role="menu"],.menu,.popover,[role="dialog"]');menus.forEach(function(menu){if(menu.querySelector('[data-gx-upload-queue]'))return;var b=el("button","ft-mi","업로드 대기열");b.type="button";b.setAttribute("data-gx-upload-queue","1");b.onclick=function(e){e.stopPropagation();T.uploadQueue();};menu.appendChild(b);});},40);},true);});
  }
  /* 프로필 메뉴의 업로드 대기열 항목은 up-p42.js 가 만든다 */
}

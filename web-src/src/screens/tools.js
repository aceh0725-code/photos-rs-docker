// 태그·공유·편집·더보기 시트 (sh.GxFt).
// public/assets/ft-p40.js 를 모듈로 옮긴 것이다. 동작은 같고, 시작할 때 lib/core/boot.js 가 install() 을 한 번 부른다.
import { sh } from "../lib/core/shared.js";
import { csrfToken } from "../lib/core/net.js";
import { FX_ICON, fxPlace } from "../lib/core/folders.js";
import { gxMo } from "../lib/core/registry.js";
import { gxFavS, gxFavN } from "../lib/core/backstack.js";
import { snack, notice, hold, unhold } from "../lib/snack.js";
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
    if (full) x.innerHTML = '<svg viewBox="0 0 24 24" width="22" height="22" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M19 12H5M12 19l-7-7 7-7"/></svg>';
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
  /* 0.88.11 (앱 AlertDialog 와 같게): 화면 가운데 카드. 제목 · 본문 · 오른쪽 아래 글자 단추 [취소] [확인]. ✕ 는 없고 바깥·뒤로가기는 취소 */
  function dialog(title) {
    var back = el("div", "ft-back ft-dback"), box = el("div", "ft-dlg"), body = el("div", "ft-db"), acts = el("div", "ft-da");
    box.setAttribute("role", "alertdialog"); box.setAttribute("aria-modal", "true"); box.setAttribute("aria-label", title);
    box.appendChild(el("b", "ft-dt", title)); box.appendChild(body); box.appendChild(acts); back.appendChild(box); D.body.appendChild(back);
    var drop = null, closed = false;
    function close() {
      if (closed) return; closed = true;
      if (drop) { var d = drop; drop = null; try { d(); } catch (e) {} }
      back.classList.remove("on"); setTimeout(function () { back.remove(); }, 180);
    }
    function cancel() { if (W.history && drop) W.history.back(); else close(); }
    if (sh.gxBack) drop = sh.gxBack(close);
    back.addEventListener("click", function (e) { if (e.target === back) cancel(); });
    requestAnimationFrame(function () { back.classList.add("on"); });
    /* 단추: f 가 없으면 취소 */
    function btn(label, f) { var b = el("button", "ft-tb", label); b.type = "button"; b.onclick = function () { if (!f) { cancel(); return; } close(); f(); }; return b; }
    return { body: body, acts: acts, close: close, btn: btn };
  }
  function ask(title, value, ok, label) {
    var L = dialog(title), inp = el("input", "ft-in ft-din"); inp.type = "text"; inp.value = value || ""; inp.maxLength = 100;
    /* 0.82.1: 폴더·태그 이름 칸이 비밀번호(로그인) 칸처럼 뜨지 않게 (자동 완성·비밀번호 관리 앱 제안 끔) */
    inp.name = "gx-item-name"; inp.autocomplete = "off"; inp.spellcheck = false; inp.enterKeyHint = "done";
    ["autocapitalize:off", "autocorrect:off", "data-form-type:other", "data-lpignore:true", "data-1p-ignore:true", "data-bwignore:true"].forEach(function (a) { var k = a.split(":"); inp.setAttribute(k[0], k[1]); });
    var b = L.btn(label || "확인", function () { ok(inp.value.trim()); });
    function sync() { b.disabled = !inp.value.trim(); }
    inp.oninput = sync; sync();
    inp.onkeydown = function (e) { if (e.key === "Enter" && !b.disabled) b.click(); };
    L.body.appendChild(inp); L.acts.appendChild(L.btn("취소")); L.acts.appendChild(b); setTimeout(function () { inp.focus(); inp.select(); }, 200);
  }
  function sure(title, msg, label, ok) {
    var L = dialog(title); L.body.appendChild(el("p", "ft-dp", msg));
    L.acts.appendChild(L.btn("취소")); L.acts.appendChild(L.btn(label, ok));
  }
  /* 0.88.11 (앱 DupAskDialog·LiveAskDialog 와 같게): oks = [[이름, 할 일], …], no = [이름, 할 일] (없으면 "취소").
     확인 단추가 하나면 한 줄에 [no] [ok], 여럿이면 오른쪽에 세로로 쌓고 그 아래에 [no]. 바깥·뒤로가기는 아무것도 하지 않는다 */
  function choose(title, msg, oks, no) {
    var L = dialog(title); L.body.appendChild(el("p", "ft-dp", msg));
    var nb = L.btn(no ? no[0] : "취소", no && no[1]);
    if (oks.length === 1) { L.acts.appendChild(nb); L.acts.appendChild(L.btn(oks[0][0], oks[0][1])); return; }
    L.acts.classList.add("ft-dcol");
    oks.forEach(function (x) { L.acts.appendChild(L.btn(x[0], x[1])); });
    L.acts.appendChild(nb);
  }
  function fname(id, ext) { return "photo-" + id.slice(0, 8) + (ext || ""); }

  /* ---------- 태그 ---------- */
  var T = {};
  sh.gxTg = {};
  function tagsOf(id) { return api("/api/tags/asset/" + id).then(function (r) { sh.gxTg[id] = r.tags.slice(); return r.tags; }); }
  T.tags = function (item, cur, done) {
    var id = item.id, L = layer("태그", "ft-menu"), list = (cur || []).slice(), all = [];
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
  T.renameTag = function (name, done) { ask("태그 이름 바꾸기", name, function (v) { v = v.replace(/^#/, "").trim(); if (!v || v === name) return; api("/api/tags/rename", "POST", { from: name, to: v }).then(function () { done(v); }).catch(function () { toast("이름을 바꾸지 못했어요"); }); }, "바꾸기"); };
  T.deleteTag = function (name, done) {
    sure("태그 지우기", "#" + name + " 태그를 지워요. 사진은 지우지 않아요.", "지우기", function () {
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
  /* 0.88.11 (앱과 같게): 진행은 위쪽 막대 대신 스낵바로. 하는 동안은 "…중" 스낵바가 떠 있고(글만 바뀐다), 끝나면 결과 스낵바(오류는 5초) */
  function dlProg(n, total, msg) { hold(msg); }
  function dlEnd(msg, err) { notice(msg, err); }
  function dlRun(item, done, plain) {
    dlProg(0, 0, "1장 받는 중…");
    (plain ? dlPlain : dlWithPair)(item.id).then(function (p) {
      dlEnd(p === "live" ? "공유 창에서 '이미지 저장'을 누르면 라이브 포토로 저장돼요" : "받기 시작했어요 · 진행은 기기의 다운로드 알림에서 봐요");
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
        else { dlProg(0, 0, "1장 받는 중…"); dlOne("/api/assets/" + item.id + "/original?dl=1"); setTimeout(function () { dlEnd("받기 시작했어요 · 진행은 기기의 다운로드 알림에서 봐요"); if (done) done(); }, 400); }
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
    var total = ids.length, n = 0;
    dlProg(0, total, total.toLocaleString("ko-KR") + "장 받는 중…");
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
      }).then(function () { n++; dlProg(n, total, "받는 중 " + n.toLocaleString("ko-KR") + "/" + total.toLocaleString("ko-KR")); return wait(450); });
    }, Promise.resolve()).then(function () {
      dlEnd(total.toLocaleString("ko-KR") + "장 받기를 시작했어요 · 진행은 기기의 다운로드 알림에서 봐요");
      if (done) done();
    }, function () { dlEnd(total.toLocaleString("ko-KR") + "장 중 " + n.toLocaleString("ko-KR") + "장만 받았어요", true); });
  }
  T.downloadMany = function (ids, done) {
    if (!ids || !ids.length) return;
    if (ids.length === 1) { T.download({ id: ids[0] }, done); return; }
    dlProg(0, 0, "라이브 포토가 있는지 확인하는 중…");
    anyLive(ids).then(function (has) {
      unhold();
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
      dlEnd(bad ? bad.toLocaleString("ko-KR") + "장은 실패했어요" : on ? "즐겨찾기에 담았어요" : "즐겨찾기에서 뺐어요");
      ids.forEach(function (x) { on ? gxFavS.ids.add(x) : gxFavS.ids.delete(x); }); gxFavN();
      try { W.dispatchEvent(new CustomEvent("gx:refresh")); } catch (e) {}
      if (done) done();
    });
  }
  /* 여러 장 선택의 ⋮ 메뉴 (0.69.1): 사진·앨범·폴더 어디서든 같은 메뉴. pre = 호출한 쪽이 넣는 앞쪽 항목, 화면 전용 항목은 sh.gxSelExtra() 가 뒤에 붙인다.
     항목 = { label, f, icon, danger } 이고 왼쪽에 아이콘이 붙는다. */
  var MI = {
    album: "M5 7a3 3 0 0 1 3-3h6M5 7v10a3 3 0 0 0 3 3h11v-7M5 17a3 3 0 0 1 3-3h11M18 2.5v6M15 5.5h6",
    all: "M4 7a3 3 0 0 1 3-3h10a3 3 0 0 1 3 3v10a3 3 0 0 1-3 3H7a3 3 0 0 1-3-3zM8 12.2l3 3 5-6",
    down: "M12 4v11M7 11l5 5 5-5M5 20h14",
    link: "M10 14a4 4 0 0 0 5.7 0l3-3a4 4 0 0 0-5.7-5.7l-1 1M14 10a4 4 0 0 0-5.7 0l-3 3a4 4 0 0 0 5.7 5.7l1-1",
    star: "M12 3.5l2.6 5.4 5.9.8-4.3 4.1 1 5.9L12 16.9 6.8 19.7l1-5.9L3.5 9.7l5.9-.8z",
    starOff: "M12 3.5l2.6 5.4 5.9.8-4.3 4.1 1 5.9L12 16.9 6.8 19.7l1-5.9L3.5 9.7l5.9-.8zM4 4l16 16",
    heart: "M20.8 4.6a5.5 5.5 0 0 0-7.8 0L12 5.7l-1-1.1a5.5 5.5 0 0 0-7.8 7.8l1 1.1L12 21l7.8-7.5 1-1.1a5.5 5.5 0 0 0 0-7.8z",
    heartOff: "M20.8 4.6a5.5 5.5 0 0 0-7.8 0L12 5.7l-1-1.1a5.5 5.5 0 0 0-7.8 7.8l1 1.1L12 21l7.8-7.5 1-1.1a5.5 5.5 0 0 0 0-7.8zM3 3l18 18",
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
    var L = layer(ids.length.toLocaleString("ko-KR") + "장 선택", "ft-small ft-menu ft-notitle");
    function m(label, f, icon, danger) {
      var b = el("button", "ft-mi" + (danger ? " ft-mi-d" : "")); b.type = "button";
      var ic = D.createElementNS("http://www.w3.org/2000/svg", "svg");
      ic.setAttribute("viewBox", "0 0 24 24"); ic.setAttribute("width", "22"); ic.setAttribute("height", "22"); ic.setAttribute("fill", "none"); ic.setAttribute("stroke", "currentColor");
      ic.setAttribute("stroke-width", "1.9"); ic.setAttribute("stroke-linecap", "round"); ic.setAttribute("stroke-linejoin", "round"); ic.setAttribute("aria-hidden", "true"); ic.setAttribute("class", "ft-mi-i");
      var pth = D.createElementNS("http://www.w3.org/2000/svg", "path"); pth.setAttribute("d", MI[icon] || MI.all); ic.appendChild(pth);
      b.appendChild(ic); b.appendChild(el("span", "", label));
      b.onclick = function () { L.close(); setTimeout(f, 220); }; L.body.appendChild(b);
    }
    /* 0.88.9 (앱과 같게): 앨범에 추가 · 즐겨찾기 · 다운로드 · 폴더 이동 · 라이브 포토로 변환 · (앨범 안) 앨범에서 빼기 · 앨범 커버 · 삭제 */
    pre = pre || [];
    pre.slice(0, 1).forEach(function (x) { m(x.label, x.f, x.icon); });
    /* 즐겨찾기는 한 줄만: 선택한 사진이 모두 즐겨찾기에 있으면 "해제", 모두 없거나 일부만 있으면 담기 */
    var allFav = ids.length > 0 && ids.every(function (x) { return gxFavS.ids.has(x); });
    if (allFav) m("즐겨찾기 해제", function () { favMany(ids, false, done); }, "heartOff");
    else m("즐겨찾기", function () { favMany(ids, true, done); }, "heart");
    pre.slice(1).forEach(function (x) { m(x.label, x.f, x.icon); });
    /* 0.82.0: 폴더 이동 (올릴 폴더 고르기 창으로 고른다) */
    m("폴더 이동", function () { moveMany(ids, done); }, "move");
    m("라이브 포토로 변환", function () { convertMany(ids, done); }, "live");
    var ex = sh.gxSelExtra ? sh.gxSelExtra() : [];
    (ex || []).forEach(function (x) { m(x.label, function () { x.f(ids, done); }, x.icon, x.danger); });
    /* 0.80.0: 삭제. 고른 사진이 든 폴더 중 하나라도 쓸 수 없으면 회색 + "삭제 권한이 없습니다". 확인하는 동안도 누를 수 없다. */
    m("삭제", function () { delMany(ids, done); }, "trash", true);
    var row = L.body.lastChild, sub = el("small", "ft-mi-s", "확인하는 중…"), lab = row.lastChild;
    var col = el("span", "ft-mi-c"); row.replaceChild(col, lab); col.appendChild(lab); col.appendChild(sub);
    row.disabled = true; row.classList.add("ft-mi-off");
    api("/api/assets/delete/check", "POST", { ids: ids }).then(function (r) {
      if (r && r.ok) {
        row.disabled = false; row.classList.remove("ft-mi-off");
        sub.remove(); /* 0.88.9 (사용자 결정: 앱과 같게): 권한 안내 글은 보이지 않는다 */
      } else sub.textContent = r && r.disabled ? "삭제가 꺼져 있어요 (관리자 설정)" : r && r.read_only_mount ? "읽기 전용으로 연결된 폴더라 삭제할 수 없어요" : r && r.denied ? "삭제 권한이 없습니다" : "삭제할 수 없는 사진이 있어요" + unkText(r);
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
  /* 0.87.4 (앱과 같게): 폴더 정보(info 가 있을 때) · 여기에 올리기 · 이 안에 새 폴더 · 이름 바꾸기 · 폴더 삭제 */
  T.folderMenu = function (id, name, info) {
    id = +id; if (!id) return;
    var L = layer(name || "폴더", "ft-small ft-menu");
    if (info) menuRow(L, "폴더 정보", "M12 22a10 10 0 1 0 0-20 10 10 0 0 0 0 20zM12 16v-4M12 8h.01", false, function () { L.close(); info(); });
    menuRow(L, "여기에 올리기", "M12 16V4M7 9l5-5 5 5M5 20h14", false, function () { L.close(); setTimeout(function () { T.upload({ folder: id }); }, 220); });
    menuRow(L, "이 안에 새 폴더", "M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z M12 10v6 M9 13h6", false, function () {
      L.close();
      setTimeout(function () { ask("새 폴더 이름", "", function (nm) {
        api("/api/folders/create", "POST", { parent_id: id, name: nm }).then(function () { toast("“" + nm + "” 폴더를 만들었어요"); try { W.dispatchEvent(new CustomEvent("gx:refresh")); } catch (e) {} })
          .catch(function (e) { toast(e && e.status === 409 ? "같은 이름의 폴더가 있어요" : e && e.status === 422 ? "쓸 수 없는 이름이에요" : e && e.status === 403 ? "이 폴더에는 만들 권한이 없어요" : "폴더를 만들지 못했어요"); });
      }, "만들기"); }, 220);
    });
    var ren = menuRow(L, "이름 바꾸기", MI.rename, false, function () {
      L.close();
      setTimeout(function () { ask("폴더 이름 바꾸기", name || "", function (nm) {
        if (nm === name) return;
        api("/api/folders/rename", "POST", { folder_id: id, name: nm }).then(function () { toast("“" + nm + "”(으)로 이름을 바꿨어요"); try { W.dispatchEvent(new CustomEvent("gx:refresh", { detail: { tl: true } })); } catch (e) {} })
          .catch(function (e) { var w = e && e.body && e.body.detail; toast(e && e.status === 409 ? (w === "busy" ? "이 폴더는 다른 작업 중이에요. 잠시 뒤 다시 해 주세요" : "같은 이름의 폴더가 있어요") : e && e.status === 422 ? "쓸 수 없는 이름이에요" : e && e.status === 403 ? (RREASON[w] || "이름을 바꿀 권한이 없습니다") : "이름을 바꾸지 못했어요"); });
      }, "바꾸기"); }, 220);
    });
    var rsub = el("small", "ft-mi-s", "확인하는 중…"); ren._col.appendChild(rsub); ren.disabled = true; ren.classList.add("ft-mi-off");
    var res = null;
    var del = menuRow(L, "폴더 삭제", MI.trash, true, function () {
      if (!res || !res.ok) return;
      L.close();
      var n = res.media;
      setTimeout(function () { sure("“" + (name || "폴더") + "” 삭제", "이 폴더와 안의 사진·동영상 " + n.toLocaleString("ko-KR") + "개를 지워요. 시놀로지 폴더는 휴지통이 켜져 있으면 휴지통으로, library 는 내 폴더의 #recycle 로 옮겨요. 휴지통이 꺼진 폴더에서는 되돌릴 수 없어요.", "폴더 삭제", function () {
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
  /* 0.88.11 (앱 ConvertFlow 와 같게): 확인창 모양. 본문 글 아래 라디오 두 줄, [닫기] [확인], 확인 뒤 같은 창의 본문이 결과 안내로 바뀐다 */
  var CV = [["apple", "아이폰 · 라이브 포토 (사진 + MOV 두 파일)"], ["android", "갤럭시·안드로이드 · 모션 포토 (한 파일)"]];
  var CVSKIP = { already: "이미 그 형식", not_motion: "모션·라이브 포토가 아님", format: "HEIC·JPEG 가 아님", too_big: "너무 큼", name_taken: "같은 이름의 MOV 가 있음" };
  function convertMany(ids, done) {
    if (!ids || !ids.length) return;
    ids = ids.slice();
    var L = dialog("라이브 포토 변환"), pick = "", list = el("div", "ft-drad"), go = el("button", "ft-tb", "확인"), note = el("p", "ft-dp", "어떤 기기에 맞게 바꿀까요?");
    list.setAttribute("role", "radiogroup"); go.type = "button"; go.disabled = true;
    CV.forEach(function (c) {
      var b = el("button", "ft-drad-o"); b.type = "button"; b.setAttribute("role", "radio"); b.setAttribute("aria-checked", "false");
      b.appendChild(el("i")); b.appendChild(el("span", "", c[1]));
      b.onclick = function () { pick = c[0]; go.disabled = false; Array.prototype.forEach.call(list.children, function (x) { x.setAttribute("aria-checked", String(x === b)); }); };
      list.appendChild(b);
    });
    L.body.appendChild(note); L.body.appendChild(list); L.acts.appendChild(L.btn("닫기")); L.acts.appendChild(go);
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
        L.body.appendChild(el("p", "ft-dp", "원본은 변환본으로 바뀌어요. 원본은 시놀로지 휴지통(꺼져 있으면 완전히 삭제) 또는 내 폴더의 #recycle 로 가요. 즐겨찾기·태그·앨범은 그대로예요." + (pick === "android" ? " 영상의 소리는 다시 압축돼요." : "")));
        var run = el("button", "ft-tb ft-tb-err", n + "장 변환 (원본 교체)"); run.type = "button"; L.acts.appendChild(run);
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
    /* 0.88.9 (사용자 결정: 앱과 같게): 한 번에 500장까지(화면 쪽 제한, 서버 한도는 그대로), 문구는 앱 Actions.kt·Net.kt 의 삭제 흐름과 같게.
       안전 절차는 그대로: 지우기 직전에 한 번 더 확인하고(DSM 쓰기 권한), 서버가 주는 확인표가 있어야만 지운다 */
    if (ids.length > 500) { toast("한 번에 500장까지 지울 수 있어요"); return; }
    sure(n + "장 삭제", "서버에서 지워요. 휴지통이 켜진 폴더는 휴지통으로 옮겨지고, 꺼진 폴더는 복구할 수 없어요.", "삭제", function () {
      dlProg(0, 1, "지우는 중…");
      api("/api/assets/delete/check", "POST", { ids: ids }).then(function (c) {
        if (c && c.disabled) { dlEnd("이 서버에서는 삭제가 꺼져 있어요", true); return null; }
        if (!c || !c.ok) {
          var parts = [];
          if (c && c.denied > 0) parts.push("지울 권한(DSM 쓰기 권한)이 없는 사진이 있어요");
          if (c && c.unknown > 0) { var nm = c.unknown_names && c.unknown_names[0] && c.unknown_names[0].name; parts.push("지울 수 있는지 확인하지 못한 사진이 있어요" + (nm ? " (" + nm + ")" : "")); }
          if (c && c.read_only_mount > 0) parts.push("읽기 전용 폴더의 사진이에요");
          dlEnd((parts.length ? parts : ["지울 수 없는 사진이 섞여 있어요"]).join(" · ") + ". 아무것도 지우지 않았어요.", true);
          return null;
        }
        return api("/api/assets/delete", "POST", { ids: ids, ticket: c.ticket });
      }).then(function (r) {
        if (!r) return;
        var d = r.deleted || 0;
        dlEnd(d === ids.length ? n + "장을 삭제했어요" : "일부만 지워졌어요 (" + d + "/" + ids.length + ")", d !== ids.length);
        try { W.dispatchEvent(new CustomEvent("gx:refresh", { detail: { tl: true } })); } catch (e) {}
        if (done) done();
      }).catch(function (e) {
        var st = e && e.status, msg = (e && e.body && e.body.detail) || "";
        dlEnd(st === 401 ? "로그인이 만료됐어요" : st === 403 ? "삭제가 허용되지 않아요 (" + msg + ")" : st === 409 ? "사진이 바뀌었거나 이미 지우는 중이에요. 잠시 뒤에 다시 해 주세요"
          : st === 413 ? "한 번에 지울 수 있는 장수를 넘었어요. 나눠서 지워 주세요" : "삭제하지 못했어요" + (st ? " (" + st + ") " + msg : ""), true);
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
  /* 0.88.11 (앱 ShareProgressBar 와 같게): 공유할 원본을 받는 동안 화면 아래 떠 있는 카드. "원본을 받는 중 (n/N)" + [취소], 그 아래 진행 막대.
     브라우저는 터치 뒤 몇 초만 공유 창을 허용해서, 늦어 거부되면 카드에 [공유] 단추를 붙여 한 번 더 누르게 한다 */
  function shareCard(total) {
    var c = el("div", "ft-shc"), row = el("div", "ft-shc-r"), t = el("span", "ft-shc-t"), x = el("button", "ft-tb", "취소"), bar = el("i", "ft-shc-b"), fill = el("b");
    c.setAttribute("role", "status"); x.type = "button"; bar.appendChild(fill); row.appendChild(t); row.appendChild(x); c.appendChild(row); c.appendChild(bar); D.body.appendChild(c);
    var K = { gone: false };
    K.close = function () { if (K.gone) return; K.gone = true; c.remove(); };
    K.fail = function (msg) { K.close(); notice(msg, true); };
    K.set = function (n) { t.textContent = "원본을 받는 중 (" + n + "/" + total + ")"; fill.style.width = (n * 100 / total) + "%"; };
    K.ready = function (go) { t.textContent = "준비됐어요. 공유를 눌러 주세요"; fill.style.width = "100%"; var b = el("button", "ft-tb", "공유"); b.type = "button"; b.onclick = go; row.appendChild(b); };
    x.onclick = function () { K.close(); notice("공유를 취소했어요"); };
    K.set(0);
    return K;
  }
  T.share = function (item) {
    var t0 = Date.now(), C = shareCard(1);
    var maxMB = 2048; // 0.56.4: 200MB 제한을 2GB 로 (큰 동영상 공유)
    original(item).then(function (o) {
      if (C.gone) return;
      if (o.blob.size > maxMB * 1048576) { C.fail("파일이 커서(" + Math.round(o.blob.size / 1048576) + "MB) 앱으로 바로 공유할 수 없어요. 원본 받기를 쓰세요."); return; }
      C.set(1);
      var name = fname(item.id, EXT[o.type] || "");
      function go() { shareFile(o.blob, name, o.type).then(C.close).catch(function (e) { if (e && e.name === "AbortError") C.close(); else C.fail(shareErr(e)); }); }
      /* 0.79.0: 브라우저는 터치 뒤 약 5초만 공유 창을 허용한다. 그보다 오래 걸렸으면 자동으로 열지 않고 바로 단추를 보여 준다.
         자동 시도가 어떤 이유로든 거부되면(기기마다 오류 이름이 다르다) 닫지 않고 단추를 보여 준다. */
      if (Date.now() - t0 > SHARE_GESTURE_MS) { C.ready(go); return; }
      shareFile(o.blob, name, o.type).then(C.close).catch(function (e) {
        if (e && e.name === "AbortError") { C.close(); return; }
        C.ready(go);
      });
    }).catch(function () { if (!C.gone) C.fail("원본을 불러오지 못했어요."); });
  };

  /* 여러 장 공유: 원본을 차례로 불러와 한 번에 보낸다. 불러오자마자 공유 창을 열고, 거부되면 카드에 [공유] 단추를 붙인다. */
  T.shareMany = function (ids, done) {
    var t0 = Date.now(), MAXN = 30, MAXMB = 2048, files = [], total = 0, i = 0;
    if (ids.length > MAXN) { notice("한 번에 " + MAXN + "장까지 공유할 수 있어요.", true); return; }
    var C = shareCard(ids.length);
    function send() { return navigator.share({ files: files }); }
    function go() { send().then(function () { C.close(); if (done) done(); }).catch(function (e) { if (e && e.name === "AbortError") C.close(); else C.fail(shareErr(e)); }); }
    (function next() {
      if (C.gone) return;
      if (i >= ids.length) {
        if (!(navigator.canShare && navigator.canShare({ files: files }))) { C.fail("이 기기는 여러 장을 바로 공유할 수 없어요. 한 장씩 공유해 주세요."); return; }
        if (Date.now() - t0 > SHARE_GESTURE_MS) { C.ready(go); return; }
        send().then(function () { C.close(); if (done) done(); }).catch(function (e) {
          if (e && e.name === "AbortError") { C.close(); return; }
          C.ready(go);
        });
        return;
      }
      original({ id: ids[i] }).then(function (o) {
        if (C.gone) return;
        total += o.blob.size;
        if (total > MAXMB * 1048576) { C.fail("합계가 " + MAXMB + "MB를 넘어 앱으로 바로 공유할 수 없어요. 장수를 줄여 주세요."); return; }
        files.push(new File([o.blob], fname(ids[i], EXT[o.type] || ""), { type: o.type })); i++; C.set(i); next();
      }).catch(function () { if (!C.gone) C.fail("원본을 불러오지 못했어요."); });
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
      }, "만들기");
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
    photo: '<rect x="3" y="4" width="18" height="16" rx="2"/><circle cx="9" cy="10" r="1.6"/><path d="M21 16l-5-5-8 9"/>',
    link: '<path d="M9 17H7a5 5 0 0 1 0-10h2M15 7h2a5 5 0 0 1 0 10h-2M8 12h8"/>',
    linkoff: '<path d="M9 17H7a5 5 0 0 1-1.8-9.7M15 7h2a5 5 0 0 1 2.6 9.3M8 12h4M3 3l18 18"/>',
    edit: '<path d="M4 20h4L19 9l-4-4L4 16zM14 6l4 4"/>',
    upfile: '<path d="M14 3H7a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h10a2 2 0 0 0 2-2V8zM14 3v5h5M12 18v-6M9.5 14.5 12 12l2.5 2.5"/>',
    plus: '<path d="M12 5v14M5 12h14"/>',
    group: '<circle cx="9" cy="8" r="3"/><path d="M3 20a6 6 0 0 1 12 0M16 5a3 3 0 0 1 0 6M18 20a6 6 0 0 0-2.5-4.9"/>',
    more: '<path d="M12 5h.01M12 12h.01M12 19h.01" stroke-width="2.8"/>'
  };
  function svg(n, sz) { var w = sz || 20; return '<svg viewBox="0 0 24 24" width="' + w + '" height="' + w + '" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">' + IC[n] + "</svg>"; }
  function ib(n, label, cls) { var b = el("button", "ft-ib " + (cls || "")); b.type = "button"; b.setAttribute("aria-label", label); b.title = label; b.innerHTML = svg(n); return b; }
  /* 공유 링크 만들기 (0.87.7, 앱 LinkSheet 와 같게): 아래 시트. 7일 · 30일 · 무제한, 다운로드 허용(기본 켬), 비밀번호(선택) → 만들면 주소를 복사하고 복사 · 보내기 */
  function linkDialog(kind, ids, albumId, name, done) {
    var L = layer("", "ft-small ft-notitle pt-ls"), f = el("div", "pt-le-f"), days = 7, dl = true;
    var many = kind === "assets" ? ids.length : 0;
    f.appendChild(el("b", "pt-ls-t", "링크 만들기"));
    f.appendChild(el("p", "pt-tx sub", kind === "album" ? "이 앨범" : "선택한 사진 " + many + "장" + (many > LINK_MAX ? " (한 링크에는 " + LINK_MAX + "장까지)" : "")));
    var pp = pills([["7일", 7], ["30일", 30], ["무제한", null]], 7, function (v) { days = v; });
    var sw = swRow("다운로드 허용", true, function (v) { dl = v; });
    var pf = field("비밀번호 (선택, 6자 이상)", "password"); pf.input.maxLength = 64;
    var go = el("button", "ft-btn ft-pri pt-ls-go", "링크 만들기"); go.type = "button";
    [pp, sw, pf.node, go].forEach(function (x) { f.appendChild(x); });
    L.body.appendChild(f);
    go.onclick = function () {
      var pv = pf.input.value.trim();
      if (pv && pv.length < 6) { toast("비밀번호는 6자 이상이어야 해요"); pf.input.focus(); return; }
      go.disabled = true; go.textContent = "만드는 중…";
      var body = { kind: kind, days: days, allow_download: dl }; if (pv) body.password = pv;
      if (kind === "album") body.album_id = albumId; else body.asset_ids = ids.slice(0, LINK_MAX);
      api("/api/links", "POST", body).then(function (l) {
        var url = linkUrl(l, l.base);
        [pp, sw, pf.node, go].forEach(function (x) { x.remove(); });
        f.appendChild(el("p", "pt-tx pt-url", url));
        var bs = el("div", "pt-ul-bs"), cp = el("button", "ft-btn ft-pri", "복사"); cp.type = "button";
        cp.onclick = function () { copyText(url).then(function () { toast("링크를 복사했어요"); }, function () { toast("복사하지 못했어요"); }); };
        bs.appendChild(cp);
        if (navigator.share) { var sb = el("button", "pt-ob", "보내기"); sb.type = "button"; sb.onclick = function () { navigator.share({ url: url }).catch(function () {}); }; bs.appendChild(sb); }
        f.appendChild(bs);
        if (pv) f.appendChild(el("p", "pt-tx sub", "비밀번호는 링크와 따로 알려 주세요"));
        copyText(url).then(function () { toast("링크를 복사했어요"); }, function () {});
        if (done) done();   // 링크를 만들었으면 다중선택은 풀린다 (시트는 그대로 남아 복사할 수 있다)
      }).catch(function (e) { go.disabled = false; go.textContent = "링크 만들기"; toast(e && e.status === 404 ? "공유할 수 있는 사진이 없어요" : "링크를 만들지 못했어요"); });
    };
  }
  /* 사진 고르기 (앱 PhotoPicker 와 같게): 3열, 위 막대에 "N장 선택" · 더하기. 이미 든 사진(have)은 옅게 + 체크, 고를 수 없다. 끝에 닿으면 더 받는다 */
  function pickPhotos(have, room, done) {
    var title = "더할 사진 고르기", L = layer(title, "ft-upload-full ft-links pt-pk"), g = el("div", "pt-pk-g"), ok = el("button", "pt-tb pt-pk-ok", "더하기"), sel = {}, order = [], next = null, busy = false, end = el("div", "pt-pk-end");
    ok.type = "button"; ok.disabled = true; L.head.parentNode.insertBefore(ok, L.head);
    L.body.appendChild(g); L.body.appendChild(end);
    function paint() { ok.disabled = !order.length; L.head.textContent = order.length ? order.length + "장 선택" : title; }
    var CK = '<i class="pt-pk-ck"><svg viewBox="0 0 24 24" width="22" height="22" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M12 3a9 9 0 1 0 0 18 9 9 0 0 0 0-18z M8 12l3 3 5-6"/></svg></i>';
    function load() {
      if (busy || next === "") return; busy = true;
      api("/api/timeline?limit=120" + (next ? "&cursor=" + encodeURIComponent(next) : "")).then(function (j) {
        busy = false; next = j.next_cursor || "";
        j.items.forEach(function (it) {
          var c = el("button", "pt-pk-c"), im = el("img");
          c.type = "button"; im.alt = ""; im.loading = "lazy"; im.decoding = "async"; im.src = "/api/assets/" + it.id + "/thumbnail?size=480"; c.appendChild(im);
          if (have[it.id]) { c.classList.add("had"); c.disabled = true; c.insertAdjacentHTML("beforeend", CK); }
          c.onclick = function () {
            if (sel[it.id]) { delete sel[it.id]; order = order.filter(function (x) { return x.id !== it.id; }); c.classList.remove("on"); var k = c.querySelector(".pt-pk-ck"); if (k) k.remove(); }
            else { if (order.length >= room) { toast("더 담을 수 없어요"); return; } sel[it.id] = 1; order.push({ id: it.id, type: it.type }); c.classList.add("on"); c.insertAdjacentHTML("beforeend", CK); }
            paint();
          };
          g.appendChild(c);
        });
        if (next && end.getBoundingClientRect().top < innerHeight + 600) load();
      }).catch(function () { busy = false; toast("사진을 불러오지 못했어요"); });
    }
    if (W.IntersectionObserver) { var io = new IntersectionObserver(function (e) { if (e[0].isIntersecting) load(); }, { rootMargin: "600px" }); io.observe(end); L.onClose = function () { io.disconnect(); }; }
    ok.onclick = function () { var r = order.slice(); L.close(); done(r); };
    load();
  }
  /* 0.87.7 (앱과 같게): 앱의 칩 · 밖 테두리 입력칸 · 스위치 줄. 업로드 링크 화면도 함께 쓴다 */
  function pills(opts, val, set) {
    var w = el("div", "pt-pills");
    function draw() { w.textContent = ""; opts.forEach(function (o) { var b = el("button", "pt-pill" + (o[1] === val ? " on" : ""), o[0]); b.type = "button"; b.onclick = function () { val = o[1]; draw(); set(val); }; w.appendChild(b); }); }
    draw(); return w;
  }
  function field(label, type) {
    var w = el("label", "pt-of"), i = el("input"); i.type = type || "text"; i.placeholder = " "; i.spellcheck = false;
    if (type === "password") { i.autocomplete = "new-password"; i.setAttribute("autocapitalize", "off"); }
    w.appendChild(i); w.appendChild(el("span", "", label)); return { node: w, input: i };
  }
  function swRow(label, on, f) {
    var r = el("div", "pt-swr"), b = el("button", "gs-sw" + (on ? " on" : ""));
    b.type = "button"; b.setAttribute("role", "switch"); b.setAttribute("aria-checked", on ? "true" : "false"); b.setAttribute("aria-label", label); b.appendChild(el("span", "gs-sw-k"));
    b.onclick = function () { on = !on; b.classList.toggle("on", on); b.setAttribute("aria-checked", on ? "true" : "false"); f(on); };
    r.appendChild(el("span", "", label)); r.appendChild(b); return r;
  }
  function untilTx(l) { if (!l.expires_at) return "기간 제한 없음"; var d = new Date(l.expires_at); return d.getFullYear() + ". " + (d.getMonth() + 1) + ". " + d.getDate() + ".까지"; }
  T.ptPills = pills; T.ptField = field; T.ptSwRow = swRow; T.ptUntil = untilTx;
  var KEEP = -1;
  /* 공유 링크 설정 (앱 LinkEditScreen 과 같게): 만료일 · 다운로드 허용 · 비밀번호 · 담긴 사진(누르면 빼거나 되돌림, 사진 더하기) */
  T.linkDetail = function (id, changed) {
    var L = layer("링크 설정", "ft-upload-full ft-links ftk pt-le"), host = L.body, foot = el("div", "ft-foot"); L.box.appendChild(foot);
    host.appendChild(el("p", "ft-note", "불러오는 중…"));
    api("/api/links/" + id).then(function (d) {
      host.textContent = "";
      var days = KEEP, dl = !!d.allow_download, pwOn = !!d.has_password, drop = {}, adds = [], assets = d.kind !== "album";
      var top = el("div", "pt-le-f");
      top.appendChild(el("p", "pt-tx", "만료일 · 지금 " + untilTx(d)));
      top.appendChild(pills([["그대로", KEEP], ["7일", 7], ["30일", 30], ["무제한", null]], KEEP, function (v) { days = v; }));
      top.appendChild(swRow("다운로드 허용", dl, function (v) { dl = v; }));
      var pf = field(d.has_password ? "새 비밀번호 (비워 두면 그대로)" : "비밀번호 (6자 이상)", "password"); pf.input.maxLength = 64; pf.node.hidden = !pwOn;
      top.appendChild(swRow("비밀번호", pwOn, function (v) { pwOn = v; pf.node.hidden = !v; if (v) pf.input.focus(); }));
      top.appendChild(pf.node);
      host.appendChild(top);
      if (!assets) top.appendChild(el("p", "pt-tx sub", "앨범 · " + (d.album_name || "") + ". 앨범에 사진을 더하거나 빼면 링크에도 바로 반영돼요."));
      else {
        var hr = el("div", "pt-le-h"), cnt = el("span", "pt-tx"), more = el("button", "pt-tb", "사진 더하기"), g = el("div", "pt-le-g");
        more.type = "button"; hr.appendChild(cnt); hr.appendChild(more); top.appendChild(hr); host.appendChild(g);
        var kept = function () { return d.items.filter(function (x) { return !drop[x.id]; }).length + adds.length; };
        var count = function () { cnt.textContent = "사진 " + kept() + "장 · 누르면 빼거나 되돌려요"; };
        var X = '<svg viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" aria-hidden="true"><path d="M6 6l12 12M18 6L6 18"/></svg>',
          R = '<svg viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M3 12a9 9 0 1 0 3-6.7L3 8 M3 3v5h5"/></svg>';
        var tile = function (it, isNew) {
          var c = el("button", "pt-le-c"), im = el("img"), x = el("i", "pt-le-x");
          c.type = "button"; im.alt = ""; im.loading = "lazy"; im.decoding = "async"; im.src = "/api/assets/" + it.id + "/thumbnail?size=480"; x.innerHTML = X;
          c.appendChild(im); c.appendChild(x);
          c.onclick = function () {
            if (isNew) { adds = adds.filter(function (y) { return y.id !== it.id; }); c.remove(); count(); return; }
            if (!drop[it.id] && kept() <= 1) { toast("사진이 한 장은 남아 있어야 해요"); return; }
            drop[it.id] = !drop[it.id]; c.classList.toggle("off", !!drop[it.id]); x.innerHTML = drop[it.id] ? R : X; x.setAttribute("aria-label", drop[it.id] ? "되돌리기" : "빼기"); count();
          };
          g.appendChild(c);
        };
        d.items.forEach(function (it) { tile(it, false); });
        more.onclick = function () {
          var have = {}; d.items.concat(adds).forEach(function (x) { have[x.id] = 1; });
          pickPhotos(have, LINK_MAX - kept(), function (picked) { picked.forEach(function (it) { if (!have[it.id]) { adds.push(it); tile(it, true); } }); count(); });
        };
        count();
      }
      var ok = el("button", "ft-btn ft-pri", "저장"); ok.type = "button";
      ok.onclick = function () {
        var body = {}, p = pf.input.value.trim();
        if (days !== KEEP) body.days = days;
        if (dl !== !!d.allow_download) body.allow_download = dl;
        if (pwOn) { if ((p && p.length < 6) || (!p && !d.has_password)) { toast("비밀번호는 6자 이상이어야 해요"); pf.input.focus(); return; } if (p) body.password = p; }
        else if (d.has_password) body.password = null;
        if (assets && Object.keys(drop).some(function (k) { return drop[k]; })) body.asset_ids = d.items.filter(function (x) { return !drop[x.id]; }).map(function (x) { return x.id; });
        if (assets && adds.length) body.add_asset_ids = adds.map(function (x) { return x.id; });
        if (!Object.keys(body).length) { L.close(); return; }
        ok.disabled = true; ok.textContent = "저장하는 중…";
        api("/api/links/" + id, "PATCH", body).then(function (u) { toast("저장했어요"); L.close(); if (changed) changed(u); }, function () { ok.disabled = false; ok.textContent = "저장"; toast("저장하지 못했어요"); });
      };
      foot.appendChild(ok);
    }).catch(function () { host.textContent = ""; host.appendChild(el("p", "ft-note", "링크를 불러오지 못했어요. 이미 폐기됐거나 만료됐을 수 있어요.")); });
  };
  /* 프로필 메뉴 › 내 공유 링크: 사진·앨범 링크와 업로드 요청 링크를 한 표에서 본다 (0.72.9).
     줄을 누르면 열어서 고치고(업로드 요청 링크는 업로드 현황), 길게 누르면 여러 개를 골라 한 번에 지운다. 지우면 바로 사라지고 스낵바에서 되돌릴 수 있다. */
  /* 0.87.0 (앱과 같게): 머리글 "+" 가 여는 만들기 시트. 앨범 / 업로드 / 업로드 요청 링크 */
  /* 0.87.1: 앱과 같은 아래 시트 메뉴 (손잡이, 제목은 있을 때만). 줄: [글자, 아이콘 경로, 누를 때, 오른쪽 작은 글자] */
  T.sheetMenu = function (title, rows, cls) {
    var L = layer(title || "", "ft-small ft-menu" + (title ? "" : " ft-notitle") + (cls ? " " + cls : ""));
    function m(label, icon, f, sub) {
      var b = el("button", "ft-mi"); b.type = "button";
      b.innerHTML = '<svg class="ft-mi-i" viewBox="0 0 24 24" width="22" height="22" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="' + icon + '"/></svg>';
      b.appendChild(el("span", "", label));
      if (sub) b.appendChild(el("small", "ft-mi-r", sub));
      b.onclick = function () { L.close(); setTimeout(f, 220); }; L.body.appendChild(b);
    }
    (rows || []).forEach(function (r) { m(r[0], r[1], r[2], r[3]); });
    return { L: L, add: m };
  };
  T.createMenu = function () {
    var m = T.sheetMenu("", []).add;
    m("앨범", "M6 3h12a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2z M8 15l3-3 2 2 3-3 M10 3v6l2-1.5L14 9V3", function () { if (sh.gxNewAlbumGo) sh.gxNewAlbumGo(); });
    m("업로드", "M12 16V4M7 9l5-5 5 5M5 20h14", function () { T.upload(); });
    /* 0.88.11 (앱 CreateSheet 와 같게): 올리는 중이면 "업로드" 줄 오른쪽에 남은 개수 뱃지 */
    var upN = T.upLive ? T.upLive() : 0;
    if (upN) { var rows = D.querySelectorAll(".ft-menu .ft-mi"); rows[rows.length - 1].appendChild(el("em", "ft-badge", String(upN))); }   // 0.87.5: 앱처럼 올리기 화면(올릴 위치 · 사진·동영상 선택)을 바로 연다
    if (T.uploadLinkNew) m("업로드 요청 링크", "M14 3H7a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h10a2 2 0 0 0 2-2V8z M14 3v5h5 M12 18v-6 M9.5 14.5 12 12l2.5 2.5", function () { T.uploadLinkNew(); });
  };
  T.myLinks = function () {
    var L = layer("공유", "ft-upload-full ft-links"), host = L.body, items = [], loaded = false, selMode = false, picked = {}, lastFire = 0;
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
      del.onclick = function () { var sel = pickedItems(); if (!sel.length) { toast("지울 링크를 골라 주세요"); return; } sure("링크 " + sel.length + "개 정리", "사진·앨범 링크는 폐기하고 30분 안에는 되살릴 수 있어요. 업로드 요청 링크는 목록에서도 지워지며 되살릴 수 없어요. 올라온 파일은 그대로예요.", "정리", function () { remove(sel); setSel(false); }); };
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
    /* 0.87.4 (앱과 같게): 파트너와 공유 · 내 공유 링크(사용 중인 것) · 업로드 요청 링크(새로 만들기). 줄을 누르면 주소 복사, ✏ 는 설정, 끊긴 고리는 폐기 */
    function until(l) { if (!l.expires_at) return "기간 제한 없음"; var d = new Date(l.expires_at); return d.getFullYear() + ". " + (d.getMonth() + 1) + ". " + d.getDate() + ".까지"; }
    function line(it, icon, title, sub, edit, cut) {
      var row = el("div", "pt-lk" + (picked[key(it)] ? " sel" : "")), m = el("button", "pt-lk-m"), t = el("span", "pt-lk-t");
      m.type = "button"; m.innerHTML = (selMode ? '<i class="ft-lt-ck"></i>' : "") + svg(icon, 24);
      t.appendChild(el("b", "", title)); t.appendChild(el("small", "", sub)); m.appendChild(t); row.appendChild(m);
      if (!selMode) { var e1 = ib("edit", "링크 설정"); e1.onclick = edit; row.appendChild(e1); row.appendChild(cut); }
      m.onclick = function () {
        if (Date.now() - lastFire < 700) return;
        if (selMode) { if (picked[key(it)]) delete picked[key(it)]; else picked[key(it)] = 1; draw(); return; }
        var url = it.l.path ? (it.t === "u" ? linkBase() + it.l.path : linkUrl(it.l)) : "";
        if (!url) { toast("이 링크는 주소를 다시 볼 수 없어요"); return; }
        copyText(url).then(function () { toast("링크를 복사했어요"); }).catch(function () { toast("복사하지 못했어요"); });
      };
      /* 길게 누르면 여러 개 정리(선택 모드) */
      var tm = 0, sx = 0, sy = 0;
      function stop() { clearTimeout(tm); tm = 0; }
      m.addEventListener("pointerdown", function (e) { sx = e.clientX; sy = e.clientY; stop(); tm = setTimeout(function () { tm = 0; lastFire = Date.now(); picked[key(it)] = 1; setSel(true); }, 480); });
      m.addEventListener("pointermove", function (e) { if (tm && (Math.abs(e.clientX - sx) > 8 || Math.abs(e.clientY - sy) > 8)) stop(); });
      ["pointerup", "pointercancel", "pointerleave"].forEach(function (n) { m.addEventListener(n, stop); });
      m.addEventListener("contextmenu", function (e) { e.preventDefault(); });
      host.appendChild(row);
    }
    function draw() {
      if (!loaded) return;
      host.textContent = "";
      if (bar) { bar.querySelector(".ftk-seln").textContent = Object.keys(picked).length + "개 선택"; bar.querySelector(".ftk-all").textContent = items.length && items.every(function (it) { return picked[key(it)]; }) ? "선택 해제" : "전체 선택"; }
      if (!selMode) {
        var pr = el("div", "pt-lk"), pm = el("button", "pt-lk-m");
        pm.type = "button"; pm.innerHTML = svg("group", 24) + '<span class="pt-lk-t"><b>파트너와 공유</b></span>'; pm.onclick = function () { toast("개발 중입니다"); };
        pr.appendChild(pm); host.appendChild(pr);
      }
      /* 0.88.14 (앱 0.21.28 과 같게): 구역 제목 없이 한 목록. 공유 링크(사용 중)와 업로드 요청 링크를 만든 때 내림차순으로 섞고, 앞 아이콘으로 가른다. 맨 위 행이 업로드 요청 링크 만들기 */
      if (T.uploadLinkNew && !selMode) {
        var nr = el("div", "pt-lk"), nm = el("button", "pt-lk-m");
        nm.type = "button"; nm.innerHTML = svg("plus", 24) + '<span class="pt-lk-t"><b>업로드 요청 링크 만들기</b></span>'; nm.onclick = function () { T.uploadLinkNew(function () { load(); }); };
        nr.appendChild(nm); host.appendChild(nr);
      }
      if (!items.length) host.appendChild(el("p", "pt-lk-n", "만든 링크가 없어요"));
      items.forEach(function (it) {
        var l = it.l;
        if (it.t === "s") {
          var v = l.views || 0, cut = ib("linkoff", "링크 폐기");
          cut.onclick = function () { sure("링크 폐기", "이 링크로는 더 이상 쓸 수 없게 돼요.", "폐기", function () { remove([it]); }); };
          line(it, "link", l.kind === "album" ? "앨범 · " + (l.album_name || "") : "사진 " + l.count + "장",
            [until(l), l.allow_download ? "다운로드 가능" : "열람만", l.has_password ? "비밀번호" : null, v > 0 ? "열람 " + v + "회" : null].filter(Boolean).join(" · "),
            function () { T.linkDetail(l.id, function (u) { if (u) items = items.map(function (x) { return x.t === "s" && x.l.id === u.id ? { t: "s", l: Object.assign({}, x.l, u) } : x; }); else items = items.filter(function (x) { return !(x.t === "s" && x.l.id === l.id); }); draw(); }); }, cut);
        } else {
          var act = l.status === "active", cut2 = ib(act ? "linkoff" : "trash", act ? "링크 폐기" : "목록에서 삭제");
          cut2.onclick = function () { if (act) sure("링크 폐기", "이 링크로는 더 이상 쓸 수 없게 돼요.", "폐기", function () { remove([it]); }); else sure("링크 삭제", "목록에서 지워요. 올라온 파일은 그대로 있어요.", "삭제", function () { remove([it]); }); };
          line(it, "upfile", l.title || l.folder || "업로드 링크", (ST_UP[l.status] || l.status) + " · 파일 " + (l.files || 0) + "개 · " + until(l),
            function () { if (T.uploadLinkEdit) T.uploadLinkEdit(l, function () { load(); }); }, cut2);
        }
      });
      if (selMode && !items.length) setSel(false);
    }
    var ST_UP = { active: "사용 중", expired: "만료", revoked: "폐기" };
    function load() {
      var p1 = api("/api/links").then(function (r) { return r.links || []; }), p2 = T.uploadLinkFetch ? T.uploadLinkFetch().catch(function () { return []; }) : Promise.resolve([]);
      return Promise.all([p1, p2]).then(function (r) {
        items = r[0].filter(function (l) { return (l.status || "active") === "active"; }).map(function (l) { return { t: "s", l: l }; }).concat(r[1].map(function (l) { return { t: "u", l: l }; }));
        items.sort(function (a, b) { return String(b.l.created_at || "").localeCompare(String(a.l.created_at || "")); });
        loaded = true; draw();
      });
    }
    var mo = ib("more", "더보기", "pt-lk-more"); mo.onclick = function () { T.sheetMenu("", [["여러 링크 정리", "M4 6h16M4 12h10M4 18h6", function () { setSel(true); }]]); }; hd.insertBefore(mo, hd.firstChild);
    load().catch(function () { host.textContent = ""; host.appendChild(el("p", "ft-note", "링크 목록을 불러오지 못했어요.")); });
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
    var L = layer("더보기", "ft-small ft-menu ft-notitle");
    function m(label, f) { var b = el("button", "ft-mi", label); b.type = "button"; b.onclick = function () { L.close(); setTimeout(f, 220); }; L.body.appendChild(b); }
    if (item.type !== "video" && sh.GxHist) m(sh.GxHist.isOn() ? "히스토그램 숨기기" : "히스토그램 표시", function () { sh.GxHist.toggle(); });
    if (item.motion && item.type !== "video") m("라이브 포토 변환", function () { convertMany([item.id]); });
    m("다운로드", function () { T.download(item); });
    /* 0.88.9 (앱과 같게): 크게 보기 ⋮ 에도 삭제. 지우면 크게 보기를 닫는다 */
    if (ctx && ctx.deleted) m("삭제", function () { delMany([item.id], ctx.deleted); });   // 0.69.0: 하단 막대는 3개(공유·앨범에 추가·정보)만 두고 앨범에 추가는 여기로 옮겼다 (링크 공유는 하단 막대로, 편집은 아직 "개발 중" 자리표시라 뺐다)
  };
  T.pickFolder = pickFolder;
  T.sure = sure;
  T.ask = ask;
  T.choose = choose;
  sh.GxFt = T;
  function installQueueEntry(){
    var selectors='button[aria-label*="프로필"],button[title*="프로필"],button[aria-label*="계정"],button[title*="계정"],button[aria-label*="사용자"],button[title*="사용자"],button[aria-label*="profile" i],button[title*="profile" i],button[data-testid*="profile" i]';
    var nodes=D.querySelectorAll(selectors);nodes.forEach(function(n){if(n.__gxQueueAdded)return;n.__gxQueueAdded=1;n.addEventListener("click",function(){setTimeout(function(){var menus=D.querySelectorAll('[role="menu"],.menu,.popover,[role="dialog"]');menus.forEach(function(menu){if(menu.querySelector('[data-gx-upload-queue]'))return;var b=el("button","ft-mi","업로드 대기열");b.type="button";b.setAttribute("data-gx-upload-queue","1");b.onclick=function(e){e.stopPropagation();T.uploadQueue();};menu.appendChild(b);});},40);},true);});
  }
  /* 프로필 메뉴의 업로드 대기열 항목은 up-p42.js 가 만든다 */
}

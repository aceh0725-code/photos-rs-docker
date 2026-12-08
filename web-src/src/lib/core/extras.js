// 설정의 속도 측정, 뷰어 닫을 때 소리 끄기, 로그인 실패 이유·연결 확인.
// public/assets/rs-p1.js 를 모듈로 옮긴 것이다. 동작은 같고, 시작할 때 lib/core/boot.js 가 install() 을 한 번 부른다.
import { sh } from "./shared.js";
import { csrfToken } from "./net.js";
/* 0.56.4 덧붙임 (Rust 백엔드에서 새로 생긴 기능을 예전 화면에 끼워 넣는다). 번들은 건드리지 않는다.
 *  - 설정 > 문제 해결 아래에 '속도 측정' 칸을 붙인다 (서버 진단은 0.56.4 에서 사용자 요청으로 뺐다) (예전 설정 화면과 같은 gs-sec / gs-rows 모양).
 *  - 크게 보기를 닫으면 동영상 소리를 끄고, 남은 뷰어 기록을 지운다 (닫은 뒤 뒤로가기가 같은 화면을 또 보여 주던 문제).
 *  - 로그인 화면: 로그인이 실패하면 서버 응답 코드와 이유를 한 줄 더 보여 주고, '연결 확인'으로 로그인 없이 서버·DB·DSM·주소 설정을 본다.
 * 속도 측정은 서버 메모리의 의미 없는 바이트만 주고받아 NAS 디스크를 쓰지 않는다. 진단은 읽기만 한다. */
export function install() {
  if (sh.rsP1) return; sh.rsP1 = 1;
  var W = window, D = document, MB = 1048576;
  function el(t, c, x) { var e = D.createElement(t); if (c) e.className = c; if (x != null) e.textContent = x; return e; }
  function now() { return performance.now(); }
  function csrf() { return csrfToken || ""; }

  var st = el("style");
  st.textContent =
    ".rs-pre{white-space:pre-wrap;word-break:break-all;font:11px/1.45 ui-monospace,Menlo,monospace;margin:0;padding:10px 12px;border-radius:10px;background:var(--bx-bg2,rgba(127,127,127,.1));max-height:60vh;overflow:auto;user-select:text;-webkit-user-select:text}" +
    ".rs-bar{height:6px;border-radius:3px;background:rgba(127,127,127,.2);overflow:hidden;margin-top:6px}.rs-bar i{display:block;height:100%;background:#2563eb;width:0;transition:width .15s}" +
    ".rs-res{display:flex;gap:10px;width:100%}.rs-res div{flex:1;display:flex;flex-direction:column;align-items:center;gap:2px}.rs-res b{font-size:22px;font-weight:700}" +
    ".rs-login{margin-top:10px;text-align:left;font-size:12px}.rs-login button{background:none;border:0;padding:4px 0;color:#2563eb;text-decoration:underline;font:inherit;cursor:pointer}" +
    ".rs-why{color:#dc2626;font-size:12px;margin-top:6px;word-break:break-all}";
  D.head.appendChild(st);

  /* ---------------- 속도 측정 ---------------- */
  function ping() {
    var t = [], i = 0;
    return new Promise(function (ok, bad) {
      (function one() {
        var t0 = now();
        fetch("/healthz", { cache: "no-store" }).then(function () {
          t.push(now() - t0);
          if (++i < 5) one(); else { t.sort(function (a, b) { return a - b; }); ok(t[2]); }
        }, bad);
      })();
    });
  }
  function downOnce(mb, prog) {
    return fetch("/api/speedtest/down?mb=" + mb, { cache: "no-store", credentials: "same-origin" }).then(function (res) {
      if (!res.ok || !res.body) throw new Error(String(res.status));
      var rd = res.body.getReader(), got = 0, t0 = 0;
      function step() {
        return rd.read().then(function (r) {
          if (r.done) { var sec = Math.max(0.001, (now() - t0) / 1000); return got * 8 / sec / 1e6; }
          if (!t0) t0 = now();
          got += r.value.length; prog(got / (mb * MB));
          return step();
        });
      }
      return step();
    });
  }
  function noise(bytes) {
    var chunk = new Uint8Array(MB);
    for (var i = 0; i < MB; i += 65536) crypto.getRandomValues(chunk.subarray(i, i + 65536));
    var parts = [];
    for (var j = 0; j < bytes / MB; j++) parts.push(chunk);
    return new Blob(parts, { type: "application/octet-stream" });
  }
  function upOnce(mb, prog) {
    return new Promise(function (ok, bad) {
      var x = new XMLHttpRequest(), t0 = 0;
      x.open("POST", "/api/speedtest/up");
      x.setRequestHeader("X-CSRF-Token", csrf());
      x.upload.onprogress = function (e) { if (!t0) t0 = now(); prog(e.loaded / (mb * MB)); };
      x.onload = function () {
        if (x.status !== 200) return bad(new Error(String(x.status)));
        ok(mb * MB * 8 / Math.max(0.001, (now() - (t0 || now())) / 1000) / 1e6);
      };
      x.onerror = function () { bad(new Error("network")); };
      x.send(noise(mb * MB));
    });
  }
  /* 처음 2MB 로 대략 속도를 본 뒤 약 3초 걸리는 크기로 한 번 더 잰다 */
  function measure(once, prog, max) {
    return once(2, function (p) { prog(p * 0.2); }).then(function (first) {
      var mb = Math.max(2, Math.min(max, Math.round(first * 1e6 * 3 / 8 / MB)));
      return once(mb, function (p) { prog(0.2 + p * 0.8); }).then(function (second) { return Math.max(first, second); });
    });
  }
  var r1 = function (n) { return Math.round(n * 10) / 10; };

  function speedSection() {
    var sec = el("div", "gs-sec"); sec.appendChild(el("span", null, "속도 측정"));
    var rows = el("div", "gs-rows");
    var info = el("div", "gs-row gs-col"); info.appendChild(el("span", "gs-sm", "이 기기와 NAS 사이의 속도를 재요. NAS 디스크는 쓰지 않고, 모바일 데이터면 약 150MB 를 써요."));
    var row = el("div", "gs-row"), col = el("div", "gx-col"), k = el("span", "gs-k", "올리기·내려받기 속도"), sm = el("span", "gs-sm", "");
    var bar = el("div", "rs-bar"), fill = el("i"); bar.appendChild(fill); bar.style.display = "none";
    col.appendChild(k); col.appendChild(sm); col.appendChild(bar);
    var btn = el("button", "gs-act", "측정 시작"); btn.type = "button";
    row.appendChild(col); row.appendChild(btn);
    var res = el("div", "gs-row"); res.style.display = "none";
    rows.appendChild(info); rows.appendChild(row); rows.appendChild(res);
    var NAMES = { ping: "응답 시간", down: "내려받기", up: "올리기" };
    function show(step, p) { sm.textContent = NAMES[step] + " · " + Math.round(p * 100) + "%"; fill.style.width = Math.round(p * 100) + "%"; }
    btn.onclick = function () {
      if (btn.disabled) return;
      btn.disabled = true; btn.textContent = "재는 중…"; bar.style.display = ""; res.style.display = "none";
      var out = {};
      show("ping", 0);
      ping().then(function (ms) {
        out.ping = Math.round(ms);
        return measure(downOnce, function (p) { show("down", p); }, 100);
      }).then(function (d) {
        out.down = r1(d);
        return measure(upOnce, function (p) { show("up", p); }, 50);
      }).then(function (u) {
        out.up = r1(u);
        res.innerHTML = "";
        var box = el("div", "rs-res");
        [[out.down, "Mbps 내려받기"], [out.up, "Mbps 올리기"], [out.ping, "ms 응답 시간"]].forEach(function (x) {
          var d = el("div"); d.appendChild(el("b", null, String(x[0]))); d.appendChild(el("span", "gs-sm", x[1])); box.appendChild(d);
        });
        res.appendChild(box); res.style.display = "";
        sm.textContent = "100MB 동영상 기준: 받기 " + Math.max(1, Math.round(800 / out.down)) + "초 · 올리기 " + Math.max(1, Math.round(800 / out.up)) + "초";
      }).catch(function (e) {
        sm.textContent = "측정하지 못했어요 (" + (e && e.message) + ")";
      }).then(function () {
        btn.disabled = false; btn.textContent = "다시 측정"; bar.style.display = "none";
      });
    };
    rows.appendChild(thumbRow());
    return [sec, rows];
  }

  /* 썸네일 받기: 화면 하나(40장)를 묶음 한 번으로 받을 때와 한 장씩 받을 때. 기기 저장소는 거치지 않는다 (매번 서버에서). */
  function thumbRow() {
    var row = el("div", "gs-row"), col = el("div", "gx-col"), k = el("span", "gs-k", "썸네일 받기 속도"), sm = el("span", "gs-sm", "사진 40장(화면 하나)을 받는 시간");
    col.appendChild(k); col.appendChild(sm);
    var btn = el("button", "gs-act", "측정 시작"); btn.type = "button";
    row.appendChild(col); row.appendChild(btn);
    btn.onclick = function () {
      if (btn.disabled) return;
      btn.disabled = true; btn.textContent = "재는 중…"; sm.textContent = "사진 고르는 중…";
      var ids = [], ram = "";
      getJson("/api/timeline?limit=200&scope=all").then(function (j) {
        var it = (j && j.items || []).filter(function (x) { return x.type !== "video"; });
        for (var i = 0; i < 40 && it.length; i++) ids.push(it.splice(Math.floor(Math.random() * it.length), 1)[0].id);
        if (!ids.length) throw new Error("사진 없음");
        sm.textContent = "묶음으로 받는 중…";
        var t0 = now();
        return fetch("/api/thumbs?size=480&ids=" + ids.join(","), { credentials: "same-origin", cache: "no-store" }).then(function (r) {
          ram = r.headers.get("x-thumb-ram") || "";
          return r.arrayBuffer().then(function (b) { return { ms: now() - t0, kb: b.byteLength / 1024, ok: r.ok }; });
        });
      }).then(function (bat) {
        sm.textContent = "한 장씩 받는 중…";
        var bust = "&rs=" + Date.now(), t0 = now();
        return Promise.all(ids.map(function (id) {
          return fetch("/api/assets/" + id + "/thumbnail?size=480" + bust, { credentials: "same-origin", cache: "no-store" }).then(function (r) { return r.arrayBuffer(); });
        })).then(function () { return [bat, now() - t0]; });
      }).then(function (x) {
        var bat = x[0], one = x[1], rp = ram.split(",");
        sm.textContent = (bat.ok ? "묶음 " + Math.round(bat.ms) + "ms" : "묶음 실패") + " · 한 장씩 " + Math.round(one) + "ms · " + Math.round(bat.kb) + "KB" +
          (rp.length === 3 ? " · 서버 메모리 " + rp[0] + "장 (" + rp[1] + "/" + rp[2] + "MB)" : "");
      }).catch(function (e) {
        sm.textContent = "측정하지 못했어요 (" + (e && e.message) + ")";
      }).then(function () { btn.disabled = false; btn.textContent = "다시 측정"; });
    };
    return row;
  }

  /* ---------------- 공통 ---------------- */
  function getJson(url) {
    return fetch(url, { credentials: "same-origin", cache: "no-store" }).then(function (r) {
      return r.json().catch(function () { return null; }).then(function (j) {
        if (!r.ok) { var e = new Error((j && j.detail) || ("HTTP " + r.status)); e.status = r.status; throw e; }
        return j;
      });
    });
  }
  function copy(text) {
    if (navigator.clipboard && navigator.clipboard.writeText) return navigator.clipboard.writeText(text).catch(function () { fallback(); });
    fallback();
    function fallback() { var t = el("textarea"); t.value = text; D.body.appendChild(t); t.select(); try { D.execCommand("copy"); } catch (e) {} t.remove(); }
    return Promise.resolve();
  }
  function mountSettings() {
    if (D.querySelector(".rs-added")) return;
    var secs = D.querySelectorAll(".gs-sec");
    for (var i = 0; i < secs.length; i++) {
      if (secs[i].textContent.trim() !== "실기기 진단") continue;
      var body = secs[i].parentElement; if (!body) return;
      var mark = el("div", "rs-added"); mark.style.display = "none"; body.appendChild(mark);
      speedSection().forEach(function (n) { body.appendChild(n); });
      return;
    }
  }

  /* ---------------- 로그인 화면 ---------------- */
  var lastFail = "";
  var REASON = {
    "origin not allowed": "이 주소로는 로그인할 수 없게 설정돼 있어요 (.env 의 APP_BASE_URL 에 지금 주소를 추가)",
    "login unavailable": "NAS(DSM)에 연결하지 못했어요 (.env 의 DSM_BASE_URL 확인)",
    "invalid credentials": "계정 또는 비밀번호가 맞지 않아요",
    "too many attempts": "시도가 너무 많아요. 잠시 뒤에 다시"
  };
  var of = W.fetch;
  W.fetch = function (input, init) {
    var url = typeof input === "string" ? input : (input && input.url) || "";
    var p = of.apply(this, arguments);
    if (url.indexOf("/api/auth/login") >= 0) {
      p.then(function (r) {
        if (r.ok) { lastFail = ""; return; }
        r.clone().json().catch(function () { return null; }).then(function (j) {
          var d = (j && j.detail) || "";
          var why = REASON[d] || (r.status >= 502 && r.status <= 504 ? "앱 서버(api 컨테이너)가 응답하지 않아요. 켜지는 중이거나 멈춰 있어요" : d);
          lastFail = r.status === 401 ? "" : r.status + " · " + why;
          setTimeout(mountLogin, 50);
        });
      }, function () { lastFail = "서버에 연결할 수 없어요"; setTimeout(mountLogin, 50); });
    }
    return p;
  };
  function mountLogin() {
    var pw = D.querySelector('.lg-form input[type="password"]');
    var form = pw && pw.closest("form");
    if (!form) return;
    var box = form.querySelector(".rs-login");
    if (!box) {
      box = el("div", "rs-login");
      var why = el("div", "rs-why"); why.style.display = "none";
      var b = el("button", null, "연결 확인"); b.type = "button";
      var pre = el("pre", "rs-pre"); pre.style.display = "none"; pre.style.marginTop = "6px";
      box.appendChild(why); box.appendChild(b); box.appendChild(pre);
      form.appendChild(box);
      b.onclick = function () {
        b.textContent = "확인하는 중…";
        getJson("/api/auth/check?origin=" + encodeURIComponent(location.origin)).then(function (r) {
          // 로그인 전에는 정상 여부(ok)와 이 주소의 허용 여부만 온다. 자세한 원인은 서버 기록(docker logs)에서 본다.
          var L = ["서버 상태: " + (r.ok ? "정상" : "문제 있음 (서버 기록을 확인하세요: docker logs photos-rs-api-1)"),
            "이 주소: " + location.origin + (r.origin_allowed ? " (허용됨)" : " (허용 목록에 없어요. .env 의 APP_BASE_URL 확인)")];
          if (location.protocol !== "https:" && !(r.ok && r.origin_allowed)) L.push("참고: http 로 접속 중이에요. https 전용 쿠키(APP_COOKIE_SECURE)면 로그인이 안 됩니다.");
          pre.textContent = L.join("\n");
        }, function (e) {
          pre.textContent = e.status ? "서버 응답 " + e.status + ": " + e.message : "서버에 연결할 수 없어요. 컨테이너가 켜져 있는지 확인하세요.";
        }).then(function () { pre.style.display = ""; b.textContent = "연결 확인"; });
      };
    }
    var w = box.querySelector(".rs-why");
    w.textContent = lastFail; w.style.display = lastFail ? "" : "none";
  }

  /* ---------------- 크게 보기를 닫은 뒤 ----------------
   * 동영상·라이브 포토 영상: 화면에서 빠지거나 뷰어가 닫히면 멈추고 비운다 (닫은 뒤에도 소리가 나던 문제).
   * 뒤로가기: 뷰어가 닫혔는데 뷰어 기록(galleryViewer)이 남아 있으면 지운다. 남아 있으면 다음 뒤로가기가 같은 화면을 한 번 더 보여 줬다. */
  function stopMedia(v) { setTimeout(function () { if (!v.isConnected) kill(v); }, 0); }  // 다른 자리로 옮겨진 것(플레이어 감싸기)은 두고, 정말 빠진 것만
  function kill(v) { try { v.pause(); v.muted = true; v.removeAttribute("src"); while (v.firstChild) v.removeChild(v.firstChild); v.load(); } catch (e) {} }
  var hadViewer = false, fixT = 0;
  function afterViewer() {
    var open = !!D.querySelector(".bx-root");
    if (hadViewer && !open) {
      D.querySelectorAll("video,audio").forEach(function (v) { if (!v.paused) v.pause(); });
      clearTimeout(fixT);
      fixT = setTimeout(function () {
        var s = history.state;
        if (!D.querySelector(".bx-root") && s && s.galleryViewer) history.back();
      }, 450);
    }
    hadViewer = open;
  }
  D.addEventListener("visibilitychange", function () { if (D.hidden) D.querySelectorAll("video,audio").forEach(function (v) { if (!v.paused) v.pause(); }); });

  /* 0.56.4: 로그인된 기기 목록에 모델 이름이 보이도록 지금 기기의 모델 코드(안드로이드 크롬 등만 알려 준다)를 서버에 한 번 알린다.
   * 서버는 값이 바뀌었을 때만 쓴다. 아이폰·PC 는 모델을 알려 주지 않아 보내지 않는다. */
  var devSent = 0;
  function postModel(m) {
    fetch("/api/auth/sessions/device", { method: "POST", credentials: "same-origin", headers: { "Content-Type": "application/json", "X-CSRF-Token": csrf() }, body: JSON.stringify({ model: m }) }).catch(function () {});
  }
  /* 0.60.0: PC·아이폰처럼 모델 코드를 못 받는 기기는 "Windows 11 PC", "Mac", "iPhone" 같은 종류 이름을 보낸다 (브라우저는 PC 이름을 알려 주지 않는다). */
  function kindName(pv) {
    var u = navigator.userAgent || "", pf = (navigator.userAgentData && navigator.userAgentData.platform) || navigator.platform || "";
    if (/iPhone/.test(u)) return "iPhone";
    if (/iPad/.test(u) || (/Mac/.test(pf) && navigator.maxTouchPoints > 1)) return "iPad";
    if (/Android/.test(u)) return "Android 기기";
    if (/CrOS|Chrome OS/.test(u + pf)) return "크롬북";
    if (/Win/.test(pf + u)) { var n = parseInt(String(pv || "0").split(".")[0], 10); return n >= 13 ? "Windows 11 PC" : "Windows PC"; }
    if (/Mac/.test(pf + u)) return "Mac";
    if (/Linux|X11/.test(pf + u)) return "Linux PC";
    return "";
  }
  function sendModel() {
    if (devSent || !csrf()) return;
    devSent = 1;
    var ua = navigator.userAgentData;
    if (!ua || !ua.getHighEntropyValues) { var k0 = kindName(""); if (k0) postModel(k0); return; }
    ua.getHighEntropyValues(["model", "platformVersion"]).then(function (v) {
      var m = v && v.model;
      if (!m) m = kindName(v && v.platformVersion);
      if (m) postModel(m);
    }, function () { var k = kindName(""); if (k) postModel(k); });
  }
  var queued = false;
  new MutationObserver(function (muts) {
    for (var i = 0; i < muts.length; i++) {
      var rm = muts[i].removedNodes;
      for (var j = 0; j < rm.length; j++) {
        var n = rm[j];
        if (n.nodeType !== 1) continue;
        if (n.tagName === "VIDEO" || n.tagName === "AUDIO") stopMedia(n);
        else if (n.querySelector && n.querySelector("video,audio")) n.querySelectorAll("video,audio").forEach(stopMedia);
      }
    }
    if (queued) return; queued = true;
    requestAnimationFrame(function () { queued = false; afterViewer(); mountSettings(); mountLogin(); sendModel(); });
  }).observe(D.documentElement, { childList: true, subtree: true });
}

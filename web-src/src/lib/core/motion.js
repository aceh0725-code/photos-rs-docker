// 화면들이 같이 쓰는 설정·애니메이션 조각 (sh.GxMod).
// public/assets/gm-p36.js 를 모듈로 옮긴 것이다. 동작은 같고, 시작할 때 lib/core/boot.js 가 install() 을 한 번 부른다.
import { sh } from "./shared.js";
/* 공통 조각 (0.40.7): 화면마다 따로 쓰던 설정·동작을 한 곳에 둔다. 앱 번들과 다른 스크립트가 같이 쓴다.
 *  - cfg: 격자 핀치 설정. pinchDist = 같은 단계로 가려면 손가락이 지금의 몇 배 움직여야 하나, anim = 격자 애니메이션 시간 배율.
 *    (구글 포토 7.97: 손가락 간격 비율 1.8(벌림)/0.36(좁힘)에서 한 단계 완료, 손을 떼면 100ms 로 정착. 우리 앱은 사용자가 정한 1.5배 거리·0.7배 시간.)
 *    값은 localStorage gx.cfg 로 바꿀 수 있다 (예: {"pinchDist":1.2,"anim":1}).
 */
export function install() {
  if (sh.GxMod) return;
  var cfg = { pinchDist: 1.5, anim: 0.7 };
  try { var o = JSON.parse(localStorage.getItem("gx.cfg") || "null"); if (o) for (var k in cfg) if (typeof o[k] === "number" && o[k] > 0.1 && o[k] < 6) cfg[k] = o[k]; } catch (e) {}
  sh.GxMod = { cfg: cfg };
  /* ===== 끌어서 닫기 / 당겨서 새로고침 (한 곳에서 모든 화면에 적용) =====
   * 닫기: 카드(.rc-detail 기록 카드, .ax-root 앨범 안)가 맨 위에 있는 상태에서 아래로 끌면 카드가 손가락을 따라 내려가고, 놓는 자리에 따라 닫거나(뒤로 가기와 같은 경로) 제자리로 돌아온다.
   * 새로고침: 맨 위 메뉴(타임라인·폴더·발견·앨범)에서 아래로 끌면 내용이 살짝 따라 내려오며 안내가 뜨고, 기준선을 넘겨 놓으면 'gx:refresh' 를 보낸다.
   */

  var M = sh.GxMod;
  function reduced() { return matchMedia("(prefers-reduced-motion: reduce)").matches; }
  M.rectOf = function (e) { if (!e) return null; var r = e.getBoundingClientRect(); return r.width > 4 && r.height > 4 ? { top: r.top, left: r.left, width: r.width, height: r.height } : null; };
  /* 기록·앨범 상세: 표지를 키우거나 줄이지 않는다. 메뉴처럼 살짝 올라오며 나타나고, 닫을 때는 아래로 내려가며 사라진다. */
  M.heroIn = function (root, from) {
    if (!root || !root.animate || reduced()) return;
    if (from && !root.querySelector(".rc-hero") && !root.__hw) {
      // 앨범은 자료를 받은 뒤에야 머리 사진이 그려진다: 최대 0.5초 화면을 숨긴 채 기다렸다가 날린다
      root.__hw = 1; root.style.opacity = "0"; var t0 = performance.now();
      (function w() {
        if (!root.isConnected) return;
        var h = root.querySelector(".rc-hero");
        if (!h && performance.now() - t0 < 500) return requestAnimationFrame(w);
        root.style.opacity = ""; M.heroIn(root, from); root.__hw = 0;
      })();
      return;
    }
    root.style.animation = "none";   // 0.65.0: .rc-detail 의 CSS rc-fade 와 겹치지 않게 (나타나기는 아래 Web Animations 하나만)
    if (from && flyIn(root, from)) return;
    root.animate([{ opacity: 0, transform: "translateY(56px)" }, { opacity: 1, transform: "none" }], { duration: 300, easing: "cubic-bezier(.16,1,.3,1)", fill: "backwards" });
  };
  /* 열기 (0.56.0, 사용자 요청): 닫을 때의 거꾸로. 누른 타일의 사진이 머리 사진 자리로 커지며 날아가 붙고, 나머지 화면은 그동안 나타난다.
     닫기와 같이 transform + clip-path 를 Web Animations 로 (합성기가 돌림). 날아가는 동안 원래 타일과 머리 사진은 숨긴다. */
  /* 0.59.0 (사용자 요청): 열고 닫을 때 날아가는 사진이 타일 속 사진·머리 사진과 크기·위치·잘림까지 똑같게.
   * 사진 한 장을 "그림 자리(object-fit: cover 로 상자를 채운 크기)" 로 그리고, 상자(clip-path)만 타일 ↔ 머리 사진으로 바꾼다.
   * 그림은 비율을 그대로 두고 크기·위치만 움직이므로 처음과 끝 모습이 각각 실제 화면과 어긋나지 않는다. */
  function pctOf(v) { if (v === "left" || v === "top") return 0; if (v === "right" || v === "bottom") return 1; if (v === "center") return 0.5; var n = parseFloat(v); return /%/.test(v || "") && !isNaN(n) ? n / 100 : 0.5; }
  function coverRect(box, asp, pos) {
    var p = (pos || "50% 50%").split(/\s+/), w = box.width, h = box.height;
    if (w / h > asp) h = w / asp; else w = h * asp;
    return { left: box.left + (box.width - w) * pctOf(p[0]), top: box.top + (box.height - h) * pctOf(p[1] || "50%"), width: w, height: h };
  }
  function aspOf(img, fb) { return img && img.naturalWidth > 0 && img.naturalHeight > 0 ? img.naturalWidth / img.naturalHeight : fb; }
  /* 0.65.0 (120Hz 작업): 날아가는 사진을 clip-path 대신 "창(겉 상자, overflow:hidden) + 사진(속)" 두 겹의 transform 으로 그린다.
   * clip-path 를 프레임마다 바꾸면 브라우저(특히 Safari)가 날아가는 사진을 매 프레임 다시 그린다. transform 만 바꾸면 합성기가 그대로 옮긴다.
   *  - 창: 머리 사진 자리(W)에 놓고 translate+scale(가로·세로 따로) 로 타일 ↔ 머리 사진 상자를 오간다.
   *  - 사진: 그림 자리(I0, cover 크기)에 놓고 창의 늘어남을 되돌리는 transform 을 줘서 비율이 변하지 않게 한다.
   *  - 둥근 모서리: 창이 가로·세로 다르게 늘어나므로 반지름을 그만큼 거꾸로 (타원 반지름) 준다 (아래 radTrack).
   * 키프레임은 같은 간격으로 여러 개 만들고 곡선(easing)은 전체에 한 번 건다. 예전 것과 같은 진행 곡선이다. */
  var KF = 16;
  function lerp(a, b, u) { return a + (b - a) * u; }
  function lerpR(a, b, u) { return { left: lerp(a.left, b.left, u), top: lerp(a.top, b.top, u), width: lerp(a.width, b.width, u), height: lerp(a.height, b.height, u) }; }
  // W: 창의 원래 자리, I0: 사진의 원래 자리. B: 보일 상자, I: 사진이 놓일 자리 (모두 화면 좌표)
  function frameOf(W, I0, B, I) {
    var sx = B.width / W.width, sy = B.height / W.height;
    var dx = (I.left - B.left) / sx - (I0.left - W.left), dy = (I.top - B.top) / sy - (I0.top - W.top);
    return {
      o: { transform: "translate(" + (B.left - W.left) + "px," + (B.top - W.top) + "px) scale(" + sx + "," + sy + ")" },
      i: { transform: "translate(" + dx + "px," + dy + "px) scale(" + (I.width / (I0.width * sx)) + "," + (I.height / (I0.height * sy)) + ")" }
    };
  }
  function track(ov) {
    var o = [], i = [], k;
    for (k = 0; k <= KF; k++) {
      var u = k / KF, B = lerpR(ov.B0, ov.B1, u), J = lerpR(ov.J0, ov.J1, u);
      if (ov.old) { o.push(clipFrame(ov.I0, B, J, lerp(ov.r0, ov.r1, u))); continue; }
      var f = frameOf(ov.W, ov.I0, B, J); o.push(f.o); i.push(f.i);
    }
    return { o: o, i: ov.old ? null : i, r: ov.old ? null : radTrack(ov) };
  }
  /* 실기기 비교용 예전 방식 (설정 > 문제 해결 > 전환 비교): 사진 한 장을 transform 으로 옮기고 보이는 상자는 clip-path 로 자른다 (0.64.0 까지).
   * 같은 길(B, J)을 따라가므로 그리는 방식만 다르다. */
  function clipFrame(I0, B, J, r) {
    var s = J.width / I0.width, x = J.left + J.width / 2 - (I0.left + I0.width / 2), y = J.top + J.height / 2 - (I0.top + I0.height / 2);
    var t = (B.top - J.top) / s, l = (B.left - J.left) / s, rr = (J.left + J.width - B.left - B.width) / s, b = (J.top + J.height - B.top - B.height) / s;
    return { transform: "translate(" + x + "px," + y + "px) scale(" + s + ")", clipPath: "inset(" + t + "px " + rr + "px " + b + "px " + l + "px round " + (r / s) + "px)" };
  }
  M.oldFx = function () { try { return localStorage.getItem("gx.fx.old") === "1"; } catch (e) { return false; } };
  /* 둥근 모서리는 타일 쪽 절반에서만 몇 계단으로 바꾼다. 반지름을 매 프레임 바꾸면 창을 매 프레임 다시 그려야 해서
   * (transform 만 바꿀 때는 0번) 합성기만으로 돌지 못한다. 반지름이 의미 있는 건 타일 가까이뿐이고 머리 사진 쪽은 0 이다. */
  var RSTEP = [0, 0.06, 0.13, 0.21, 0.3, 0.4, 0.5];
  function radTrack(ov) {
    var rad = Math.max(ov.r0, ov.r1);
    if (!(rad > 0)) return null;
    var atTile0 = ov.r0 > 0, out = [], k;
    var at = function (u) {   // u 에서의 타원 반지름 (보이는 반지름 rad·(1 - 타일에서 떨어진 정도/0.5))
      var d = atTile0 ? u : 1 - u, rv = rad * Math.max(0, 1 - d / 0.5);
      var B = lerpR(ov.B0, ov.B1, u), sx = B.width / ov.W.width, sy = B.height / ov.W.height;
      return rv > 0 ? (rv / sx) + "px / " + (rv / sy) + "px" : "0px";
    };
    // 각 계단은 그 구간 가운데 값을 갖고 다음 계단까지 그대로 (step-end). 양 끝은 정확한 값
    var pts = RSTEP.map(function (d) { return atTile0 ? d : 1 - d; }).sort(function (a, b) { return a - b; });
    if (atTile0) pts.push(1); else pts.unshift(0);
    for (k = 0; k < pts.length; k++) {
      var u = pts[k], v = k === 0 ? u : k === pts.length - 1 ? u : (u + pts[k + 1]) / 2;
      if (atTile0 && k === 0) v = 0;
      out.push({ offset: u, borderRadius: at(v), easing: "step-end" });
    }
    return out;
  }
  var live = [];   // 아직 화면에 있는 날리기 사진 (빠르게 다시 열고 닫을 때 남은 것을 걷는다)
  // 날리는 동안 숨긴 타일·머리 사진은 그 사진에 적어 두고, 걷을 때 한 곳에서 되살린다 (늦게 도는 타이머가 다른 날리기의 것을 건드리지 않게)
  function hide(ov, e) { if (e) { vis(e, false); ov.hid.push(e); } }
  function unhide(ov) { var h = ov.hid; ov.hid = []; for (var k = 0; k < h.length; k++) vis(h[k], true); }
  function kill(ov) {
    if (!ov || ov.__dead) return; ov.__dead = 1;
    unhide(ov);
    var a = ov.getAnimations ? ov.getAnimations({ subtree: true }) : [];
    for (var k = 0; k < a.length; k++) a[k].cancel();
    ov.remove();
    var j = live.indexOf(ov); j >= 0 && live.splice(j, 1);
  }
  function fadeKill(ov) {
    if (!ov || ov.__dead || ov.__fading) return; ov.__fading = 1;
    var a = ov.animate([{ opacity: 1 }, { opacity: 0 }], { duration: 120, fill: "forwards" }), t = setTimeout(function () { kill(ov); }, 400);
    a.onfinish = function () { clearTimeout(t); kill(ov); };
  }
  // 창(W 자리) + 사진(I0 자리). 처음 모습은 호출한 쪽에서 transform 으로 정한다.
  // 사진은 이미 화면에 그려진(불러와 디코딩된) 것만 쓴다: 같은 주소라 다시 받거나 디코딩하지 않는다. decoding 은 브라우저 기본값.
  function mkImg(W, I0, src) {
    while (live.length) kill(live[0]);
    var old = M.oldFx(), P = old ? I0 : W;
    var ov = document.createElement("div");
    ov.className = "gm-fly"; ov.setAttribute("aria-hidden", "true");
    ov.style.cssText = "position:fixed;z-index:2147483000;overflow:hidden;pointer-events:none;contain:strict;will-change:transform;" + (old ? "" : "transform-origin:0 0;") +
      "left:" + P.left + "px;top:" + P.top + "px;width:" + P.width + "px;height:" + P.height + "px";
    var im = document.createElement("img"); im.src = src; im.alt = "";
    im.style.cssText = old ? "width:100%;height:100%;object-fit:cover;display:block" : "position:absolute;max-width:none;display:block;will-change:transform;transform-origin:0 0;" +
      "left:" + (I0.left - W.left) + "px;top:" + (I0.top - W.top) + "px;width:" + I0.width + "px;height:" + I0.height + "px";
    ov.appendChild(im); document.body.appendChild(ov);
    ov.W = W; ov.I0 = I0; ov.im = im; ov.hid = []; ov.old = old; live.push(ov);
    return ov;
  }
  // 창과 사진을 같은 시각에 같은 곡선으로 돌린다. 끝나면 한 번만 cb (사진이 먼저 걷혔으면 must 일 때만: 닫기는 화면을 꼭 닫아야 한다)
  function run(ov, T, E, cb, must) {
    var k = track(ov), done = 0, t;
    var a = ov.animate(k.o, { duration: T, easing: E, fill: "forwards" });
    k.i && ov.im.animate(k.i, { duration: T, easing: E, fill: "forwards" });
    k.r && ov.animate(k.r, { duration: T, easing: E, fill: "forwards" });
    var fin = function () { if (done) return; done = 1; clearTimeout(t); (!ov.__dead || must) && cb(); };
    a.onfinish = fin; t = setTimeout(fin, T + 400);
    return a;
  }
  function boxOf(r) { return { left: r.left, top: r.top, width: r.width, height: r.height }; }
  function flyIn(root, from) {
    var hero = root.querySelector(".rc-hero"), tile = from.el && from.el.isConnected ? from.el : null;
    var srcImg = from.box && from.box.tagName === "IMG" ? from.box : tile && tile.querySelector("img");
    // 타일 사진이 이미 그려져 있을 때만 날린다. 아직이면 false → 단순히 올라오며 나타나기 (사진을 기다리지 않는다)
    var src = (srcImg && srcImg.complete && srcImg.naturalWidth && (srcImg.currentSrc || srcImg.src)) || from.src;
    if (!hero || !src || !(from.width > 4 && from.height > 4)) return false;
    var hr = boxOf(hero.getBoundingClientRect()), vh = innerHeight;
    if (!(hr.width > 4 && hr.height > 4 && hr.top + hr.height > 0 && hr.top < vh && from.top < vh && from.top + from.height > 0)) return false;
    var to = from;
    if (tile) { var r = (from.box && from.box.isConnected ? from.box : tile).getBoundingClientRect(); if (r.width > 4) to = r; }
    to = boxOf(to);
    var rad = tile ? parseFloat(getComputedStyle(tile).borderTopLeftRadius) || 0 : 0;
    var hi = hero.querySelector(".rc-hero-i"), big = hero.querySelector(".rc-hero-big");
    var hbox = hi ? boxOf(hi.getBoundingClientRect()) : hr;
    var asp = aspOf(big, aspOf(srcImg, from.nw > 0 && from.nh > 0 ? from.nw / from.nh : hbox.width / hbox.height));
    var I0 = coverRect(hbox, asp, big ? getComputedStyle(big).objectPosition : "50% 50%"), I1 = coverRect(to, asp, from.objectPosition);
    var ov = mkImg(hr, I0, src);
    ov.B0 = to; ov.J0 = I1; ov.r0 = rad; ov.B1 = hr; ov.J1 = I0; ov.r1 = 0;
    hide(ov, hi); hide(ov, tile);
    var T = 340;
    // 머리 사진이 아직 안 그려졌으면 날아온 사진을 조금 더 (최대 0.6초) 두었다가 걷는다 (빈 자리가 번쩍이지 않게)
    var ready = function () { var ims = hi ? hi.querySelectorAll("img") : []; for (var k = 0; k < ims.length; k++) if (ims[k].complete && ims[k].naturalWidth) return true; return !ims.length; };
    var end = function () { unhide(ov); requestAnimationFrame(function () { fadeKill(ov); }); };
    run(ov, T, "cubic-bezier(.2,.8,.2,1)", function () {
      var t0 = Date.now();
      (function w() { if (ov.__dead) return; if (!root.isConnected || ready() || Date.now() - t0 > 600) end(); else setTimeout(w, 50); })();
    });
    // 나머지 화면은 opacity 하나만 (CSS rc-fade 는 heroIn 에서 끈다)
    root.animate([{ opacity: 0 }, { opacity: 1 }], { duration: 220, easing: "ease-out", fill: "backwards" });
    return true;
  }
  /* 닫기 (0.55.8, 사용자 요청): 타임라인 크게보기를 닫을 때와 같은 움직임. 머리 사진 한 장이 손가락을 따라 움직이고(살짝 작아짐),
   * 나머지 화면은 끄는 만큼 사라진다. 놓거나 뒤로 가면 사진이 원래 타일 자리·모양으로 줄어들며 들어간다 (0.65.0: 창+사진 transform).
   * 그동안 원래 타일은 숨겨 두었다가(크게보기의 gx-vacant 와 같음) 다 들어가면 보이고, 날던 사진은 바로 걷힌다.
   * 타일 자리를 모르거나 화면 밖이면 예전처럼 내려가며 사라진다. */
  function heroImg(root) {
    var hero = root && root.querySelector(".rc-hero"), img = null;
    if (hero) {
      var big = hero.querySelector(".rc-hero-big.rc-ok"), any = hero.querySelectorAll(".rc-hero-i img");
      img = big && big.naturalWidth ? big : null;
      for (var k = 0; !img && k < any.length; k++) if (any[k].complete && any[k].naturalWidth) img = any[k];
    }
    return img ? { hero: hero, img: img } : null;
  }
  function vis(e, on) { if (e) e.style.visibility = on ? "" : "hidden"; }
  M.flyStart = function (root, from) {
    if (!root || reduced()) return null;
    var h = heroImg(root), vh = innerHeight, vw = innerWidth;
    if (!h || !from || !(from.width > 4 && from.height > 4)) return null;
    var hr = boxOf(h.hero.getBoundingClientRect());
    if (!(hr.top + hr.height > 0 && hr.top < vh && from.top < vh && from.top + from.height > 0 && from.left < vw && from.left + from.width > 0)) return null;
    var hi = h.hero.querySelector(".rc-hero-i"), hbox = hi ? boxOf(hi.getBoundingClientRect()) : hr;
    var asp = aspOf(h.img, hbox.width / hbox.height);
    var I0 = coverRect(hbox, asp, getComputedStyle(h.img).objectPosition || "50% 50%");
    var ov = mkImg(hr, I0, h.img.currentSrc || h.img.src);
    var tile = from.el && from.el.isConnected ? from.el : null, rad = 0;
    if (tile) rad = parseFloat(getComputedStyle(tile).borderTopLeftRadius) || 0;
    hide(ov, tile); hide(ov, hi);
    // 사진 중심(I0 가운데)을 기준으로 작아진다 (예전과 같은 기준점)
    var cx = I0.left + I0.width / 2 - hr.left, cy = I0.top + I0.height / 2 - hr.top;
    if (ov.old) { cx = I0.width / 2; cy = I0.height / 2; ov.style.clipPath = clipFrame(I0, hr, I0, 0).clipPath; }
    return { ov: ov, root: root, hero: h.hero, hr: hr, from: from, tile: tile, rad: rad, x: 0, y: 0, s: 1, I0: I0, asp: asp, cx: cx, cy: cy };
  };
  // 손가락 위치 (dx,dy, 작아지는 비율 s) 에서 창이 놓인 상자
  function dragBox(F, R) {
    var ox = F.I0.left + F.I0.width / 2, oy = F.I0.top + F.I0.height / 2;   // 작아지는 기준점 = 사진 가운데
    return { left: ox + F.x + (R.left - ox) * F.s, top: oy + F.y + (R.top - oy) * F.s, width: R.width * F.s, height: R.height * F.s };
  }
  M.flyMove = function (F, dx, dy) {
    var dist = Math.hypot(dx, dy);
    F.x = dx; F.y = dy; F.s = 1 - Math.min(0.08, dist / 2500);
    if (!F.mv) { F.mv = 1; F.root.style.willChange = "opacity"; F.ov.style.transformOrigin = F.cx + "px " + F.cy + "px"; }   // 끄는 동안 화면이 사라지는 것을 합성기 층에서
    F.ov.style.transform = "translate(" + dx + "px," + dy + "px) scale(" + F.s + ")";
    F.root.style.setProperty("transition", "none", "important");
    F.root.style.opacity = String(Math.max(0, 1 - dist / 180));
  };
  function flyClean(F) {
    unhide(F.ov);
    fadeKill(F.ov);
  }
  M.flyCancel = function (F) {
    F.ov.style.transition = "transform .28s cubic-bezier(.2,.8,.2,1)"; F.ov.style.transform = "none";
    F.root.style.setProperty("transition", "opacity .25s", "important"); F.root.style.opacity = "";
    setTimeout(function () { kill(F.ov); F.root.style.transition = ""; F.root.style.willChange = ""; }, 300);
  };
  M.flyEnd = function (F, done) {
    var to = F.from;
    var bx = F.from.box && F.from.box.isConnected ? F.from.box : F.tile;
    if (bx) { var r = bx.getBoundingClientRect(); if (r.width > 4) to = r; }
    to = boxOf(to);
    var I1 = coverRect(to, F.asp, F.from.objectPosition), T = 300, root = F.root,
      bo = parseFloat(root.style.opacity || getComputedStyle(root).opacity) || 0, ov = F.ov;
    /* 0.55.14: Web Animations 로 (합성기가 돌림). 곡선은 예전 1-(1-p)^3.2 와 거의 같은 베지어.
       0.65.0: 끈 자리(손가락 위치)에서 출발해 타일 상자·그림 자리로. clip-path 없이 창+사진 transform 만 바꾼다. */
    root.style.setProperty("transition", "none", "important");
    root.style.willChange = "opacity";
    ov.style.transition = "none"; ov.style.transform = ""; ov.style.transformOrigin = ov.old ? "" : "0 0";
    ov.B0 = dragBox(F, F.hr); ov.J0 = dragBox(F, F.I0); ov.r0 = 0; ov.B1 = to; ov.J1 = I1; ov.r1 = F.rad;
    run(ov, T, "cubic-bezier(.25,.8,.3,1)", function () {
      // 끝 모습을 그대로 고정해 두고(애니메이션을 지우면 한 프레임 원래 자리로 튈 수 있다) 화면을 닫는다
      done(); flyClean(F);
    }, true);
    root.animate([{ opacity: bo }, { opacity: 0 }], { duration: Math.round(T / 1.6), easing: "linear", fill: "forwards" });
  };
  M.heroOut = function (root, from, done) {
    var fast = M.fast; M.fast = 0;
    var F = M.__fly && M.__fly.root === root ? M.__fly : null; M.__fly = null;
    if (fast || !root || !root.animate || reduced()) { if (F) kill(F.ov); done(); return; }
    F = F || M.flyStart(root, from);
    if (F) { M.flyEnd(F, done); return; }
    var fin = 0, f = function () { if (!fin) { fin = 1; done(); } };
    var a = root.animate([{ opacity: 1, transform: "none" }, { opacity: 0, transform: "translateY(56px)" }], { duration: 220, easing: "cubic-bezier(.4,0,1,1)", fill: "forwards" });
    a.onfinish = f; setTimeout(f, 300);
  };
  var CLOSE = [[".rc-detail", ".rc-scroll"], [".ax-root:not([class*='fx-cc'])", ".fx-body"]];
  var REFRESH = [".rc-root .rc-body", ".ax-lbody", ".fx-root:not(.ax-root):not(.rc-root) .fx-body"];
  var st = null, ind = null, busy = 0;
  function tlScroller(n) { var e = n.closest && n.closest(".overflow-y-auto.absolute"); return e && e.classList.contains("inset-0") ? e : null; }
  function pick(n) {
    if (!n || !n.closest || document.documentElement.classList.contains("lp-mode")) return null;
    if (n.closest(".bx-root,.lp-sheet,.lp-bar,input,textarea,select,[data-gx-nopull]")) return null;
    var i, c, sc;
    for (i = 0; i < CLOSE.length; i++) { c = n.closest(CLOSE[i][0]); if (c) { sc = c.querySelector(CLOSE[i][1]); if (sc && sc.contains(n)) return { kind: "close", card: c, sc: sc }; } }
    for (i = 0; i < REFRESH.length; i++) { sc = n.closest(REFRESH[i]); if (sc) return { kind: "refresh", card: sc, sc: sc }; }
    sc = tlScroller(n);
    if (sc && !document.querySelector(".fx-root,.mx-root,.rc-detail")) return { kind: "refresh", card: sc, sc: sc, tl: 1 };
    return null;
  }
  function mkInd() {
    if (ind) return ind;
    ind = document.createElement("div"); ind.className = "gm-ptr"; ind.setAttribute("aria-hidden", "true");
    ind.innerHTML = "<svg viewBox='0 0 24 24' width='20' height='20' fill='none' stroke='currentColor' stroke-width='2.2' stroke-linecap='round' stroke-linejoin='round'><path d='M12 5v14M6 13l6 6 6-6'/></svg><span></span>";
    document.body.appendChild(ind); return ind;
  }
  function T(el, tr) { el.style.setProperty("transition", tr || "none", "important"); }   // 모바일 CSS 의 .ax-root{transition:none!important} 를 이겨야 앨범도 기록과 같이 내려가며 사라진다
  function reset(s, fn) {
    var el = s.card;
    T(el, "transform .26s cubic-bezier(.2,.8,.2,1),opacity .26s"); el.style.transform = ""; el.style.opacity = "";
    if (ind) { ind.style.transition = "opacity .2s"; ind.style.opacity = "0"; }
    setTimeout(function () { el.style.transition = ""; el.style.willChange = ""; fn && fn(); }, 280);
  }
  document.addEventListener("touchstart", function (e) {
    if (busy || e.touches.length !== 1) { if (st && st.on && e.touches.length > 1) reset(st); st = null; return; }
    var s = pick(e.target);
    if (!s || s.sc.scrollTop > 0) { st = null; return; }
    s.x = e.touches[0].clientX; s.y = e.touches[0].clientY; s.on = 0; s.lt = Date.now(); s.ly = s.y; s.v = 0; st = s;
  }, { capture: true, passive: true });
  document.addEventListener("touchmove", function (e) {
    var s = st;
    if (!s || e.touches.length !== 1) return;
    var dx = e.touches[0].clientX - s.x, dy = e.touches[0].clientY - s.y, now = Date.now();
    if (!s.on) {
      if (s.sc.scrollTop > 0) { st = null; return; }
      if (Math.abs(dx) > 10 && Math.abs(dx) > Math.abs(dy) * 0.8) { st = null; return; }
      if (dy < -6) { st = null; return; }
      if (dy < 8) return;
      s.on = 1; s.card.style.willChange = "transform";
      if (s.kind === "close") s.F = M.flyStart(s.card, s.card.__from);   // 머리 사진이 손가락을 따라 (크게보기 닫기와 같게)
    }
    e.cancelable && e.preventDefault();
    s.v = (e.touches[0].clientY - s.ly) / Math.max(8, now - s.lt); s.lt = now; s.ly = e.touches[0].clientY;
    var d = Math.max(0, dy - 8);
    if (s.kind === "close") {
      s.d = d;
      if (s.F) { M.flyMove(s.F, dx, dy - 8); return; }
      T(s.card);
      s.card.style.transform = "translateY(" + d + "px)";
      s.card.style.opacity = String(Math.max(0, 1 - d / (innerHeight * 0.5)));   // 기록·앨범 공통: 내려가는 만큼 서서히 사라진다
    } else {
      var m = Math.min(130, d * 0.5), go = m >= 64, i = mkInd();
      s.d = m; T(s.card); s.card.style.transform = "translateY(" + m + "px)";
      i.style.transition = "none"; i.style.opacity = String(Math.min(1, m / 40)); i.style.transform = "translate(-50%," + (m * 0.6) + "px)";
      i.firstChild.style.transform = "rotate(" + (go ? 180 : Math.min(180, m * 2.8)) + "deg)";
      i.lastChild.textContent = go ? "놓으면 새로고침" : "아래로 당겨 새로고침";
      i.classList.toggle("gm-go", go);
    }
  }, { capture: true, passive: false });
  function end(cancel) {
    var s = st; st = null;
    if (!s || !s.on) return;
    if (s.kind === "close") {
      var far = s.d > 120 || (s.v > 0.6 && s.d > 40);
      if (far && !cancel) {
        // 놓은 자리에서 머리 사진이 타일로 돌아간다 (heroOut). 카드는 지금 끌린 자리 그대로 둔다.
        busy = 1;
        M.__fly = s.F || null;
        history.back();
        setTimeout(function () { var F = M.__fly; if (F && F === s.F) { M.__fly = null; M.flyCancel(F); } }, 600);
        setTimeout(function () { busy = 0; if (s.card.isConnected) s.card.style.cssText = ""; }, 700);
      } else if (s.F) { M.flyCancel(s.F); s.card.style.willChange = ""; }
      else reset(s);
    } else if (s.d >= 64 && !cancel) {
      busy = 1; ind.firstChild.style.animation = "gm-spin .7s linear infinite";
      T(s.card, "transform .22s ease"); s.card.style.transform = "translateY(48px)";
      ind.style.transition = "transform .22s,opacity .2s"; ind.style.transform = "translate(-50%,30px)";
      window.dispatchEvent(new CustomEvent("gx:refresh", { detail: { tl: !!s.tl } }));
      setTimeout(function () { ind.firstChild.style.animation = ""; reset(s, function () { busy = 0; }); }, 800);
    } else reset(s);
  }
  document.addEventListener("touchend", function () { end(false); }, { capture: true, passive: true });
  document.addEventListener("touchcancel", function () { end(true); }, { capture: true, passive: true });
}

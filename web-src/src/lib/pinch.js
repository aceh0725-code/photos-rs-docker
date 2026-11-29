// 핀치 줌 공통 엔진 (sh.gxPinch).
// public/assets/pz-p1.js 를 모듈로 옮긴 것이다. 동작은 같고, 시작할 때 lib/core/boot.js 가 install() 을 한 번 부른다.
import { sh } from "./core/shared.js";
/* 핀치 줌 공통 엔진 (0.32.0): 타임라인·폴더·앨범·정복 지도 카드가 같은 전환을 쓴다.
 * 두 손가락 간격(로그 비율)이 진행도 p(0~1) 가 된다. 한 단계를 다 하면 확정하고 이어서 다음 단계로 가므로 한 단계든 두 단계든 손가락 위치에 연속으로 이어진다.
 * 규칙: 칸은 절대 다른 행·열로 멀리 가지 않는다. 화면에 보이는 맨 윗줄을 0행으로 삼아 (행, 열) 번호를 매기고, 전 단계의 (행, 열) 칸은 후 단계의 같은 (행, 열) 칸으로 옮겨 간다.
 *  - 1행1열은 핀치 뒤에도 1행1열이다. 그 칸이 커지거나 작아지는 만큼 오른쪽·아래 칸이 같이 밀려난다.
 *  - 후 단계에 같은 번호가 없는 옛 칸(열이 줄 때 오른쪽 열, 칸이 커져 줄 수가 줄 때 아래 줄)은 후 단계 격자를 그대로 이어 그은 자리(화면 오른쪽·아래 바깥)로 밀려나간다.
 *  - 옛 배치에 같은 번호가 없던 새 칸은 옛 격자를 이어 그은 자리(화면 오른쪽·아래 바깥)에서 들어온다.
 *  - 칸의 틀은 가로·세로 크기가 p 에 따라 바뀌지만 칸 안의 내용(글자·그림 비율)은 늘어나지 않는다: 칸 안을 틀 크기에 맞게 다시 배치할 뿐 확대 배율을 쓰지 않는다 (그림은 틀을 가득 채워 자르고 글자 크기는 그대로).
 *  - 전환하는 동안 실제 격자는 숨기고, 옛 칸·새 칸 복제본을 한 겹에 올려 움직인다. 끝나면 겹을 걷어 실제 격자를 그대로 보인다.
 *  - 날짜 머리글 같은 글자 칸은 위치만 옮기고 크기는 바꾸지 않는다.
 * 어댑터 A: detect(e) cols() steps() wOf(c) gap() tiles() heads() key(headNode) anchor(pt) set(c, info) restore(info) pin(on) touch(bool)
 */
export function install() {
  if (sh.gxPinch) return;
  var STEP = 0.04, KEEP = 450, MARG = 150;
  function CFG() { return (sh.GxMod && sh.GxMod.cfg) || { pinchDist: 1, anim: 1 }; }
  sh.gxPinch = function (el, A) {
    var S = { ph: "idle", p: 0, pw: 0, old: null, items: [], layer: null, info: null, R: 1, from: 0, pt: null, view: null };
    if (window.__pzDebug) window.__pzDebug.S = S;
    var d0 = null, dLast = 0, raf = 0, anim = 0, backT = 0, lm = null, tgs = new Set();
    function reduce() { try { return matchMedia("(prefers-reduced-motion: reduce)").matches; } catch (e) { return false; } }
    function dist(e) { return Math.hypot(e.touches[0].clientX - e.touches[1].clientX, e.touches[0].clientY - e.touches[1].clientY); }
    function mid(e) { return { x: (e.touches[0].clientX + e.touches[1].clientX) / 2, y: (e.touches[0].clientY + e.touches[1].clientY) / 2 }; }
    function R(l, t, w, h) { return { left: l, top: t, width: w, height: h, right: l + w, bottom: t + h }; }
    function nodes() {
      var hs = A.heads && A.heads(), out = [];
      el.querySelectorAll(hs ? A.tiles() + "," + hs : A.tiles()).forEach(function (n) {
        var r = n.getBoundingClientRect();
        if (r.width && r.height) out.push({ n: n, r: r, head: !!(hs && n.matches(hs)) });
      });
      return out;
    }
    /* 칸(타일) 하나를 격자의 칸 단위(행, 열)로 읽는다. 큰 칸(2x2, 3x2 ...)은 여러 칸을 차지한다.
     * 단위 칸 = 이 배치에서 가장 작은 칸. 줄은 날짜 머리글로 구역이 나뉘어도 구역마다 이어 세고,
     * 화면에 보이는 맨 윗줄을 0행으로 삼는다. 열 = 가장 왼쪽 칸에서 칸 너비+간격 단위. */
    function analyze(list, cols, view) {
      var gap = A.gap(), w = A.wOf(cols), pitch = w + gap;
      var heads = list.filter(function (x) { return x.head; }).sort(function (a, b) { return a.r.top - b.r.top; });
      var tiles = list.filter(function (x) { return !x.head; }), L = 1e9, uh = 1e9;
      tiles.forEach(function (t) { if (t.r.left < L) L = t.r.left; if (t.r.height < uh) uh = t.r.height; });
      tiles.sort(function (a, b) { return a.r.top - b.r.top || a.r.left - b.r.left; });
      var step = uh + gap, hi = 0, idx0 = 0, S0 = tiles.length ? tiles[0].r.top : 0, maxEnd = 0, secs = [], sec = { i0: 0, S0: S0, end: 0 }, seen = 0, rows = new Map();
      secs.push(sec);
      tiles.forEach(function (t) {
        var ns = false;
        while (hi < heads.length && heads[hi].r.bottom <= t.r.top + 1) { ns = true; hi++; }
        if (ns && seen) { idx0 = maxEnd; S0 = t.r.top; sec = { i0: idx0, S0: S0, end: idx0 }; secs.push(sec); }
        seen++;
        t.row = idx0 + Math.max(0, Math.round((t.r.top - S0) / step));
        t.rs = Math.max(1, Math.round((t.r.height + gap) / step));
        t.c = Math.max(0, Math.round((t.r.left - L) / pitch));
        t.cs = Math.max(1, Math.round((t.r.width + gap) / pitch));
        if (t.row + t.rs > maxEnd) maxEnd = t.row + t.rs;
        if (t.row + t.rs > sec.end) sec.end = t.row + t.rs;
        if (!rows.has(t.row)) rows.set(t.row, { top: t.r.top, h: uh });
      });
      secs.forEach(function (sc) { for (var k = sc.i0; k < sc.end; k++) if (!rows.has(k)) rows.set(k, { top: sc.S0 + (k - sc.i0) * step, h: uh }); });
      var keys = Array.from(rows.keys()).sort(function (a, b) { return a - b; }), off = keys.length ? keys[0] : 0;
      for (var q = 0; q < keys.length; q++) { var rw = rows.get(keys[q]); if (rw.top + rw.h > view.top + 1) { off = keys[q]; break; } }
      var rows2 = new Map();
      rows.forEach(function (v, k) { rows2.set(k - off, v); });
      tiles.forEach(function (t) { t.row -= off; });
      var all = Array.from(rows2.keys());
      return { tiles: tiles, heads: heads, L: L, pitch: pitch, w: w, gap: gap, rows: rows2, min: all.length ? Math.min.apply(null, all) : 0, max: all.length ? Math.max.apply(null, all) : 0, cols: cols };
    }
    /* 격자를 끝없이 이어 그었을 때 행의 자리 */
    function rg(inf, row) {
      var rs = inf.rows;
      if (!rs.size) return null;
      var r = rs.get(row);
      if (r) return r;
      if (row > inf.max) { var l = rs.get(inf.max); return { top: l.top + (row - inf.max) * (l.h + inf.gap), h: l.h }; }
      var f = rs.get(inf.min); return { top: f.top - (inf.min - row) * (f.h + inf.gap), h: f.h };
    }
    function idOf(n) { return (n.getAttribute && (n.getAttribute("data-gxid") || n.getAttribute("data-fxid") || n.getAttribute("data-cqid"))) || ""; }
    function hasText(n) { return (n.textContent || "").trim().length > 6; }
    function hit(r, v) { return r.right > v.left && r.left < v.right && r.bottom > v.top && r.top < v.bottom; }
    function far(a, b, v) {
      return (a.top >= v.bottom && b.top >= v.bottom) || (a.bottom <= v.top && b.bottom <= v.top) || (a.left >= v.right && b.left >= v.right) || (a.right <= v.left && b.right <= v.left);
    }
    function cellsOf(t, set) { for (var i = 0; i < t.rs; i++) for (var j = 0; j < t.cs; j++) set(t.row + i, t.c + j); }
    function snapshot(c0) {
      var view = el.getBoundingClientRect(), inf = analyze(nodes(), c0, view), hm = new Map(), nc = 0, cells = new Set();
      inf.tiles.forEach(function (t) {
        if (t.r.bottom > view.top - MARG && t.r.top < view.bottom + MARG && nc++ < KEEP) t.cl = t.n.cloneNode(true);
        t.id = idOf(t.n); t.tx = t.cl ? hasText(t.n) : false;
        cellsOf(t, function (r, c) { cells.add(r + "|" + c); });
      });
      inf.heads.forEach(function (h) { h.cl = h.n.cloneNode(true); hm.set(A.key(h.n), h); });
      var sn = { inf: inf, hm: hm, cells: cells };
      if (A.geo) {   // 모든 사진의 칸을 데이터로 미리 계산해 둔다 (화면에 그려지지 않은 사진도 자리를 안다)
        sn.g = A.geo(c0); sn.sc = el.scrollTop; sn.byId = new Map();
        inf.tiles.forEach(function (t) { if (t.cl && t.id) sn.byId.set(t.id, t.cl); });
      }
      return sn;
    }
    function unhide() {
      el.querySelectorAll("[data-pzh]").forEach(function (n) { n.style.visibility = ""; n.removeAttribute("data-pzh"); });
    }
    function clearItems() {
      S.items = [];
      if (S.layer) { S.layer.remove(); S.layer = null; }
      unhide();
    }
    function clear() { clearTimeout(backT); clearItems(); S.old = null; }
    function end() { clear(); A.pin && A.pin(false); S.ph = "idle"; }
    function lerp(o, r, p) { return R(o.left + (r.left - o.left) * p, o.top + (r.top - o.top) * p, o.width + (r.width - o.width) * p, o.height + (r.height - o.height) * p); }
    function prep(c) {
      ["data-gxid", "data-fxid", "data-cqid", "id"].forEach(function (a) { c.removeAttribute(a); });
      c.querySelectorAll("[data-gxid],[data-fxid],[data-cqid],[id]").forEach(function (x) { ["data-gxid", "data-fxid", "data-cqid", "id"].forEach(function (a) { x.removeAttribute(a); }); });
      c.querySelectorAll("video").forEach(function (v) { v.removeAttribute("autoplay"); try { v.pause(); } catch (e) { } });
      c.querySelectorAll("img").forEach(function (im) { im.style.opacity = "1"; im.style.transition = "none"; });   // 아직 못 받은 썸네일도 복제본이 스스로 받아 보이게 한다
      c.tabIndex = -1; c.setAttribute("aria-hidden", "true");
      Object.assign(c.style, { position: "absolute", left: "0", top: "0", width: "100%", height: "100%", minHeight: "0", margin: "0", boxSizing: "border-box", transform: "none", transition: "none", visibility: "visible" });
      return c;
    }
    /* 격자의 칸 자리: 옛 배치와 새 배치가 같은 (행, 열) 칸을 공유하고, 칸의 가로·세로가 진행도 p 에 따라 옛 크기에서 새 크기로 바뀐다.
     * 옛 칸이든 새 칸이든 자기가 차지한 (행, 열) 칸들의 자리를 그대로 따라가므로 멀리 날아가지 않는다.
     * 큰 칸은 여러 칸을 묶은 것일 뿐이라 같은 규칙으로 움직인다. 옛 배치에 없는 칸(오른쪽·아래 바깥)은 옛 격자를 이어 그은 자리에서 들어온다. */
    function geo(s, oi, ni) {
      var a = rg(oi, s.row), b = rg(ni, s.row), a2 = rg(oi, s.row + s.rs - 1), b2 = rg(ni, s.row + s.rs - 1);
      s.t0 = a.top; s.t1 = b.top; s.b0 = a2.top + a2.h; s.b1 = b2.top + b2.h;
    }
    function rectAt(s, p, L0, L1, p0, p1, w0, w1) {
      var pt = p0 + (p1 - p0) * p, w = w0 + (w1 - w0) * p, l = L0 + (L1 - L0) * p + s.c * pt, t = s.t0 + (s.t1 - s.t0) * p;
      return R(l, t, (s.cs - 1) * pt + w, s.b0 + (s.b1 - s.b0) * p - t);
    }
    /* 폴더·앨범 카드는 `.fx-ccN .fx-folders .fx-card` 아래에서만 격자 디자인이 되므로 복제본에도 같은 선택자 환경을 준다 (skin-p36.css) */
    function wrapCard(n, cols) {
      if (!(n.classList && n.classList.contains("fx-card"))) return n;
      var w = document.createElement("div"), i = document.createElement("div");
      w.className = "gx-pzl fx-cc" + cols; w.style.cssText = "position:absolute;left:0;top:0;width:100%;height:100%";
      i.setAttribute("data-pzk", "c"); i.style.cssText = "position:absolute;left:0;top:0;width:100%;height:100%";
      i.appendChild(n); w.appendChild(i); return w;
    }
    /* 새 배치가 그려진 직후 (화면 갱신 직후) 한 겹을 조립한다 */
    function build() {
      clearItems();
      var view = el.getBoundingClientRect(), nw = analyze(nodes(), A.cols(), view), old = S.old, oi = old.inf, slots = [], newCells = new Set(), oldBy = new Map();
      S.view = view;
      S.lat = { L0: oi.L, L1: nw.L, p0: oi.pitch, p1: nw.pitch, w0: oi.w, w1: nw.w };
      var Q = S.lat;
      nw.tiles.forEach(function (t) { cellsOf(t, function (r, c) { newCells.add(r + "|" + c); }); });
      oi.tiles.forEach(function (o) { oldBy.set(o.row + "|" + o.c + "|" + o.rs + "|" + o.cs, o); });
      var same = new Set(), olds = [];
      if (A.geo) {
        /* 사진 번호(photoId)로 옛 칸과 새 칸을 잇는다. 두 배치는 같은 사진 목록의 다른 모양이므로 모든 사진이 양쪽에 있고,
         * 사진은 옛 칸에서 새 칸으로 크기와 자리가 같은 진행도로 이어서 바뀐다. 화면 밖 사진도 데이터 자리가 있어 가장자리에서 끊기지 않는다. */
        var g0 = old.g, g1 = A.geo(A.cols()), sc1 = el.scrollTop, newBy = new Map(), miss = 0, made = 0;
        nw.tiles.forEach(function (t) { t.n.style.visibility = "hidden"; t.n.setAttribute("data-pzh", "1"); if (t.id = idOf(t.n)) newBy.set(t.id, t.n); });
        var sr0 = function (q) { return R(view.left + q[0], view.top + q[1] - old.sc, q[2], q[3]); }, sr1 = function (q) { return R(view.left + q[0], view.top + q[1] - sc1, q[2], q[3]); };
        g1.r.forEach(function (q1, id) {
          var q0 = g0.r.get(id) || q1, r0 = sr0(q0), r1 = sr1(q1);
          if (far(r0, r1, view)) return;
          var src = old.byId.get(id) || (newBy.get(id) && newBy.get(id).cloneNode(true));
          if (!src) { miss++; return; }
          made++;
          slots.push({ kind: "g", id: id, r0: r0, r1: r1, nc: prep(src), area: q1[2] * q1[3] });
        });
        var ge = 0;
        nw.tiles.forEach(function (t) { var q = g1.r.get(t.id); if (q) ge = Math.max(ge, Math.abs(view.left + q[0] - t.r.left), Math.abs(view.top + q[1] - sc1 - t.r.top), Math.abs(q[2] - t.r.width), Math.abs(q[3] - t.r.height)); });
        S.geoStat = { made: made, miss: miss, newErr: ge };
      } else {
      /* 새 칸 */
      nw.tiles.forEach(function (t) {
        t.n.style.visibility = "hidden"; t.n.setAttribute("data-pzh", "1");
        var s = { kind: "n", row: t.row, rs: t.rs, c: t.c, cs: t.cs, t: t, tx: false }, ov = false;
        geo(s, oi, nw);
        var r0 = rectAt(s, 0, Q.L0, Q.L1, Q.p0, Q.p1, Q.w0, Q.w1), r1 = rectAt(s, 1, Q.L0, Q.L1, Q.p0, Q.p1, Q.w0, Q.w1);
        if (far(r0, r1, view)) return;
        cellsOf(t, function (r, c) { if (old.cells.has(r + "|" + c)) ov = true; });
        var o = oldBy.get(t.row + "|" + t.c + "|" + t.rs + "|" + t.cs);
        var sm = !!(o && o.id && o.id === idOf(t.n) && !hasText(t.n));
        if (sm) same.add(o);
        s.fade = !sm && (ov || hit(r0, view));   // 같은 칸에 같은 사진이 이어지면 옛 칸을 따로 그리지 않으므로 새 칸은 처음부터 보인다
        s.nc = prep(t.n.cloneNode(true));
        s.tx = hasText(t.n);
        slots.push(s);
      });
      /* 옛 칸 */
      oi.tiles.forEach(function (o) {
        if (!o.cl || same.has(o)) return;
        var s = { kind: "o", row: o.row, rs: o.rs, c: o.c, cs: o.cs, oc: prep(o.cl), tx: o.tx, out: false };
        geo(s, oi, nw);
        var r0 = rectAt(s, 0, Q.L0, Q.L1, Q.p0, Q.p1, Q.w0, Q.w1), r1 = rectAt(s, 1, Q.L0, Q.L1, Q.p0, Q.p1, Q.w0, Q.w1);
        if (far(r0, r1, view)) return;
        cellsOf(o, function (r, c) { if (!newCells.has(r + "|" + c)) s.out = true; });
        olds.push(s);
      });
      }
      nw.heads.forEach(function (h) {
        var key = A.key(h.n), o = old.hm.get(key);
        h.n.style.visibility = "hidden"; h.n.setAttribute("data-pzh", "1");
        slots.push({ kind: "h", r: h.r, o: o ? o.r : h.r, oc: o ? o.cl : null, nc: prep(h.n.cloneNode(true)), fade: !o });
      });
      var seenH = new Set(nw.heads.map(function (h) { return A.key(h.n); }));
      old.hm.forEach(function (o, key) { if (!seenH.has(key) && o.cl) slots.push({ kind: "hx", r: o.r, o: o.r, oc: o.cl, nc: null, fade: true }); });
      var Ly = document.createElement("div");
      Ly.setAttribute("aria-hidden", "true");
      Object.assign(Ly.style, { position: "fixed", left: view.left + "px", top: view.top + "px", width: view.width + "px", height: view.height + "px", overflow: "hidden", pointerEvents: "none", zIndex: "30", contain: "paint" });
      /* 겹치는 순서: 옛 칸 → 새 칸 → 머리글 */
      slots = olds.concat(slots.filter(function (s) { return s.kind === "g"; }).sort(function (a, b) { return b.area - a.area; }), slots.filter(function (s) { return s.kind === "n"; }), slots.filter(function (s) { return s.kind === "h" || s.kind === "hx"; }));
      slots.forEach(function (s) {
        var d = document.createElement("div");
        Object.assign(d.style, { position: "absolute", left: "0", top: "0", overflow: "hidden", willChange: "transform" });
        if (s.oc) d.appendChild(wrapCard(s.oc, oi.cols));
        if (s.nc) d.appendChild(wrapCard(s.nc, nw.cols));
        s.el = d; Ly.appendChild(d);
      });
      document.body.appendChild(Ly); S.layer = Ly; S.items = slots;
    }
    function paint(p) {
      S.p = p;
      var v = S.view, Q = S.lat;
      S.items.forEach(function (s) {
        var b = s.kind === "g" ? lerp(s.r0, s.r1, p) : s.kind === "o" || s.kind === "n" ? rectAt(s, p, Q.L0, Q.L1, Q.p0, Q.p1, Q.w0, Q.w1) : lerp(s.o, s.r, p), st = s.el.style;
        st.transform = "translate(" + (b.left - v.left) + "px," + (b.top - v.top) + "px)";
        st.width = b.width + "px"; st.height = b.height + "px";
        var o = "";
        if (s.kind === "o") o = s.out ? String(1 - p) : "";   // 글자 있는 칸: 옛 칸은 새 칸이 덮을 때까지 그대로 두어 중간에 비지 않게 한다
        else if (s.kind === "n") o = s.tx ? String(Math.min(1, 2 * p)) : s.fade ? String(p) : "";
        else if (s.kind === "h") { if (s.oc) s.oc.style.opacity = ""; o = s.oc ? String(p) : String(Math.max(0, 2 * p - 1)); }
        else if (s.kind === "hx") o = String(Math.max(0, 1 - 2 * p));
        if (s.kind === "g") return;
        if (s.kind === "o") s.oc.style.opacity = o;
        else if (s.kind === "n") s.nc.style.opacity = o;
        else if (s.kind === "h") s.nc.style.opacity = o;
        else s.oc.style.opacity = o;
      });
    }
    function begin(up, e) {
      var c0 = A.cols(), st = A.steps(), i = st.indexOf(c0), c1 = st[i + (up ? -1 : 1)];
      if (i < 0 || c1 == null) return false;
      var sn = snapshot(c0);
      S.old = sn;
      S.pt = mid(e);
      S.info = A.anchor ? A.anchor(S.pt) : null;
      A.pin && A.pin(true);
      S.from = c0; S.R = A.wOf(c1) / A.wOf(c0); S.p = 0; S.pw = 0; S.ph = "arm";
      A.set(c1, S.info);
      return true;
    }
    function settle(p1) {
      S.ph = "settle";
      var from = S.p, t0 = performance.now();
      function step(n) {
        var q = Math.min(1, (n - t0) / (180 * CFG().anim)), e2 = 1 - Math.pow(1 - q, 3);
        paint(from + (p1 - from) * e2);
        if (q < 1) { anim = requestAnimationFrame(step); return; }
        anim = 0;
        if (p1 === 1) { end(); return; }
        S.ph = "rev";
        A.set(S.from, S.info);
        backT = setTimeout(function () { if (S.ph === "rev") end(); }, 400);   // 되돌린 배치가 이미 같으면 그리기가 다시 일어나지 않는다
      }
      anim = requestAnimationFrame(step);
    }
    function start(e) {
      cancelAnimationFrame(anim); anim = 0;
      if (S.ph === "settle" || S.ph === "rev") end();
      if (S.ph === "idle" && !A.detect(e)) return;
      d0 = dist(e); dLast = d0; lm = mid(e);
      for (var i = 0; i < e.touches.length; i++) {
        var n = e.touches[i].target;
        if (!tgs.has(n)) { tgs.add(n); n.addEventListener("touchmove", t2, { passive: false }); n.addEventListener("touchend", t3); n.addEventListener("touchcancel", t3); }
      }
      A.touch && A.touch(true);
    }
    function t1(e) { if (e.touches.length === 2) start(e); else if (e.touches.length > 2) d0 = null; }
    function t2(e) {
      if (e.touches.length !== 2) return;
      if (d0 == null) { start(e); if (d0 == null) return; }
      e.preventDefault();
      A.touch && A.touch(false);
      dLast = dist(e); lm = mid(e);
      var r = dLast / d0;
      if (S.ph === "idle") { if (!reduce() && Math.abs(Math.log(r)) >= STEP) begin(r > 1, e); return; }
      if (S.ph !== "arm" && S.ph !== "live") return;
      var p = Math.max(0, Math.min(1, Math.log(r) / (Math.log(S.R) * CFG().pinchDist)));
      S.pw = p;
      if (S.ph === "live") raf || (raf = requestAnimationFrame(function () { raf = 0; S.ph === "live" && paint(S.pw); }));
      if (p >= 1 && S.ph === "live") { clear(); S.ph = "idle"; d0 = dLast; }   // 한 단계를 다 했으면 확정하고, 계속하면 다음 단계로 이어진다
    }
    function t3(e) {
      if (e.touches.length >= 2 || d0 == null) return;
      var r = dLast / d0; d0 = null;
      tgs.forEach(function (n) { n.removeEventListener("touchmove", t2); n.removeEventListener("touchend", t3); n.removeEventListener("touchcancel", t3); });
      tgs.clear(); cancelAnimationFrame(raf); raf = 0;
      A.touch && A.touch(false);
      if (S.ph === "idle") {
        A.pin && A.pin(false);
        if (reduce() && Math.abs(Math.log(r)) >= 0.25) {
          var st = A.steps(), c1 = st[st.indexOf(A.cols()) + (r > 1 ? -1 : 1)];
          if (c1 != null) A.set(c1, A.anchor && lm ? A.anchor(lm) : null);
        }
        return;
      }
      if (S.ph === "arm" || S.ph === "live") settle(S.pw >= 0.5 ? 1 : 0);
    }
    el.addEventListener("touchstart", t1, { passive: true });
    el.addEventListener("touchmove", t2, { passive: false });
    el.addEventListener("touchend", t3);
    el.addEventListener("touchcancel", t3);
    return {
      /* 새 열 수가 그려진 직후에 부른다 (화면 갱신 직후) */
      layout: function () {
        if (S.ph === "arm") {
          if (!S.old) { end(); return; }
          A.restore && A.restore(S.info);
          build(); S.ph = "live"; paint(Math.max(S.p, S.pw));
        } else if (S.ph === "rev") { A.restore && A.restore(S.info); end(); }
      },
      dispose: function () {
        cancelAnimationFrame(raf); cancelAnimationFrame(anim);
        end();
        el.removeEventListener("touchstart", t1); el.removeEventListener("touchmove", t2); el.removeEventListener("touchend", t3); el.removeEventListener("touchcancel", t3);
        tgs.forEach(function (n) { n.removeEventListener("touchmove", t2); n.removeEventListener("touchend", t3); n.removeEventListener("touchcancel", t3); });
      },
    };
  };
}

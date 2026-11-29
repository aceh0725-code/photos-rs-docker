// 뷰어 히스토그램 오버레이 (sh.GxHist).
// public/assets/hist-p43.js 를 모듈로 옮긴 것이다. 동작은 같고, 시작할 때 lib/core/boot.js 가 install() 을 한 번 부른다.
import { sh } from "../lib/core/shared.js";
/* 히스토그램 오버레이 (0.41.14): 뷰어에 이미 불러온 이미지를 160px 로 줄여서 RGB 분포를 그린다.
   - 원본을 다시 받지 않는다. 뷰어의 현재 장 안에 있는 <img> 를 그대로 쓴다 (같은 출처라 캔버스로 읽을 수 있다).
   - 패널은 뷰어 루트에 붙고 pointer-events:none 이라 확대·스와이프·정보창과 겹쳐도 입력을 가로채지 않는다.
   - 사진을 넘기면 현재 장을 다시 찾아 갱신하고, 같은 이미지(주소)는 결과를 캐시에서 쓴다.
   - 켜짐/꺼짐은 localStorage gx.hist 에 남긴다. */
export function install() {
  var W = window, D = document, KEY = "gx.hist", NB = 64, cache = new Map(), box = null, cv = null, on = false, raf = 0, lastSrc = null, listeners = [];
  try { on = localStorage.getItem(KEY) === "1"; } catch (e) {}

  function root() { return D.querySelector(".bx-root"); }
  function curImg() {
    var r = root(); if (!r) return null;
    var panes = r.querySelectorAll(".bx-pane"), best = null, bd = 1e9, rr = r.getBoundingClientRect();
    panes.forEach(function (p) { var b = p.getBoundingClientRect(), d = Math.abs(b.left - rr.left); if (d < bd) { bd = d; best = p; } });
    if (!best || bd > rr.width * 0.5) return null;
    var imgs = best.querySelectorAll(".bx-zm img"), pick = null;
    imgs.forEach(function (im) { if (im.complete && im.naturalWidth > 0 && (!pick || im.naturalWidth > pick.naturalWidth)) pick = im; });
    return pick;
  }
  function compute(im) {
    var key = im.currentSrc || im.src, hit = cache.get(key);
    if (hit) return hit;
    var w = 160, h = Math.max(1, Math.round(w * im.naturalHeight / im.naturalWidth));
    var c = D.createElement("canvas"); c.width = w; c.height = h;
    var g = c.getContext("2d", { willReadFrequently: true }); g.drawImage(im, 0, 0, w, h);
    var px = g.getImageData(0, 0, w, h).data, bins = [new Float32Array(NB), new Float32Array(NB), new Float32Array(NB)];
    for (var i = 0; i < px.length; i += 4) { if (px[i + 3] < 8) continue; bins[0][px[i] * NB >> 8]++; bins[1][px[i + 1] * NB >> 8]++; bins[2][px[i + 2] * NB >> 8]++; }
    cache.set(key, bins); if (cache.size > 40) cache.delete(cache.keys().next().value);
    return bins;
  }
  function draw(bins) {
    var dpr = Math.min(2, W.devicePixelRatio || 1), cw = 132, ch = 56;
    cv.width = cw * dpr; cv.height = ch * dpr; cv.style.width = cw + "px"; cv.style.height = ch + "px";
    var g = cv.getContext("2d"); g.setTransform(dpr, 0, 0, dpr, 0, 0); g.clearRect(0, 0, cw, ch);
    var all = []; bins.forEach(function (b) { for (var i = 0; i < NB; i++) all.push(b[i]); }); all.sort(function (a, b) { return a - b; });
    var top = Math.max(1, all[Math.floor(all.length * 0.985)]);     // 양 끝에 몰린 값(검정·흰색 포화)이 그래프를 눌러 버리지 않게 한다
    var cols = ["rgba(255,70,70,.9)", "rgba(70,220,100,.9)", "rgba(90,150,255,.9)"];
    g.globalCompositeOperation = "lighter";
    bins.forEach(function (b, k) {
      g.beginPath(); g.moveTo(0, ch);
      for (var i = 0; i < NB; i++) { var v = Math.sqrt(Math.min(1, b[i] / top)); g.lineTo(i / (NB - 1) * cw, ch - v * (ch - 3)); }
      g.lineTo(cw, ch); g.closePath(); g.fillStyle = cols[k].replace(".9)", ".38)"); g.fill();
      g.strokeStyle = cols[k]; g.lineWidth = 1; g.beginPath();
      for (i = 0; i < NB; i++) { v = Math.sqrt(Math.min(1, b[i] / top)); var x = i / (NB - 1) * cw, y = ch - v * (ch - 3); i ? g.lineTo(x, y) : g.moveTo(x, y); }
      g.stroke();
    });
  }
  function ensure() {
    var r = root(); if (!r) return false;
    if (box && box.parentNode === r) return true;
    box = D.createElement("div"); box.className = "gx-hist"; box.setAttribute("aria-hidden", "true");
    cv = D.createElement("canvas"); box.appendChild(cv); r.appendChild(box); return true;
  }
  // 위치는 사진 비율과 상관없이 화면 오른쪽 아래(아래 도구 막대 바로 위) 한 곳에 고정한다 (CSS .gx-hist). 예전에는 사진 모서리를 따라 비율마다 자리가 바뀌었다.
  function place() { box.style.right = ""; box.style.bottom = ""; }
  function paint() {
    raf = 0;
    if (!on) { if (box) box.style.display = "none"; return; }
    if (!ensure()) return;
    var r = root(), im = curImg(), sheet = r.querySelector(".bx-sheet-open");
    if (!im || sheet) { box.style.display = "none"; return; }       // 동영상·로딩 중·정보창이 열려 있으면 숨긴다
    box.style.display = "";
    var key = im.currentSrc || im.src; if (key === lastSrc && box.__ok) return;
    try { place(); draw(compute(im)); lastSrc = key; box.__ok = 1; } catch (e) { box.style.display = "none"; }
  }
  function sched() { if (!raf) raf = requestAnimationFrame(paint); }
  function set(v) { on = !!v; try { localStorage.setItem(KEY, on ? "1" : "0"); } catch (e) {} lastSrc = null; if (box) box.__ok = 0; sched(); listeners.forEach(function (f) { try { f(on); } catch (e) {} }); }
  sh.GxHist = { isOn: function () { return on; }, toggle: function () { set(!on); return on; }, set: set, onChange: function (f) { listeners.push(f); } };

  // 사진 전환·이미지 교체(썸네일 → 미리보기)·정보창 열림은 DOM 변화와 이미지 load 로 알아낸다 (화면 상태에는 손대지 않는다)
  var mo = new MutationObserver(function () { if (on || box) sched(); });
  function boot() { mo.observe(D.body, { childList: true, subtree: true, attributes: true, attributeFilter: ["src", "class"] }); D.addEventListener("load", sched, true); W.addEventListener("resize", sched); sched(); }
  if (D.body) boot(); else D.addEventListener("DOMContentLoaded", boot);
}

// 0.88.4: 지도 "사진 보기" 핀 (안드로이드 앱 MapPins.kt 와 같게). 히트맵 대신 사진 핀을 지도 안의 그림(심볼 층)으로 그린다.
// 칸은 화면이 아니라 세계 좌표(정수 확대 단계의 64px 칸)로 나눠서, 지도를 옮겨도 칸과 대표 사진이 그대로다.
// 수는 히트맵 칸 수의 합, 대표 사진은 그 칸 범위의 가장 최근 사진 (/api/map/photos limit=1).
import { thumbUrl } from "./media.js";

const GRID = 64, PIN = 56, PAD = 8;
const world = (z) => 512 * 2 ** z;
const wx = (lon, z) => ((lon + 180) / 360) * world(z);
function wy(lat, z) {
  const r = (Math.max(-85, Math.min(85, lat)) * Math.PI) / 180;
  return ((1 - Math.log(Math.tan(Math.PI / 4 + r / 2)) / Math.PI) / 2) * world(z);
}
const lonOf = (x, z) => (x / world(z)) * 360 - 180;
const latOf = (y, z) => (Math.atan(Math.sinh(Math.PI * (1 - (2 * y) / world(z)))) * 180) / Math.PI;

/** 히트맵 칸 [위도, 경도, 수] 를 세계 64px 칸으로 묶는다. key 에는 보기 범위·거르기(q)가 들어간다 */
export function mxPinsOf(cells, zoom, q) {
  const z = Math.max(0, Math.min(22, Math.floor(zoom))),
    g = new Map();
  for (const [lat, lon, n] of cells) {
    const gx = Math.floor(wx(lon, z) / GRID), gy = Math.floor(wy(lat, z) / GRID), k = gx + ":" + gy;
    let a = g.get(k);
    if (!a) g.set(k, (a = { gx, gy, n: 0, la: 0, lo: 0 }));
    a.n += n;
    a.la += lat * n;
    a.lo += lon * n;
  }
  const out = [];
  for (const a of g.values()) {
    if (a.n <= 0) continue;
    const box = { west: lonOf(a.gx * GRID, z), south: latOf((a.gy + 1) * GRID, z), east: lonOf((a.gx + 1) * GRID, z), north: latOf(a.gy * GRID, z) };
    out.push({ lat: a.la / a.n, lon: a.lo / a.n, n: a.n, box, key: `${q}|${z}|${a.gx}|${a.gy}` });
  }
  return out;
}

// 칸마다 대표 사진 (null = 그 칸에 받을 사진이 없음). 페이지가 떠 있는 동안 기억한다
const covers = new Map();
let busy = 0;
const waiters = [];
async function gate(f) {
  if (busy >= 6) await new Promise((r) => waiters.push(r));
  busy++;
  try {
    return await f();
  } finally {
    busy--;
    waiters.length && waiters.shift()();
  }
}
async function coverOf(p, qs) {
  if (covers.has(p.key)) return covers.get(p.key);
  const b = p.box;
  const it = await gate(() =>
    fetch(`/api/map/photos?west=${b.west}&south=${b.south}&east=${b.east}&north=${b.north}&limit=1${qs}`, { credentials: "same-origin" })
      .then((r) => (r.ok ? r.json() : Promise.reject(r)))
      .then((d) => (d.items && d.items[0]) || null),
  ).catch(() => undefined); // 실패는 기억하지 않는다
  if (it === undefined) return null;
  covers.delete(p.key);
  covers.set(p.key, it);
  if (covers.size > 3000) covers.delete(covers.keys().next().value);
  return it;
}
/** 핀에 기억한 대표 사진 (누르면 그 사진을 크게 보기) */
export const mxPinCover = (key) => covers.get(key) || null;

const imgs = new Map();
function loadImg(id) {
  let p = imgs.get(id);
  if (!p) {
    p = new Promise((res) => {
      const im = new Image();
      im.onload = () => res(im);
      im.onerror = () => res(null);
      im.src = thumbUrl(id, 480);
    });
    imgs.set(id, p);
    if (imgs.size > 300) imgs.delete(imgs.keys().next().value);
  }
  return p;
}

function rr(g, x, y, w, h, r) {
  g.beginPath();
  g.roundRect ? g.roundRect(x, y, w, h, r) : g.rect(x, y, w, h);
}
/** 핀 그림: 둥근 정사각 썸네일 + 흰 테두리 + 그림자, 2장 이상이면 오른쪽 위 수 뱃지. 사진이 없으면 회색 칸에 수만 */
function drawPin(im, n, accent, dpr, order = 0, orderColor = "") {
  const side = PIN, all = side + PAD * 2,
    cv = document.createElement("canvas");
  cv.width = cv.height = Math.round(all * dpr);
  const g = cv.getContext("2d");
  g.scale(dpr, dpr);
  g.save();
  g.shadowColor = "rgba(0,0,0,.33)";
  g.shadowBlur = 6;
  g.shadowOffsetY = 1.5;
  g.fillStyle = "#fff";
  rr(g, PAD, PAD, side, side, 8);
  g.fill();
  g.restore();
  const ix = PAD + 2, iw = side - 4;
  g.save();
  rr(g, ix, ix, iw, iw, 6);
  g.clip();
  if (im) {
    const s = Math.max(iw / im.naturalWidth, iw / im.naturalHeight), w = im.naturalWidth * s, h = im.naturalHeight * s;
    g.drawImage(im, ix + (iw - w) / 2, ix + (iw - h) / 2, w, h);
  } else {
    g.fillStyle = "#e3e2ec";
    g.fillRect(ix, ix, iw, iw);
  }
  g.restore();
  if (n > 1 || !im) {
    const t = n.toLocaleString("ko-KR");
    g.font = "bold 11px system-ui,-apple-system,sans-serif";
    const tw = g.measureText(t).width, h = 18, w = Math.max(h, tw + 10);
    let cx = PAD + side - 2;
    if (cx + w / 2 > all) cx = all - w / 2;
    const cy = PAD + 2;
    g.fillStyle = accent;
    rr(g, cx - w / 2, cy - h / 2, w, h, h / 2);
    g.fill();
    g.strokeStyle = "#fff";
    g.lineWidth = 1.5;
    g.stroke();
    g.fillStyle = "#fff";
    g.textAlign = "center";
    g.textBaseline = "middle";
    g.fillText(t, cx, cy + 0.5);
  }
  if (order > 0) {
    // 0.88.13 (앱 0.21.27): 여행 경로의 차례 뱃지. 왼쪽 위, 높이 18 알약(글자 11 굵게, 너비는 글자에 맞춰 최소 18), 바탕은 경로 선과 같은 3색 위의 한 점
    const t = String(order);
    g.font = "bold 11px system-ui,-apple-system,sans-serif";
    const tw = g.measureText(t).width, h = 18, w = Math.max(h, tw + 10);
    let cx = PAD + 2;
    if (cx - w / 2 < 0) cx = w / 2;
    const cy = PAD + 2;
    g.fillStyle = orderColor;
    rr(g, cx - w / 2, cy - h / 2, w, h, h / 2);
    g.fill();
    g.strokeStyle = "#fff";
    g.lineWidth = 1.5;
    g.stroke();
    g.fillStyle = "#fff";
    g.textAlign = "center";
    g.textBaseline = "middle";
    g.fillText(t, cx, cy + 0.5);
  }
  return { width: cv.width, height: cv.height, data: new Uint8Array(g.getImageData(0, 0, cv.width, cv.height).data.buffer) };
}
/** 여행 경로 선과 같은 파랑 → 보라 → 청록 위의 한 점. t = 0(출발)~1(끝) */
export function mxGlowAt(t) {
  const C = [[0x5b, 0x6c, 0xff], [0xa2, 0x5c, 0xf6], [0x2d, 0xd4, 0xe4]], x = Math.max(0, Math.min(1, t)) * 2, i = Math.min(Math.floor(x), 1), f = x - i;
  return "#" + [0, 1, 2].map((k) => Math.round(C[i][k] + (C[i + 1][k] - C[i][k]) * f).toString(16).padStart(2, "0")).join("");
}

const EMPTY = { type: "FeatureCollection", features: [] };
/** 핀 층을 만든다 (스타일을 새로 읽을 때마다). on 이면 보인다 */
export function mxPinsInstall(map, on) {
  if (!map.getSource("mx-pins")) (map.addSource("mx-pins", { type: "geojson", data: EMPTY }), (last = ""));
  if (!map.getLayer("mx-pins"))
    map.addLayer({
      id: "mx-pins",
      type: "symbol",
      source: "mx-pins",
      layout: { "icon-image": ["get", "img"], "icon-allow-overlap": true, "icon-ignore-placement": true, "symbol-sort-key": ["get", "n"], visibility: on ? "visible" : "none" },
    });
  else map.setLayoutProperty("mx-pins", "visibility", on ? "visible" : "none");
  if (!on) {
    map.getSource("mx-pins").setData(EMPTY);
    shown = null;
    animId++;
    last = "";
  }
}

let tok = 0,
  last = "";
/**
 * 확대 단계가 한 단계 바뀔 때 핀이 사라졌다 새로 뜨지 않고 움직이게 한다 (0.88.14, 앱 0.21.28 과 같게).
 * 확대: 새 핀이 부모 핀(한 단계 낮은 칸) 자리에서 제 자리로 270ms 감속(easeOut cubic)으로 퍼진다.
 * 축소: 옛 핀이 새 부모 핀 자리로 모여든 뒤 새 핀으로 바뀐다. 부모를 못 찾으면 제자리, 핀이 400개 넘으면 생략
 */
const ANIM_MS = 270,
  ANIM_MAX = 400;
let shown = null, // { z, pins, feats } 지금 지도에 놓인 것 (빈 목록으로 바뀌어도 마지막 비어 있지 않은 것을 기억한다)
  animId = 0,
  grow = null; // 진행 중인 확대 애니메이션 { t0, z, par, from: Map(key → 출발 좌표), feats }
const keyZ = (k) => {
  const a = k.split("|");
  return { q: a[0], z: +a[1], gx: +a[2], gy: +a[3] };
};
const feat = (f, c) => ({ ...f, geometry: { type: "Point", coordinates: c } });
const cellKey = (k) => k.split("|").slice(2).join("|");
const parentOf = (par, key) => {
  const k = keyZ(key), q = par.get(Math.floor(k.gx / 2) + "|" + Math.floor(k.gy / 2));
  return q ? [q.lon, q.lat] : null;
};
const ease = (t) => 1 - Math.pow(1 - t, 3);
function put(src, feats, pins) {
  const set = (fs) => src.setData({ type: "FeatureCollection", features: fs });
  const prev = shown, z = pins.length ? keyZ(pins[0].key).z : -1;
  if (!feats.length) return (animId++, (grow = null), set(feats)); // 비우기: 기억은 그대로
  shown = { z, pins, feats };
  const my = ++animId;
  const tween = (from, to, done) => {
    const t0 = performance.now();
    const step = (now) => {
      if (my !== animId) return;
      const t = Math.min(1, (now - t0) / ANIM_MS), e = ease(t);
      set(to.map((f, i) => feat(f, [from[i][0] + (f.geometry.coordinates[0] - from[i][0]) * e, from[i][1] + (f.geometry.coordinates[1] - from[i][1]) * e])));
      t < 1 ? requestAnimationFrame(step) : done && done();
    };
    requestAnimationFrame(step);
  };
  const off = !window.requestAnimationFrame || feats.length > ANIM_MAX || (prev && prev.feats.length > ANIM_MAX);
  // 확대 중에 핀이 더 받아져 같은 단계로 다시 놓일 때는 애니메이션을 이어 간다
  if (grow && grow.z === z && performance.now() - grow.t0 < ANIM_MS && !off) {
    animId = grow.id;
    grow.feats = feats;
    for (const f of feats) grow.from.has(f.properties.key) || grow.from.set(f.properties.key, parentOf(grow.par, f.properties.key) || f.geometry.coordinates);
    return;
  }
  grow = null;
  if (!prev || off || prev.z < 0 || z < 0) return set(feats);
  const dz = z - prev.z;
  if (dz === 1) {
    // 확대: 새 핀을 부모 핀 자리에서 출발시킨다
    const par = new Map(prev.pins.map((q) => [cellKey(q.key), q]));
    const from = new Map();
    let any = false;
    for (const f of feats) {
      const c = parentOf(par, f.properties.key);
      c && (any = true);
      from.set(f.properties.key, c || f.geometry.coordinates);
    }
    if (!any) return set(feats);
    const g = (grow = { t0: performance.now(), z, par, from, feats, id: my });
    const step = (now) => {
      if (animId !== g.id || grow !== g) return;
      const t = Math.min(1, (now - g.t0) / ANIM_MS), e = ease(t);
      set(g.feats.map((f) => {
        const a = g.from.get(f.properties.key) || f.geometry.coordinates, c = f.geometry.coordinates;
        return feat(f, [a[0] + (c[0] - a[0]) * e, a[1] + (c[1] - a[1]) * e]);
      }));
      if (t < 1) requestAnimationFrame(step);
      else grow = null;
    };
    set(feats.map((f) => feat(f, from.get(f.properties.key))));
    requestAnimationFrame(step);
    return;
  }
  if (dz === -1) {
    // 축소: 옛 핀이 새 부모 핀 자리로 모여든 뒤 새 핀으로 바뀐다
    const par = new Map(pins.map((q) => [cellKey(q.key), q]));
    let any = false;
    const to = prev.feats.map((f) => {
      const c = parentOf(par, f.properties.key);
      c && (any = true);
      return c ? feat(f, c) : f;
    });
    if (!any) return set(feats);
    return tween(prev.feats.map((f) => f.geometry.coordinates), to, () => my === animId && set(feats));
  }
  set(feats);
}
/**
 * 핀을 지도에 놓는다 (0.88.7, 앱 0.21.19 와 같게): 대표 사진을 아는 핀만 놓고, 모르는 핀은 받은 뒤에 12개씩 묶어 놓는다.
 * 수만 있는 빈 핀을 먼저 놓았다가 사진으로 바꾸면 반짝거려서, 핀은 다 그려진 채로 나타난다. 핀 목록이 지난번과 같으면 소스를 다시 넣지 않는다
 */
export async function mxPlacePins(map, pins, accent, qs) {
  const my = ++tok, dpr = Math.min(3, window.devicePixelRatio || 1);
  pins = [...pins].sort((a, b) => (a.key < b.key ? -1 : a.key > b.key ? 1 : 0));
  const draw = async (known) => {
    const feats = [];
    for (const p of pins) {
      if (!known.has(p.key)) continue;
      const it = known.get(p.key);
      const name = `pin:${it ? it.id : "-"}:${p.n}`;
      if (!map.hasImage(name)) {
        const im = it ? await loadImg(it.id) : null;
        if (my !== tok) return;
        if (!map.hasImage(name)) map.addImage(name, drawPin(im, p.n, accent, dpr), { pixelRatio: dpr });
      }
      const b = p.box;
      feats.push({ type: "Feature", geometry: { type: "Point", coordinates: [p.lon, p.lat] }, properties: { img: name, n: p.n, key: p.key, w: b.west, s: b.south, e: b.east, nn: b.north } });
    }
    if (my !== tok) return;
    const fc = { type: "FeatureCollection", features: feats }, js = JSON.stringify(fc);
    if (js === last) return;
    const src = map.getSource("mx-pins");
    src && (put(src, feats, pins), (last = js));
  };
  const known = new Map();
  for (const p of pins) if (covers.has(p.key)) known.set(p.key, covers.get(p.key));
  await draw(known);
  const todo = pins.filter((p) => !known.has(p.key));
  for (let i = 0; i < todo.length && my === tok; i += 12) {
    const ch = todo.slice(i, i + 12);
    const got = await Promise.all(ch.map((p) => coverOf(p, qs)));
    if (my !== tok) return;
    ch.forEach((p, j) => known.set(p.key, got[j]));
    await draw(known);
  }
}
/**
 * 여행 경로의 머문 곳 핀 (0.88.9, 앱 MapPins.placeStops 와 같게): 첫 사진 + 장수 뱃지. 속성 si = 머문 곳 번호
 * stops: [{ lat, lon, items: [사진…] }]
 */
export async function mxPlaceStops(map, stops, accent) {
  const my = ++tok, dpr = Math.min(3, window.devicePixelRatio || 1), feats = [];
  for (let i = 0; i < stops.length; i++) {
    const s = stops[i], it = s.items[0], name = `pin:${it.id}:${s.items.length}:o${i + 1}/${stops.length}`;
    if (!map.hasImage(name)) {
      const im = await loadImg(it.id);
      if (my !== tok) return;
      if (!map.hasImage(name)) map.addImage(name, drawPin(im, s.items.length, accent, dpr, i + 1, mxGlowAt(stops.length > 1 ? i / (stops.length - 1) : 0)), { pixelRatio: dpr });
    }
    feats.push({ type: "Feature", geometry: { type: "Point", coordinates: [s.lon, s.lat] }, properties: { img: name, n: s.items.length, si: i } });
  }
  const fc = { type: "FeatureCollection", features: feats }, js = JSON.stringify(fc), src = map.getSource("mx-pins");
  js !== last && src && (animId++, (shown = null), src.setData(fc), (last = js));
}
/** 그리던 핀을 멈춘다 (보기를 바꿀 때) */
export const mxPinsStop = () => void ++tok;

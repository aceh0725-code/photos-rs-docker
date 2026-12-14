import { apiFetch } from "./net.js";

export const MX = {
  photoMs: 200,
  cellMs: 250,
  stuckMs: 1500,
  photosFirst: 120,
  photosMore: 120,
  photosCap: 1500,
  cellsLimit: 4e3,
  cellsLimitSmall: 4e3,
  cellPad: 0.5,
  cellSnap: 16,
  heatFade: [12, 15],
  clusterFrom: 4,
  pointsFrom: 15,
  clusterRadius: 54,
  maxZoom: 18.5,
  startMaxZoom: 12,
  cacheSize: 80,
  cacheTtl: 6e4,
  desktopMin: 900,
  split: 0.6,
  splitMin: 0.35,
  splitMax: 0.78,
  sheetPeek: 0, // 0.87.8: 폰도 앱처럼 바텀시트 없이 지도만 (사진 목록은 따로 화면)
  sheetMid: 0.55,
  ext: 160,
  spring: { k: 320, z: 1 },
  baseTimeout: 8e3,
  baseFailLimit: 4,
  vendor: "/vendor/maplibre-5.24.2/",
  world: "/maps/world.json",
  glyphs: "/maps/glyphs/{fontstack}/{range}.pbf",
  store: "gx.map3",
};

export const MX_EMPTY = { type: "FeatureCollection", features: [] };

export const MX_FONT = ["Noto Sans Regular"],
  MX_FONT_B = ["Noto Sans Bold"];

export let mxLibP = null,
  mxCfgP = null;

export function mxLoadLib() {
  if (window.maplibregl) return Promise.resolve(window.maplibregl);
  if (mxLibP) return mxLibP;
  mxLibP = new Promise((ok, no2) => {
    if (!document.querySelector("link[data-mx-css]")) {
      const l = document.createElement("link");
      l.rel = "stylesheet";
      l.href = MX.vendor + "maplibre-gl.css";
      l.dataset.mxCss = "1";
      document.head.appendChild(l);
    }
    const s = document.createElement("script");
    s.src = MX.vendor + "maplibre-gl-csp.js";
    s.async = true;
    s.onload = () => {
      const g = window.maplibregl;
      if (!g) {
        mxLibP = null;
        no2(new Error("maplibre missing"));
        return;
      }
      const w = MX.vendor + "maplibre-gl-csp-worker.js";
      try {
        g.setWorkerUrl ? g.setWorkerUrl(w) : (g.workerUrl = w);
      } catch { /* 의도: 지도·WebGL 객체가 이미 정리된 뒤에 불려도 무시 */ }
      ok(g);
    };
    s.onerror = () => {
      mxLibP = null;
      s.remove();
      no2(new Error("maplibre load failed"));
    };
    document.head.appendChild(s);
  });
  return mxLibP;
}

export function mxPrefetch() {
  try {
    const c = navigator.connection;
    if (c && (c.saveData || /2g/.test(c.effectiveType || ""))) return;
    for (const f of [
      "maplibre-gl-csp.js",
      "maplibre-gl-csp-worker.js",
      "maplibre-gl.css",
    ]) {
      if (document.querySelector(`link[data-mx-pf="${f}"]`)) continue;
      const l = document.createElement("link");
      l.rel = "prefetch";
      l.href = MX.vendor + f;
      l.dataset.mxPf = f;
      document.head.appendChild(l);
    }
  } catch { /* 의도: 브라우저가 그 기능을 지원하지 않거나 허용하지 않으면 건너뜀 */ }
}

export function mxConfig() {
  return (
    mxCfgP ||
    (mxCfgP = apiFetch("/api/map/config").catch(() => {
      mxCfgP = null;
      return {
        tiles: null,
        glyphs: null,
        attribution: "",
        direct_from_zoom: 12,
        level_offset: 2,
        max_level: 19,
      };
    }))
  );
}

export function mxFix(x) {
  return +x.toFixed(6);
}

export function mxSnap(v, q, up2) {
  return (up2 ? Math.ceil(v / q) : Math.floor(v / q)) * q;
}

export function mxVisible(map, insetBottom, ext) {
  const c = map.getContainer(),
    w = Math.max(1, c.clientWidth),
    h = Math.max(1, c.clientHeight - (insetBottom || 0));
  const a = map.unproject([0, ext || 0]),
    d = map.unproject([w, h]);
  return {
    w: a.lng,
    e: d.lng,
    n: Math.min(85.06, a.lat),
    s: Math.max(-85.06, d.lat),
    z: map.getZoom(),
    cx: (a.lng + d.lng) / 2,
    cy: (a.lat + d.lat) / 2,
  };
}

export function mxBox(w, s, e, n) {
  if (e - w >= 360) {
    w = -180;
    e = 180;
  } else {
    const k = Math.round((w + e) / 2 / 360);
    w -= k * 360;
    e -= k * 360;
  }
  return {
    west: mxFix(w),
    south: mxFix(Math.max(-90, s)),
    east: mxFix(e),
    north: mxFix(Math.min(90, n)),
  };
}

export function mxPhotoBox(v) {
  const q = (360 / (256 * 2 ** v.z)) * 8;
  return mxBox(
    mxSnap(v.w, q),
    mxSnap(v.s, q),
    mxSnap(v.e, q, 1),
    mxSnap(v.n, q, 1),
  );
}

export function mxHeatZ(z) {
  return (z < 11 ? Math.floor(z) + 1 : Math.floor(z)) + 1;
}

export function mxHeatR(f = 1) {
  const s = [];
  for (let k = 0; k <= 22; k++) {
    const cp2 = k < 11 ? 8 : 16;
    s.push(
      k,
      Math.min(60, 1.2 * f * cp2),
      k + 0.999,
      Math.min(60, 2.4 * f * cp2),
    );
  }
  return ["interpolate", ["linear"], ["zoom"], ...s];
}

export function mxLevel(z, cfg) {
  return Math.max(
    2,
    Math.min(cfg.max_level || 19, Math.floor(z) + (cfg.level_offset ?? 2)),
  );
}

export function mxCellBox(v, lv) {
  const q = (90 / 2 ** lv) * MX.cellSnap,
    dw = (v.e - v.w) * MX.cellPad,
    dh2 = (v.n - v.s) * MX.cellPad;
  return mxBox(
    mxSnap(v.w - dw, q),
    mxSnap(v.s - dh2, q),
    mxSnap(v.e + dw, q, 1),
    mxSnap(v.n + dh2, q, 1),
  );
}

export function mxInside(v, b2) {
  if (!b2) return false;
  if (b2.east - b2.west >= 360) return v.s >= b2.south && v.n <= b2.north;
  return v.w >= b2.west && v.e <= b2.east && v.s >= b2.south && v.n <= b2.north;
}

export function mxInView(lat, lon, v) {
  if (lat < v.s || lat > v.n) return false;
  if (v.e - v.w >= 360) return true;
  for (const k of [-360, 0, 360])
    if (lon + k >= v.w && lon + k <= v.e) return true;
  return false;
}

export function mxNum(n) {
  return n.toLocaleString("ko-KR");
}

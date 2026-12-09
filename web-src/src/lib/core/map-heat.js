import { MX_EMPTY, mxHeatR } from "./map-core.js";

export function mxCountText(x) {
  return [
    "case",
    [">=", x, 1e4],
    ["concat", ["to-string", ["round", ["/", x, 1e3]]], "k"],
    [">=", x, 1e3],
    ["concat", ["to-string", ["/", ["round", ["/", x, 100]], 10]], "k"],
    ["to-string", x],
  ];
}

export const MX_HEAT_K = [0.25, 0.42, 0.8],
  MX_HEAT_NAME = ["낮음", "보통", "높음"];

// 0.88.2 (앱과 같게): 히트맵 강도는 "보통"으로 고정 (예전에 기기에 저장한 값은 더 읽지 않는다)
export let mxHeatLv = 1;

export function mxHeatInt() {
  const k = MX_HEAT_K[mxHeatLv];
  return [
    "interpolate",
    ["linear"],
    ["zoom"],
    0,
    2.5 * k,
    6,
    2.6 * k,
    12,
    2.7 * k,
    15,
    2.9 * k,
  ];
}

export function mxHeatW(mx) {
  return [
    "interpolate",
    ["linear"],
    ["ln", ["+", 1, ["get", "n"]]],
    0,
    0,
    Math.log(1 + Math.max(1, mx)),
    1,
  ];
}

export const MX_HEAT = [
  ["mx-cells", "mx-heat"],
  ["mx-cells2", "mx-heat2"],
];

export function mxHeatAll(m, prop, val) {
  for (const [, id] of MX_HEAT)
    m.getLayer(id) && m.setPaintProperty(id, prop, val);
}

export function mxHeatSwap(m, d, geo, hx) {
  const fi = d.hf || 0,
    front = MX_HEAT[fi],
    back = MX_HEAT[1 - fi],
    src = m.getSource(back[0]);
  if (!src || !m.getLayer(back[1])) return;
  if (d.twOn) {
    const fs = m.getSource(front[0]);
    if (!fs) return;
    cancelAnimationFrame(d.gRaf);
    d.gRaf = 0;
    const from = d.gNow || d.gPrev,
      to2 = geo.features;
    d.gPrev = geo;
    if (
      !from ||
      !from.features.length ||
      !to2.length ||
      to2.length > 1800 ||
      from.features.length > 1800 ||
      matchMedia("(prefers-reduced-motion: reduce)").matches
    ) {
      m.setPaintProperty(front[1], "heatmap-weight", mxHeatW(hx));
      fs.setData(geo);
      d.gNow = null;
      return;
    }
    m.setPaintProperty(
      front[1],
      "heatmap-weight",
      mxHeatW(Math.max(hx, d.gHx || 1)),
    );
    d.gHx = hx;
    const A = from.features,
      cell = 4,
      key = (x, y) => Math.floor(x / cell) + "," + Math.floor(y / cell),
      hash = new Map();
    for (const f of A) {
      const c = f.geometry.coordinates,
        k = key(c[0], c[1]);
      (hash.get(k) || hash.set(k, []).get(k)).push(f);
    }
    const st = to2.map((f) => {
      const c = f.geometry.coordinates;
      let best = null,
        bd2 = 1e9;
      for (let dx = -1; dx <= 1; dx++)
        for (let dy = -1; dy <= 1; dy++)
          for (const g of hash.get(key(c[0] + dx * cell, c[1] + dy * cell)) ||
            []) {
            const e = g.geometry.coordinates,
              dd = (e[0] - c[0]) ** 2 + (e[1] - c[1]) ** 2;
            if (dd < bd2) {
              bd2 = dd;
              best = g;
            }
          }
      return best
        ? [
            best.geometry.coordinates[0],
            best.geometry.coordinates[1],
            best.properties.n,
          ]
        : [c[0], c[1], 0];
    });
    const t0 = performance.now(),
      D = 420;
    const step = (now) => {
      const p = Math.min(1, (now - t0) / D),
        k = 1 - (1 - p) ** 3;
      const cur = {
        type: "FeatureCollection",
        features: to2.map((f, i) => {
          const s = st[i],
            c = f.geometry.coordinates;
          return {
            type: "Feature",
            properties: { n: s[2] + (f.properties.n - s[2]) * k },
            geometry: {
              type: "Point",
              coordinates: [s[0] + (c[0] - s[0]) * k, s[1] + (c[1] - s[1]) * k],
            },
          };
        }),
      };
      d.gNow = p < 1 ? cur : null;
      try {
        fs.setData(cur);
      } catch { /* 의도: 지도·WebGL 객체가 이미 정리된 뒤에 불려도 무시 */ }
      if (p < 1) d.gRaf = requestAnimationFrame(step);
      else {
        d.gRaf = 0;
        try {
          m.setPaintProperty(front[1], "heatmap-weight", mxHeatW(hx));
        } catch { /* 의도: 지도·WebGL 객체가 이미 정리된 뒤에 불려도 무시 */ }
      }
    };
    d.gRaf = requestAnimationFrame(step);
    return;
  }
  const tok = (d.hTok = (d.hTok || 0) + 1);
  m.setPaintProperty(back[1], "heatmap-weight", mxHeatW(hx));
  src.setData(geo);
  let done = false;
  const flip = () => {
    if (done) return;
    done = true;
    m.off("sourcedata", on);
    if (d.hTok !== tok) return;
    d.hf = 1 - fi;
    try {
      m.setPaintProperty(back[1], "heatmap-opacity", d.hOp || 0.8);
      m.setPaintProperty(front[1], "heatmap-opacity", 0);
    } catch { /* 의도: 지도·WebGL 객체가 이미 정리된 뒤에 불려도 무시 */ }
  };
  const on = (e) => {
    if (e.sourceId === back[0] && e.isSourceLoaded) flip();
  };
  m.on("sourcedata", on);
  setTimeout(flip, 350);
}

export function mxInstall(map, P, d) {
  const add = (id, src) => map.getSource(id) || map.addSource(id, src);
  add("mx-cells", { type: "geojson", data: d.cells || MX_EMPTY, buffer: 32 });
  add("mx-cells2", { type: "geojson", data: d.cells || MX_EMPTY, buffer: 32 });
  add("mx-sel", { type: "geojson", data: d.sel || MX_EMPTY });
  add("mx-me", { type: "geojson", data: d.me || MX_EMPTY });
  add("mx-cq-c", { type: "geojson", data: d.cqC || MX_EMPTY });
  add("mx-cq-k", { type: "geojson", data: d.cqK || MX_EMPTY });
  const before = (map.getStyle().layers.find((l) => l.type === "symbol") || {})
    .id;
  const L = (spec, b2) => map.getLayer(spec.id) || map.addLayer(spec, b2);
  MX_HEAT.forEach(([src, id], i) =>
    L(
      {
        id,
        type: "heatmap",
        source: src,
        paint: {
          "heatmap-weight": mxHeatW(d.hmax || 50),
          "heatmap-intensity": mxHeatInt(),
          "heatmap-radius": mxHeatR(d.heatF || 1),
          "heatmap-opacity": i === (d.hf || 0) ? d.hOp || 0.8 : 0,
          "heatmap-opacity-transition": {
            duration: d.twOn ? 0 : 220,
            delay: 0,
          },
          "heatmap-color": [
            "interpolate",
            ["linear"],
            ["heatmap-density"],
            0,
            "rgba(37,99,235,0)",
            0.03,
            "rgba(37,99,235,0.12)",
            0.12,
            "rgba(37,99,235,0.45)",
            0.22,
            "rgba(56,189,248,0.7)",
            0.42,
            "rgba(74,222,128,0.78)",
            0.62,
            "rgba(250,204,21,0.86)",
            0.84,
            "rgba(251,146,60,0.8)",
            1,
            "rgba(244,114,94,0.7)",
          ],
        },
      },
      before,
    ),
  );
  {
    const lv = { visibility: d.cqOn ? "visible" : "none" };
    L(
      {
        id: "mx-cq-c-f",
        type: "fill",
        source: "mx-cq-c",
        layout: lv,
        paint: { "fill-color": P.clu, "fill-opacity": 0.38 },
      },
      before,
    );
    L(
      {
        id: "mx-cq-c-l",
        type: "line",
        source: "mx-cq-c",
        layout: lv,
        paint: { "line-color": P.clu, "line-width": 1.2 },
      },
      before,
    );
    L(
      {
        id: "mx-cq-k-f",
        type: "fill",
        source: "mx-cq-k",
        layout: lv,
        paint: { "fill-color": P.clu, "fill-opacity": 0.38 },
      },
      before,
    );
    L(
      {
        id: "mx-cq-k-l",
        type: "line",
        source: "mx-cq-k",
        layout: lv,
        paint: { "line-color": P.clu, "line-width": 1.2 },
      },
      before,
    );
    for (const [sid, src] of [
      ["hc", "mx-cq-c"],
      ["hk", "mx-cq-k"],
    ]) {
      L(
        {
          id: "mx-cq-" + sid + "-f",
          type: "fill",
          source: src,
          layout: lv,
          filter: ["==", ["get", "id"], ""],
          paint: { "fill-color": P.clu, "fill-opacity": 0.4 },
        },
        before,
      );
      L(
        {
          id: "mx-cq-" + sid + "-l",
          type: "line",
          source: src,
          layout: { ...lv, "line-join": "round" },
          filter: ["==", ["get", "id"], ""],
          paint: { "line-color": P.clu, "line-width": 3.5 },
        },
        before,
      );
    }
  }
  // 0.88.9 (앱 0.21.22 와 같게): 여행 경로의 선. 6시간 넘게 빈 사이는 점선
  // 0.88.13 (앱 0.21.27): 색은 출발에서 끝으로 파랑 → 보라 → 청록. 선은 구간마다 속성 t = 그 구간이 경로의 어디쯤인지(0~1)
  const TRIP_COLOR = ["interpolate", ["linear"], ["get", "t"], 0, "#5B6CFF", 0.5, "#A25CF6", 1, "#2DD4E4"];
  add("mx-trip", { type: "geojson", data: d.trip || MX_EMPTY });
  L({ id: "mx-trip", type: "line", source: "mx-trip", filter: ["==", ["get", "gap"], 0], layout: { "line-cap": "round", "line-join": "round" }, paint: { "line-color": TRIP_COLOR, "line-width": 3.5, "line-opacity": 0.9 } });
  L({ id: "mx-trip-gap", type: "line", source: "mx-trip", filter: ["==", ["get", "gap"], 1], layout: { "line-cap": "round" }, paint: { "line-color": TRIP_COLOR, "line-width": 2.5, "line-opacity": 0.7, "line-dasharray": [1.5, 2] } });
  L({
    id: "mx-me",
    type: "circle",
    source: "mx-me",
    paint: {
      "circle-color": P.me,
      "circle-radius": 7,
      "circle-stroke-color": "#fff",
      "circle-stroke-width": 3,
    },
  });
  L({
    id: "mx-sel",
    type: "circle",
    source: "mx-sel",
    paint: {
      "circle-color": P.sel,
      "circle-radius": 9,
      "circle-stroke-color": "#fff",
      "circle-stroke-width": 3,
    },
  });
}

export function mxTrkLook(m, T, still, band) {
  let sw = 0,
    sx = 0,
    sy = 0;
  T.pts.forEach((p, i) => {
    const w = Math.max(1, p[3]);
    sw += w;
    sx += w * T.xy[i][0];
    sy += w * p[0];
  });
  if (!sw) return;
  let lo2 = sx / sw;
  while (lo2 > 180) lo2 -= 360;
  while (lo2 < -180) lo2 += 360;
  const la = Math.max(-80, Math.min(80, sy / sw));
  let to2 = { center: [lo2, la], zoom: 0 };
  try {
    const tr = m.transform,
      H = tr.height,
      cpy = tr.centerPoint.y,
      mid = band ? (band.top + band.bot) / 2 : cpy;
    const my = (l) =>
      0.5 -
      Math.log(Math.tan(Math.PI / 4 + (l * Math.PI) / 360)) / (2 * Math.PI);
    const myInv = (v) =>
      ((2 * Math.atan(Math.exp((0.5 - v) * 2 * Math.PI)) - Math.PI / 2) * 180) /
      Math.PI;
    if (band && band.bot - band.top > 20) {
      for (const z of [0, 0.4, 0.8, 1.2, 1.6, 2, 2.5, 3, 3.5, 4]) {
        const Wz = 512 * 2 ** z;
        if (Wz < H) continue;
        const yT = my(la) * Wz;
        const yc2 = Math.max(H / 2, Math.min(Wz - H / 2, yT - (mid - cpy)));
        const sy2 = cpy + yT - yc2;
        to2 = { center: [lo2, myInv(yc2 / Wz)], zoom: z };
        if (sy2 >= band.top && sy2 <= band.bot) break;
      }
    }
  } catch {
    to2 = { center: [lo2, la], zoom: 0 };
  }
  try {
    m.easeTo({
      center: to2.center,
      zoom: to2.zoom,
      duration: still ? 0 : 600,
      essential: true,
    });
  } catch { /* 의도: 지도·WebGL 객체가 이미 정리된 뒤에 불려도 무시 */ }
  return to2.zoom;
}


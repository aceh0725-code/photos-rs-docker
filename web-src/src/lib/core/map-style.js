import { MX, MX_FONT, MX_FONT_B } from "./map-core.js";

export function mxDark() {
  const r = document.documentElement;
  return (
    r.dataset.theme === "dark" ||
    (r.dataset.theme !== "light" &&
      matchMedia("(prefers-color-scheme: dark)").matches)
  );
}

export function mxPal(dark) {
  return dark
    ? {
        land: "#16181c",
        water: "#0d1a24",
        park: "#18201b",
        bld: "#1d2024",
        road: "#2a2e35",
        roadMaj: "#353a42",
        motor: "#4a4232",
        border: "#5b5866",
        border2: "#3a3a44",
        text: "#d5d9df",
        text2: "#8f96a1",
        halo: "rgba(16,18,22,.92)",
        waterText: "#6f9cc0",
        clu: "#3b82f6",
        pt: "#60a5fa",
        sel: "#fb7185",
        me: "#22c55e",
        stroke: "#0e1013",
      }
    : {
        land: "#f4f4f1",
        water: "#c8dce8",
        park: "#e2eadc",
        bld: "#e7e5e0",
        road: "#ffffff",
        roadMaj: "#ffffff",
        motor: "#fbe3a6",
        border: "#a49db5",
        border2: "#cbc5d6",
        text: "#2f333a",
        text2: "#6b717b",
        halo: "rgba(255,255,255,.94)",
        waterText: "#4a7aa3",
        clu: "#2563eb",
        pt: "#2563eb",
        sel: "#e11d48",
        me: "#16a34a",
        stroke: "#ffffff",
      };
}

export function mxStyleOnline(cfg, P) {
  const nm = ["coalesce", ["get", "name:ko"], ["get", "name"]];
  const lab = (extra) => ({
    "text-color": P.text,
    "text-halo-color": P.halo,
    "text-halo-width": 1.3,
    ...extra,
  });
  const road = (id, cls, minz, col, w0, w1) => ({
    id,
    type: "line",
    source: "omt",
    "source-layer": "transportation",
    minzoom: minz,
    filter: ["in", ["get", "class"], ["literal", cls]],
    layout: { "line-cap": "round", "line-join": "round" },
    paint: {
      "line-color": col,
      "line-width": [
        "interpolate",
        ["exponential", 1.5],
        ["zoom"],
        minz,
        w0,
        18,
        w1,
      ],
    },
  });
  return {
    version: 8,
    glyphs: cfg.glyphs,
    sources: {
      omt: {
        type: "vector",
        url: cfg.tiles,
        attribution:
          cfg.attribution ||
          "\xA9 OpenMapTiles \xA9 OpenStreetMap contributors",
      },
    },
    layers: [
      { id: "bg", type: "background", paint: { "background-color": P.land } },
      {
        id: "park",
        type: "fill",
        source: "omt",
        "source-layer": "park",
        paint: { "fill-color": P.park },
      },
      {
        id: "landcover",
        type: "fill",
        source: "omt",
        "source-layer": "landcover",
        filter: [
          "in",
          ["get", "class"],
          ["literal", ["wood", "grass", "farmland"]],
        ],
        paint: { "fill-color": P.park, "fill-opacity": 0.55 },
      },
      {
        id: "water",
        type: "fill",
        source: "omt",
        "source-layer": "water",
        paint: { "fill-color": P.water },
      },
      {
        id: "waterway",
        type: "line",
        source: "omt",
        "source-layer": "waterway",
        minzoom: 8,
        paint: {
          "line-color": P.water,
          "line-width": ["interpolate", ["linear"], ["zoom"], 8, 0.5, 15, 2.5],
        },
      },
      {
        id: "building",
        type: "fill",
        source: "omt",
        "source-layer": "building",
        minzoom: 14,
        paint: { "fill-color": P.bld },
      },
      road("road-minor", ["minor", "service", "tertiary"], 11, P.road, 0.4, 10),
      road(
        "road-major",
        ["primary", "secondary", "trunk"],
        6,
        P.roadMaj,
        0.4,
        16,
      ),
      road("road-motorway", ["motorway"], 5, P.motor, 0.5, 18),
      {
        id: "boundary-state",
        type: "line",
        source: "omt",
        "source-layer": "boundary",
        minzoom: 4,
        filter: [
          "all",
          ["==", ["get", "admin_level"], 4],
          ["!=", ["get", "maritime"], 1],
        ],
        paint: {
          "line-color": P.border2,
          "line-dasharray": [2, 2],
          "line-width": 0.8,
        },
      },
      {
        id: "boundary-country",
        type: "line",
        source: "omt",
        "source-layer": "boundary",
        filter: [
          "all",
          ["==", ["get", "admin_level"], 2],
          ["!=", ["get", "maritime"], 1],
        ],
        paint: {
          "line-color": P.border,
          "line-width": ["interpolate", ["linear"], ["zoom"], 0, 0.6, 8, 1.6],
        },
      },
      {
        id: "road-label",
        type: "symbol",
        source: "omt",
        "source-layer": "transportation_name",
        minzoom: 14,
        layout: {
          "symbol-placement": "line",
          "text-field": nm,
          "text-font": MX_FONT,
          "text-size": 11,
        },
        paint: lab({ "text-color": P.text2 }),
      },
      {
        id: "water-label",
        type: "symbol",
        source: "omt",
        "source-layer": "water_name",
        layout: { "text-field": nm, "text-font": MX_FONT, "text-size": 12 },
        paint: lab({ "text-color": P.waterText }),
      },
      {
        id: "place-minor",
        type: "symbol",
        source: "omt",
        "source-layer": "place",
        minzoom: 11,
        filter: [
          "in",
          ["get", "class"],
          [
            "literal",
            ["suburb", "quarter", "neighbourhood", "village", "hamlet"],
          ],
        ],
        layout: { "text-field": nm, "text-font": MX_FONT, "text-size": 12 },
        paint: lab({ "text-color": P.text2 }),
      },
      {
        id: "place-town",
        type: "symbol",
        source: "omt",
        "source-layer": "place",
        minzoom: 7,
        filter: ["==", ["get", "class"], "town"],
        layout: {
          "text-field": nm,
          "text-font": MX_FONT,
          "text-size": ["interpolate", ["linear"], ["zoom"], 7, 11, 13, 14],
        },
        paint: lab(),
      },
      {
        id: "place-city",
        type: "symbol",
        source: "omt",
        "source-layer": "place",
        minzoom: 3,
        filter: ["==", ["get", "class"], "city"],
        layout: {
          "text-field": nm,
          "text-font": MX_FONT,
          "symbol-sort-key": ["get", "rank"],
          "text-size": ["interpolate", ["linear"], ["zoom"], 3, 11, 10, 16],
        },
        paint: lab(),
      },
      {
        id: "place-state",
        type: "symbol",
        source: "omt",
        "source-layer": "place",
        minzoom: 5,
        maxzoom: 9,
        filter: ["==", ["get", "class"], "state"],
        layout: { "text-field": nm, "text-font": MX_FONT, "text-size": 11 },
        paint: lab({ "text-color": P.text2 }),
      },
      {
        id: "place-country",
        type: "symbol",
        source: "omt",
        "source-layer": "place",
        maxzoom: 9,
        filter: ["==", ["get", "class"], "country"],
        layout: {
          "text-field": nm,
          "text-font": MX_FONT_B,
          "symbol-sort-key": ["get", "rank"],
          "text-size": ["interpolate", ["linear"], ["zoom"], 1, 11, 6, 15],
        },
        paint: lab(),
      },
    ],
  };
}

export function mxStyleOffline(P) {
  const o = location.origin;
  return {
    version: 8,
    glyphs: o + MX.glyphs,
    sources: {
      world: {
        type: "geojson",
        data: o + MX.world,
        attribution: "Natural Earth",
        maxzoom: 8,
        tolerance: 0.6,
      },
    },
    layers: [
      { id: "bg", type: "background", paint: { "background-color": P.water } },
      {
        id: "land",
        type: "fill",
        source: "world",
        filter: ["==", ["get", "k"], "land"],
        paint: { "fill-color": P.land },
      },
      {
        id: "border",
        type: "line",
        source: "world",
        filter: ["==", ["get", "k"], "border"],
        paint: {
          "line-color": P.border,
          "line-width": ["interpolate", ["linear"], ["zoom"], 0, 0.5, 8, 1.4],
        },
      },
      {
        id: "country",
        type: "symbol",
        source: "world",
        maxzoom: 8,
        filter: ["==", ["get", "k"], "country"],
        layout: {
          "text-field": ["get", "name"],
          "text-font": MX_FONT_B,
          "symbol-sort-key": ["get", "minz"],
          "text-size": ["interpolate", ["linear"], ["zoom"], 1, 11, 6, 15],
        },
        paint: {
          "text-color": P.text,
          "text-halo-color": P.halo,
          "text-halo-width": 1.3,
        },
      },
      {
        id: "city",
        type: "symbol",
        source: "world",
        minzoom: 4,
        filter: ["==", ["get", "k"], "city"],
        layout: {
          "text-field": ["get", "name"],
          "text-font": MX_FONT,
          "symbol-sort-key": ["get", "minz"],
          "text-size": 12,
        },
        paint: {
          "text-color": P.text2,
          "text-halo-color": P.halo,
          "text-halo-width": 1.3,
        },
      },
    ],
  };
}

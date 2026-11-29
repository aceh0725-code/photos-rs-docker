import { MX, MX_EMPTY } from "./map-core.js";

export function mxPoint(lat, lon) {
  return lat == null
    ? MX_EMPTY
    : {
        type: "FeatureCollection",
        features: [
          {
            type: "Feature",
            properties: {},
            geometry: { type: "Point", coordinates: [lon, lat] },
          },
        ],
      };
}

export function mxSheetHeights(root, top) {
  const H = Math.max(MX.sheetPeek + 140, root.clientHeight - top),
    ih2 = window.innerHeight || H,
    below = Math.max(0, ih2 - root.getBoundingClientRect().bottom);
  return [
    MX.sheetPeek,
    Math.max(
      MX.sheetPeek + 80,
      Math.min(H - 80, Math.round(ih2 * MX.sheetMid - below)),
    ),
    H,
  ];
}

export const MXT = {
  H: 36e5,
  D: 864e5,
  zoomHold: 1350,
  zoomBy: 3,
  minSpan: 864e5,
  winDiv: 20,
  winMin: 6 * 36e5,
  winMax: 90 * 864e5,
  emitMs: 100,
  ease: 0.3,
  edgeZone: 0.14,
  edgeV: 0.2,
  edgeAcc: 0.15,
  edgeRamp: 6e3,
};

export const MXT_STEPS = [
  ["h", 1],
  ["h", 3],
  ["h", 6],
  ["h", 12],
  ["d", 1],
  ["d", 2],
  ["d", 7],
  ["m", 1],
  ["m", 3],
  ["m", 6],
  ["y", 1],
  ["y", 2],
  ["y", 5],
];

export function mxtOff(tz, ms) {
  try {
    const p = {};
    for (const x of new Intl.DateTimeFormat("en-US", {
      timeZone: tz,
      hourCycle: "h23",
      year: "numeric",
      month: "2-digit",
      day: "2-digit",
      hour: "2-digit",
      minute: "2-digit",
      second: "2-digit",
    }).formatToParts(new Date(ms)))
      p[x.type] = x.value;
    return (
      Date.UTC(+p.year, +p.month - 1, +p.day, +p.hour, +p.minute, +p.second) -
      Math.floor(ms / 1e3) * 1e3
    );
  } catch {
    return 0;
  }
}

export function mxtLabel(f, t, tz) {
  const o = mxtOff(tz, (f + t) / 2),
    z = (n) => String(n).padStart(2, "0"),
    A = new Date(f + o),
    E = new Date(t - 1 + o);
  const ds = (x) =>
    `${x.getUTCFullYear()}.${z(x.getUTCMonth() + 1)}.${z(x.getUTCDate())}`;
  if (t - f < 2 * MXT.D)
    return `${ds(A)} ${z(A.getUTCHours())}시 ~ ${ds(A) === ds(E) ? "" : ds(E) + " "}${z(E.getUTCHours())}시`;
  return ds(A) === ds(E) ? ds(A) : `${ds(A)} ~ ${ds(E)}`;
}

export function mxPinEl(color) {
  const el = document.createElement("div");
  el.className = "mx-pin";
  el.setAttribute("aria-hidden", "true");
  el.style.cssText =
    "width:30px;height:40px;pointer-events:none;filter:drop-shadow(0 2px 3px rgba(0,0,0,.35))";
  el.innerHTML =
    '<svg viewBox="0 0 30 40" width="30" height="40"><path d="M15 39C15 39 2 24.5 2 14.5a13 13 0 0 1 26 0C28 24.5 15 39 15 39z" fill="' +
    (color || "#e53935") +
    '" stroke="#fff" stroke-width="2.4" stroke-linejoin="round"/><circle cx="15" cy="14.5" r="5" fill="#fff"/></svg>';
  return el;
}

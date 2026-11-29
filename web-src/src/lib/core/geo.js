import { sh } from "./shared.js";
export let gxGeoD = null,
  gxGeoCb = [];

export function gxLoadGeo(cb) {
  if (gxGeoD) return cb();
  gxGeoCb.push(cb);
  if (gxGeoCb.length > 1) return;
  fetch("/maps/places.json")
    .then((r) => r.json())
    .then((d) => {
      const bk = new Map();
      d.w.forEach((p, i) => {
        const k = Math.floor(p[0] / 2) + "," + Math.floor(p[1] / 2);
        let l = bk.get(k);
        l || bk.set(k, (l = []));
        l.push(i);
      });
      gxGeoD = { d, bk };
      gxGeoCb.splice(0).forEach((f) => f());
    })
    .catch(() => {
      gxGeoCb = [];
    });
}

export function gxKm(a, b2, c, d) {
  const x = (d - b2) * Math.cos(((a + c) * Math.PI) / 360),
    y = c - a;
  return Math.hypot(x, y) * 111.2;
}

export function gxRegion(lat, lon) {
  if (!gxGeoD) return null;
  const { d, bk } = gxGeoD;
  if (lat > 32.5 && lat < 39 && lon > 124 && lon < 132) {
    let best = null,
      bd2 = 1e9;
    for (const p of d.kr) {
      const k = gxKm(lat, lon, p[2], p[3]);
      if (k < bd2) {
        bd2 = k;
        best = p;
      }
    }
    if (best && bd2 <= 35)
      return best[1] === best[0] ? best[0] : best[1] + " " + best[0];
    if (best && bd2 <= 90) return best[1];
  }
  let wb = null,
    wd = 1e9;
  const cx = Math.floor(lat / 2),
    cy = Math.floor(lon / 2);
  for (let r = 0; r <= 8; r++) {
    for (let i = cx - r; i <= cx + r; i++)
      for (let j = cy - r; j <= cy + r; j++) {
        if (Math.max(Math.abs(i - cx), Math.abs(j - cy)) !== r) continue;
        const l = bk.get(i + "," + j);
        if (l)
          for (const ix of l) {
            const p = d.w[ix],
              k = gxKm(lat, lon, p[0], p[1]);
            if (k < wd) {
              wd = k;
              wb = p;
            }
          }
      }
    if (wb && wd < r * 150) break;
  }
  if (!wb) return null;
  const cn = d.cc[wb[3]] || wb[3];
  if (wd <= 120) return wb[2] + ", " + cn;
  if (wd <= 700) return cn;
  return null;
}

sh.gxPlaceLoad = (la, lo2, cb) => {
  try {
    gxLoadGeo(() => cb(gxRegion(la, lo2)));
  } catch {
    cb(null);
  }
};

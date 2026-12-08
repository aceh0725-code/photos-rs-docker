import { noted } from "./safe.js";
import { mxSc } from "./map-data.js";
import { gxReg } from "./registry.js";
import { mxCqGeo, mxCqPrep } from "./map-country.js";

export const MX_CQ_COLS = [2, 3, 4, 5],
  MX_NONE = [];

export let mxCqYf = 0;

export function gxAnchorOf(pq, el, mt) {
  if (!pq || !el || !pq.rows || !pq.rows.length) return null;
  const top = el.scrollTop + mt + 1,
    R = pq.rows;
  let y = mt;
  for (let x = 0; x < R.length; x++) {
    const rw = R[x],
      hh2 = rw.height;
    if (y + hh2 > top && (rw.kind === "items" || rw.kind === "skel")) {
      const gi =
        rw.kind === "items" ? (rw.cells[0] ? rw.cells[0].index : -1) : rw.base;
      return gi >= 0 ? { gi, off: y - el.scrollTop } : null;
    }
    y += hh2;
  }
  return null;
}

export function mxYfRef(el) {
  if (el && !el.__st) {
    el.__st = 1;
    for (const t of ["touchstart", "touchmove", "pointerdown", "pointermove"])
      el.addEventListener(t, (e) => e.stopPropagation(), { passive: true });
  }
}

export function mxPct(p) {
  return p <= 0
    ? "0%"
    : p < 0.1
      ? "0.1% 미만"
      : p < 10
        ? p.toFixed(1) + "%"
        : Math.round(p) + "%";
}

export function mxCqColsLoad() {
  try {
    const o = JSON.parse(localStorage.getItem("gx.cqc") || "{}");
    return {
      c: MX_CQ_COLS.includes(o.c) ? o.c : 2,
      k: MX_CQ_COLS.includes(o.k) ? o.k : 3,
    };
  } catch {
    return { c: 2, k: 3 };
  }
}

export function mxCqColsOf(cq) {
  const t = (cq && cq.tab) || "c",
    v = cq && cq.cols && cq.cols[t];
  return MX_CQ_COLS.includes(v) ? v : t === "c" ? 2 : 3;
}

export async function mxCqPhotos(r, lvd, live, onPart) {
  const cap = 3e3,
    yb = r.yy ? Math.min(30, Math.max(0, r.yy - 2e3)) : -1,
    cl = (r.cl || []).filter((c) => yb < 0 || (c[4] >> yb) & 1),
    set = new Set(),
    bk = new Map();
  for (const c of cl) {
    set.add(Math.floor(c[0] / lvd) + "," + Math.floor(c[1] / lvd));
    const k = Math.floor(c[0] / 3) + "," + Math.floor(c[1] / 3);
    let g = bk.get(k);
    if (!g) bk.set(k, (g = { s: 90, n: -90, w: 180, e: -180 }));
    if (c[0] < g.s) g.s = c[0];
    if (c[0] > g.n) g.n = c[0];
    if (c[1] < g.w) g.w = c[1];
    if (c[1] > g.e) g.e = c[1];
  }
  const boxes = [...bk.values()].map((g) => ({
    s: Math.max(-90, g.s - lvd),
    n: Math.min(90, g.n + lvd),
    w: Math.max(-180, g.w - lvd),
    e: Math.min(180, g.e + lvd),
  }));
  const sc2 = mxSc !== "all" ? "&scope=" + encodeURIComponent(mxSc) : "";
  const seen = new Map();
  let fail = 0,
    next = 0,
    done = 0;
  let lastFlush = 0;
  const flush = (end) => {
    const now = Date.now();
    if (!end && now - lastFlush < 400) return;
    lastFlush = now;
    if (live.on)
      onPart(
        [...seen.values()].sort((a, b2) =>
          a.taken_at < b2.taken_at ? 1 : a.taken_at > b2.taken_at ? -1 : 0,
        ),
        done,
        boxes.length,
        !!end,
        fail,
      );
  };
  async function worker() {
    while (live.on && next < boxes.length && seen.size < cap) {
      // 한꺼번에 다 받지 않고, 화면에서 더 달라고 할 때(live.want)만 이어서 받는다
      while (live.on && live.want != null && seen.size >= live.want) await new Promise((r) => setTimeout(r, 120));
      if (!live.on) break;
      const bx = boxes[next++];
      let cur = null;
      for (let pg = 0; pg < 12 && live.on && seen.size < cap; pg++) {
        while (live.on && live.want != null && seen.size >= live.want) await new Promise((r) => setTimeout(r, 120));
        if (!live.on) break;
        let d;
        try {
          const rr = await fetch(
            `/api/map/photos?west=${bx.w}&south=${bx.s}&east=${bx.e}&north=${bx.n}&limit=300` +
              (cur ? "&cursor=" + encodeURIComponent(cur) : "") +
              sc2,
            { credentials: "same-origin" },
          );
          if (!rr.ok) throw new Error("photos");
          d = gxReg(await rr.json());
        } catch {
          fail++;
          break;
        }
        for (const it of d.items || [])
          if (
            it.latitude != null &&
            set.has(
              Math.floor(it.latitude / lvd) +
                "," +
                Math.floor(it.longitude / lvd),
            )
          ) {
            if (
              yb < 0 ||
              Math.min(
                30,
                Math.max(0, new Date(it.taken_at).getUTCFullYear() - 2e3),
              ) === yb
            )
              seen.set(it.id, it);
          }
        if (!d.has_more || !d.next_cursor) break;
        cur = d.next_cursor;
        flush(false);
      }
      done++;
      flush(false);
    }
  }
  await Promise.all([worker(), worker(), worker()]);
  flush(true);
}

export function mxCqDay(t, tz, o) {
  try {
    return new Intl.DateTimeFormat("ko-KR", { timeZone: tz, ...o }).format(
      new Date(t * 1e3),
    );
  } catch {
    return "";
  }
}

export function mxCqLists(G2) {
  const nm = (iso) => {
    const r = G2.c.find((x) => x.f.properties.id === iso);
    return r ? r.f.properties.n : iso;
  };
  const lit = {},
    tot = {};
  for (const r of G2.sub) {
    tot[r.iso] = (tot[r.iso] || 0) + 1;
    if (r.n > 0) lit[r.iso] = (lit[r.iso] || 0) + 1;
  }
  // 한국 시·군·구는 앱처럼 시·도 이름을 앞에 붙인다 ("충남 논산시")
  const PROV = { 11: "서울", 21: "부산", 22: "대구", 23: "인천", 24: "광주", 25: "대전", 26: "울산", 29: "세종", 31: "경기", 32: "강원", 33: "충북", 34: "충남", 35: "전북", 36: "전남", 37: "경북", 38: "경남", 39: "제주" };
  const mk = (r, kr) => ({
    key: r.f.properties.id,
    id: r.f.properties.id,
    name: kr && r.iso === "KOR" && PROV[String(r.f.properties.id).slice(0, 2)] ? PROV[String(r.f.properties.id).slice(0, 2)] + " " + r.f.properties.n : r.f.properties.n,
    n: r.n,
    cells: r.cl ? r.cl.length : 0,
    t0: r.t0 || 0,
    ym: r.ym | 0,
    yn: r.yn || {},
    ynb: r.ynb | 0,
    lat: r.bc ? r.bc[0] : 0,
    lon: r.bc ? r.bc[1] : 0,
    kr,
    iso: kr ? r.iso : r.f.properties.id,
    parent: kr ? nm(r.iso) : "",
    k: kr ? 0 : lit[r.f.properties.id] || 0,
    pct:
      !kr && tot[r.f.properties.id]
        ? (100 * (lit[r.f.properties.id] || 0)) / tot[r.f.properties.id]
        : null,
  });
  const by = (a, b2) => b2.t0 - a.t0;
  const cl = G2.c
      .filter((r) => r.n > 0)
      .map((r) => mk(r, false))
      .sort(by),
    un = new Set(
      "AFG ALB DZA AND AGO ATG ARG ARM AUS AUT AZE BHS BHR BGD BRB BLR BEL BLZ BEN BTN BOL BIH BWA BRA BRN BGR BFA BDI CPV KHM CMR CAN CAF TCD CHL CHN COL COM COG COD CRI CIV HRV CUB CYP CZE DNK DJI DMA DOM ECU EGY SLV GNQ ERI EST SWZ ETH FJI FIN FRA GAB GMB GEO DEU GHA GRC GRD GTM GIN GNB GUY HTI HND HUN ISL IND IDN IRN IRQ IRL ISR ITA JAM JPN JOR KAZ KEN KIR PRK KOR KWT KGZ LAO LVA LBN LSO LBR LBY LIE LTU LUX MDG MWI MYS MDV MLI MLT MHL MRT MUS MEX FSM MDA MCO MNG MNE MAR MOZ MMR NAM NRU NPL NLD NZL NIC NER NGA MKD NOR OMN PAK PLW PAN PNG PRY PER PHL POL PRT QAT ROU RUS RWA KNA LCA VCT WSM SMR STP SAU SEN SRB SYC SLE SGP SVK SVN SLB SOM ZAF SDS ESP LKA SDN SUR SWE CHE SYR TJK TZA THA TLS TGO TON TTO TUN TUR TKM TUV UGA UKR ARE GBR USA URY UZB VUT VEN VNM YEM ZMB ZWE VAT PSX".split(
        " ",
      ),
    );
  const w = cl.filter((x) => un.has(x.id)).length;
  return {
    c: cl,
    k: G2.sub
      .filter((r) => r.n > 0)
      .map((r) => mk(r, true))
      .sort(by),
    w: { n: w, total: un.size, o: cl.length - w, all: G2.c.length },
  };
}

export const MX_CQ_COV = new Map();

export const mxNoop = () => {};

export const mxCqCovQ = [];

export let mxCqCovRun = 0;

export function mxCqCovPump() {
  while (mxCqCovRun < 3 && mxCqCovQ.length) {
    const j = mxCqCovQ.shift();
    mxCqCovRun++;
    const q =
      `west=${j.lon - j.d}&south=${j.lat - j.d}&east=${j.lon + j.d}&north=${j.lat + j.d}&limit=1` +
      (mxSc !== "all" ? "&scope=" + encodeURIComponent(mxSc) : "");
    fetch("/api/map/photos?" + q, { credentials: "same-origin" })
      .then((r) => (r.ok ? r.json() : null))
      .then((o) =>
        j.res(
          o && o.items && o.items[0]
            ? { id: o.items[0].id, ver: o.items[0].ver }
            : null,
        ),
      )
      .catch(() => j.res(null))
      .finally(() => {
        mxCqCovRun--;
        mxCqCovPump();
      });
  }
}

export function mxCqCover(key, lat, lon, d) {
  const k = mxSc + "|" + key;
  if (!MX_CQ_COV.has(k))
    MX_CQ_COV.set(
      k,
      new Promise((res) => {
        mxCqCovQ.push({ lat, lon, d, res });
        mxCqCovPump();
      }),
    );
  return MX_CQ_COV.get(k);
}

export let gxCj = null;

export function gxCjLoad() {
  return (
    gxCj ||
    (gxCj = Promise.resolve().then(() => {
      if (mxCqGeo && mxCqGeo.c) {
        const m = new Map();
        for (const r of mxCqGeo.c)
          if (r.f && r.f.properties) m.set(r.f.properties.id, r.f.geometry);
        return m;
      }
      return fetch("/maps/countries.json", { credentials: "same-origin" })
        .then((r) => (r.ok ? r.json() : null))
        .catch(() => null)
        .then((j) => {
          const m = new Map();
          if (j && j.features)
            for (const f of j.features) m.set(f.properties.id, f.geometry);
          return m;
        });
    }))
  );
}

export function gxShapeOf(g) {
  const polys = g.type === "Polygon" ? [g.coordinates] : g.coordinates || [],
    ar = (r) => {
      let s = 0;
      for (let i = 0, n = r.length - 1; i < n; i++)
        s += r[i][0] * r[i + 1][1] - r[i + 1][0] * r[i][1];
      return Math.abs(s) / 2;
    },
    info = polys
      .map((p) => {
        const r = p[0];
        let sx = 0,
          sy = 0;
        for (const q of r) {
          sx += q[0];
          sy += q[1];
        }
        return { p, a: ar(r), cx: sx / r.length, cy: sy / r.length };
      })
      .sort((x, y) => y.a - x.a);
  if (!info.length) return null;
  const m = info[0],
    keep = info.filter(
      (q) =>
        q === m ||
        (q.a >= m.a * 0.003 &&
          Math.abs(q.cx - m.cx) < 65 &&
          Math.abs(q.cy - m.cy) < 40),
    ),
    k = Math.cos((m.cy * Math.PI) / 180) || 1;
  let x0 = 1e9,
    x1 = -1e9,
    y0 = 1e9,
    y1 = -1e9,
    d = "";
  for (const q of keep)
    for (const r of q.p) {
      r.forEach((c, i) => {
        const x = c[0] * k,
          y = -c[1];
        if (x < x0) x0 = x;
        if (x > x1) x1 = x;
        if (y < y0) y0 = y;
        if (y > y1) y1 = y;
        d += (i ? "L" : "M") + x.toFixed(3) + " " + y.toFixed(3);
      });
      d += "Z";
    }
  const w = x1 - x0,
    hh = y1 - y0,
    pd = Math.max(w, hh) * 0.03;
  return {
    d,
    vb: `${x0 - pd} ${y0 - pd} ${w + 2 * pd} ${hh + 2 * pd}`,
    x: x0 - pd,
    y: y0 - pd,
    w: w + 2 * pd,
    h: hh + 2 * pd,
  };
}

export const gxCjShapeCache = new Map();

export function gxFlagBox(s) {
  const fa = 4 / 3,
    ba = s.w / s.h,
    k = Math.min(2, Math.max(0.5, Math.sqrt(ba / fa))),
    t = fa * k;
  let iw, ih;
  if (ba > t) {
    iw = s.w;
    ih = s.w / t;
  } else {
    ih = s.h;
    iw = s.h * t;
  }
  return {
    x: s.x + (s.w - iw) / 2,
    y: s.y + (s.h - ih) / 2,
    width: iw,
    height: ih,
  };
}

export async function mxCqPacks(G2, isos) {
  G2.p = G2.p || {};
  await Promise.all(
    isos.map((iso) =>
      fetch("/api/geo/pack/" + iso, { credentials: "same-origin" })
        .then((r) => (r.ok ? r.json() : null))
        .then((fc2) => {
          if (fc2 && fc2.features) G2.p[iso] = mxCqPrep(fc2);
        })
        .catch((e) => noted("지도 나라 조각", e)),
    ),
  );
}

export function mxCqFc(list) {
  return {
    type: "FeatureCollection",
    features: list
      .filter((r) => r.n > 0)
      .map((r) => ({
        type: "Feature",
        properties: {
          id: r.f.properties.id,
          name: r.f.properties.n,
          n: r.n,
          iso: r.iso || r.f.properties.id,
        },
        geometry: r.f.geometry,
      })),
  };
}

export const MX_CQ_LAYERS = [
  "mx-cq-ka-l",
  "mx-cq-c-f",
  "mx-cq-c-l",
  "mx-cq-k-f",
  "mx-cq-k-l",
  "mx-cq-hc-f",
  "mx-cq-hc-l",
  "mx-cq-hk-f",
  "mx-cq-hk-l",
];

// 화면에서 쓰는 세로 위치 기준을 바꿀 때
export function setMxCqYf(v) {
  mxCqYf = v;
}

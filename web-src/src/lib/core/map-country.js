import { gxGeoD, gxKm, gxLoadGeo } from "./geo.js";

export function mxCellsGeo(cells) {
  const f = new Array(cells.length);
  for (let i = 0; i < cells.length; i++) {
    const c = cells[i];
    f[i] = {
      type: "Feature",
      properties: { n: c[2] },
      geometry: { type: "Point", coordinates: [c[1], c[0]] },
    };
  }
  return { type: "FeatureCollection", features: f };
}

export let mxCqGeo = null;

export function mxCqPrep(fc2) {
  return fc2.features.map((f) => {
    const polys =
      f.geometry.type === "Polygon"
        ? [f.geometry.coordinates]
        : f.geometry.coordinates;
    let w = 180,
      e = -180,
      s = 90,
      n = -90;
    for (const p of polys)
      for (const q of p[0]) {
        if (q[0] < w) w = q[0];
        if (q[0] > e) e = q[0];
        if (q[1] < s) s = q[1];
        if (q[1] > n) n = q[1];
      }
    return { f, polys, bb: [w, s, e, n], n: 0 };
  });
}

export function mxCqRing(r, x, y) {
  let c = false;
  for (let i = 0, j = r.length - 1; i < r.length; j = i++) {
    const a = r[i],
      b2 = r[j];
    if (
      a[1] > y !== b2[1] > y &&
      x < ((b2[0] - a[0]) * (y - a[1])) / (b2[1] - a[1]) + a[0]
    )
      c = !c;
  }
  return c;
}

export function mxCqIn(r, x, y) {
  if (x < r.bb[0] || x > r.bb[2] || y < r.bb[1] || y > r.bb[3]) return false;
  for (const p of r.polys) {
    if (!mxCqRing(p[0], x, y)) continue;
    let hole = false;
    for (let i = 1; i < p.length; i++)
      if (mxCqRing(p[i], x, y)) {
        hole = true;
        break;
      }
    if (!hole) return true;
  }
  return false;
}

export let mxIso3of2 = null;

export function mxCqPlaceIso(lat, lon) {
  const g = typeof gxGeoD !== "undefined" ? gxGeoD : null;
  if (!g) return null;
  const { d, bk } = g;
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
  if (!wb || wd > 700) return null;
  if (!mxIso3of2) {
    mxFlag("KOR");
    mxIso3of2 = {};
    for (const k of Object.keys(mxIso2)) mxIso3of2[mxIso2[k]] = k;
  }
  return mxIso3of2[wb[3]] || null;
}

export function mxCqGeoReady() {
  if (typeof gxGeoD !== "undefined" && gxGeoD) return Promise.resolve();
  return new Promise((res) => {
    const t = setTimeout(res, 4e3);
    try {
      gxLoadGeo(() => {
        clearTimeout(t);
        res();
      });
    } catch {
      clearTimeout(t);
      res();
    }
  });
}

export async function mxCqLoad() {
  if (mxCqGeo) return mxCqGeo;
  await mxCqGeoReady();
  const [c, k] = await Promise.all(
    ["/maps/countries.json", "/maps/kr-sigungu.json"].map((u) =>
      fetch(u).then((r) => {
        if (!r.ok) throw new Error("geo");
        return r.json();
      }),
    ),
  );
  return (mxCqGeo = { c: mxCqPrep(c), k: mxCqPrep(k) });
}

export function mxCqNear(arr, x, y, maxd) {
  const k = Math.cos((y * Math.PI) / 180) || 1,
    m2 = maxd * maxd;
  let best = null,
    bd2 = m2;
  for (const r of arr) {
    if (
      x < r.bb[0] - maxd / k ||
      x > r.bb[2] + maxd / k ||
      y < r.bb[1] - maxd ||
      y > r.bb[3] + maxd
    )
      continue;
    for (const p of r.polys)
      for (const q of p[0]) {
        const dx = (q[0] - x) * k,
          dy = q[1] - y,
          d = dx * dx + dy * dy;
        if (d < bd2) {
          bd2 = d;
          best = r;
        }
      }
  }
  return best;
}

// 0.88.12 (앱 0.21.23 Geo.place 와 같게): 한 점이 어느 나라인지 (mxCqCount 와 같은 판정, 셈은 건드리지 않는다). G2.c 의 번호, 없으면 -1
export function mxCqHit(G2, y, x) {
  if (!G2.ix) {
    G2.ix = new Map();
    G2.c.forEach((r, k) => G2.ix.set(r.f.properties.id, k));
  }
  const pi = mxCqPlaceIso(y, x),
    pk = pi && G2.ix.has(pi) ? G2.ix.get(pi) : -1;
  let pg = -1;
  for (let k = 0; k < G2.c.length; k++)
    if (mxCqIn(G2.c[k], x, y)) {
      pg = k;
      break;
    }
  let hit = pg;
  if (pk >= 0 && (pg < 0 || pg === pk || mxCqNear([G2.c[pk]], x, y, 0.3))) hit = pk;
  if (hit < 0) {
    const r = mxCqNear(G2.c, x, y, 0.3);
    if (r) hit = G2.c.indexOf(r);
  }
  return hit;
}

export function mxCqCount(G2, cells, done) {
  for (const r of G2.c) {
    r.n = 0;
    r.t0 = 0;
    r.bn = 0;
    r.cl = [];
    r.ym = 0;
    r.yn = {};
    r.ynb = 0;
  }
  G2.cc = new Int16Array(cells.length).fill(-1);
  let i = 0,
    lc2 = -1;
  const step = () => {
    const t0 = performance.now();
    while (i < cells.length && performance.now() - t0 < 8) {
      const c = cells[i],
        y = c[0],
        x = c[1];
      if (!G2.ix) {
        G2.ix = new Map();
        G2.c.forEach((r, k) => G2.ix.set(r.f.properties.id, k));
      }
      const pi = mxCqPlaceIso(y, x),
        pk = pi && G2.ix.has(pi) ? G2.ix.get(pi) : -1;
      let pg = lc2 >= 0 && mxCqIn(G2.c[lc2], x, y) ? lc2 : -1;
      if (pg < 0) {
        for (let k = 0; k < G2.c.length; k++)
          if (mxCqIn(G2.c[k], x, y)) {
            pg = k;
            break;
          }
      }
      let hit = pg;
      if (pk >= 0 && (pg < 0 || pg === pk || mxCqNear([G2.c[pk]], x, y, 0.3)))
        hit = pk;
      if (hit < 0) {
        const r = mxCqNear(G2.c, x, y, 0.3);
        if (r) hit = G2.c.indexOf(r);
      }
      if (hit >= 0) {
        lc2 = hit;
        G2.cc[i] = hit;
        mxCqAdd(G2.c[hit], c);
      }
      i++;
    }
    if (i < cells.length) setTimeout(step, 0);
    else done();
  };
  step();
}

export function mxCqSubCount(G2, cells, done) {
  G2.sub = [];
  const byIso = { KOR: G2.k };
  for (const [iso, arr] of Object.entries(G2.p || {})) byIso[iso] = arr;
  for (const [iso, arr] of Object.entries(byIso))
    for (const r of arr) {
      r.n = 0;
      r.t0 = 0;
      r.bn = 0;
      r.cl = [];
      r.ym = 0;
      r.yn = {};
      r.ynb = 0;
      r.iso = iso;
      G2.sub.push(r);
    }
  let i = 0,
    last = null;
  const step = () => {
    const t0 = performance.now();
    while (i < cells.length && performance.now() - t0 < 8) {
      const ci = G2.cc[i],
        c = cells[i];
      i++;
      if (ci < 0) continue;
      const arr = byIso[G2.c[ci].f.properties.id];
      if (!arr) continue;
      let hit = last && mxCqIn(last, c[1], c[0]) ? last : null;
      if (!hit) {
        for (const r of arr)
          if (mxCqIn(r, c[1], c[0])) {
            hit = r;
            break;
          }
      }
      if (!hit) hit = mxCqNear(arr, c[1], c[0], 0.04);
      if (hit) {
        last = hit;
        mxCqAdd(hit, c);
      }
    }
    if (i < cells.length) setTimeout(step, 0);
    else done();
  };
  step();
}

export function mxCqAdd(r, c) {
  r.n += c[2];
  r.ym = r.ym | 0 | (c[4] | 0);
  {
    const yn = r.yn || (r.yn = {}),
      yb = c[4] | 0;
    if (c[5]) {
      for (let j = 0; j + 1 < c[5].length; j += 2)
        yn[c[5][j]] = (yn[c[5][j]] || 0) + c[5][j + 1];
    } else if (yb) {
      if (yb & (yb - 1)) r.ynb = 1;
      else {
        const yi = 31 - Math.clz32(yb);
        yn[yi] = (yn[yi] || 0) + c[2];
      }
    }
  }
  (r.cl || (r.cl = [])).push(c);
  if (c[3] && (!r.t0 || c[3] < r.t0)) r.t0 = c[3];
  if (c[2] > r.bn) {
    r.bn = c[2];
    r.bc = [c[0], c[1]];
  }
}

export const MX_ISO2 =
  "ZWE:ZW,ZMB:ZM,YEM:YE,VNM:VN,VEN:VE,VAT:VA,VUT:VU,UZB:UZ,URY:UY,FSM:FM,MHL:MH,MNP:MP,VIR:VI,GUM:GU,ASM:AS,PRI:PR,USA:US,SGS:GS,IOT:IO,SHN:SH,PCN:PN,AIA:AI,FLK:FK,CYM:KY,BMU:BM,VGB:VG,TCA:TC,MSR:MS,JEY:JE,GGY:GG,IMN:IM,GBR:GB,ARE:AE,UKR:UA,UGA:UG,TKM:TM,TUR:TR,TUN:TN,TTO:TT,TON:TO,TGO:TG,TLS:TL,THA:TH,TZA:TZ,TJK:TJ,TWN:TW,SYR:SY,CHE:CH,SWE:SE,SWZ:SZ,SUR:SR,SDN:SD,LKA:LK,ESP:ES,KOR:KR,ZAF:ZA,SOM:SO,SLB:SB,SVK:SK,SVN:SI,SGP:SG,SLE:SL,SYC:SC,SRB:RS,SEN:SN,SAU:SA,STP:ST,SMR:SM,WSM:WS,VCT:VC,LCA:LC,KNA:KN,RWA:RW,RUS:RU,ROU:RO,QAT:QA,PRT:PT,POL:PL,PHL:PH,PER:PE,PRY:PY,PNG:PG,PAN:PA,PLW:PW,PAK:PK,OMN:OM,NOR:NO,PRK:KP,NGA:NG,NER:NE,NIC:NI,NZL:NZ,NIU:NU,COK:CK,NLD:NL,ABW:AW,CUW:CW,NPL:NP,NRU:NR,NAM:NA,MOZ:MZ,MAR:MA,MNE:ME,MNG:MN,MDA:MD,MCO:MC,MEX:MX,MUS:MU,MRT:MR,MLT:MT,MLI:ML,MDV:MV,MYS:MY,MWI:MW,MDG:MG,MKD:MK,LUX:LU,LTU:LT,LIE:LI,LBY:LY,LBR:LR,LSO:LS,LBN:LB,LVA:LV,LAO:LA,KGZ:KG,KWT:KW,KIR:KI,KEN:KE,KAZ:KZ,JOR:JO,JPN:JP,JAM:JM,ITA:IT,ISR:IL,IRL:IE,IRQ:IQ,IRN:IR,IDN:ID,IND:IN,ISL:IS,HUN:HU,HND:HN,HTI:HT,GUY:GY,GNB:GW,GIN:GN,GTM:GT,GRD:GD,GRC:GR,GHA:GH,DEU:DE,GEO:GE,GMB:GM,GAB:GA,FRA:FR,SPM:PM,WLF:WF,MAF:MF,BLM:BL,PYF:PF,NCL:NC,ATF:TF,FIN:FI,FJI:FJ,ETH:ET,EST:EE,ERI:ER,GNQ:GQ,SLV:SV,EGY:EG,ECU:EC,DOM:DO,DMA:DM,DJI:DJ,GRL:GL,FRO:FO,DNK:DK,CZE:CZ,CYP:CY,CUB:CU,HRV:HR,CIV:CI,CRI:CR,COD:CD,COG:CG,COM:KM,COL:CO,CHN:CN,MAC:MO,HKG:HK,CHL:CL,TCD:TD,CAF:CF,CPV:CV,CAN:CA,CMR:CM,KHM:KH,MMR:MM,BDI:BI,BFA:BF,BGR:BG,BRN:BN,BRA:BR,BWA:BW,BIH:BA,BOL:BO,BTN:BT,BEN:BJ,BLZ:BZ,BEL:BE,BLR:BY,BRB:BB,BGD:BD,BHR:BH,BHS:BS,AZE:AZ,AUT:AT,AUS:AU,HMD:HM,NFK:NF,ARM:AM,ARG:AR,ATG:AG,AGO:AO,AND:AD,DZA:DZ,ALB:AL,AFG:AF,ATA:AQ,SXM:SX,TUV:TV,SDS:SS,SAH:EH,KOS:XK,PSX:PS,ALD:AX,CYN:CY";

export let mxIso2 = null;

export function mxFlag(id) {
  if (!mxIso2) {
    mxIso2 = {};
    for (const p of MX_ISO2.split(",")) {
      const a = p.split(":");
      mxIso2[a[0]] = a[1];
    }
  }
  const c = mxIso2[id];
  return c
    ? String.fromCodePoint(
        127462 + c.charCodeAt(0) - 65,
        127462 + c.charCodeAt(1) - 65,
      )
    : "\u{1F310}";
}

export let mxEnN = null;

export function mxFlagUrl(id) {
  mxFlag(id);
  const c = mxIso2[id];
  return c ? "/maps/flags/" + c.toLowerCase() + ".svg" : null;
}

export function mxEn(id, fb) {
  if (!mxIso2) mxFlag(id);
  const c = mxIso2[id];
  try {
    if (!mxEnN) mxEnN = new Intl.DisplayNames(["en"], { type: "region" });
    return (c && mxEnN.of(c)) || fb;
  } catch {
    return fb;
  }
}

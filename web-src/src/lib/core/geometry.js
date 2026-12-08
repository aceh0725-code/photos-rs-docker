import { sh } from "./shared.js";
import { aspectOf, groupLabel, dateGrain } from "./media.js";
import { gxRc, gxT } from "./nav.js";
import { gxBig } from "./idle.js";
import { GRID_GAP, SECTION_HEADER_H } from "./grid.js";

export function layoutRows(i, u) {
  const {
      columns: l,
      width: a,
      gap: gxf0,
      timeZone: d,
      headerHeight: m,
      nobig: gxNb,
    } = u,
    gxdp = Math.max(1, window.devicePixelRatio || 1),
    f = Math.round(gxf0 * gxdp) / gxdp,
    p = dateGrain(l),
    g = Math.max(1, (a - f * (l - 1)) / l),
    k = [];
  let C = 0;
  for (; C < i.length; ) {
    const _ = i[C],
      P = u.flat ? "f" : gxRc(_, d, p);
    let F = C + 1;
    for (; F < i.length && (u.flat ? "f" : gxRc(i[F], d, p)) === P; ) F++;
    const N = u.flat ? "" : groupLabel(P, p);
    u.flat ||
      k.push({
        kind: "header",
        key: `h:${P}`,
        height: m,
        label: N,
        k: P,
        title: gxT(P, p, d, N)[0],
        sub: gxT(P, p, d, N)[1],
        count: F - C,
      });
    for (let T = C, gxSince = 9; T < F; ) {
      let gxSh = null;
      if (!gxNb && (l === 4 || l === 5) && gxSince >= 2) {
        const hs = gxBig(i[T].id),
          a0 = i[T].width && i[T].height ? i[T].width / i[T].height : 1;
        if (hs < 40) {
          gxSh =
            a0 >= 1.45
              ? [3, 2]
              : a0 <= 0.75
                ? [2, 3]
                : l === 5 && hs % 3 === 0
                  ? [3, 3]
                  : [2, 2];
          gxSh[0] >= l && (gxSh[0] = l - 1);
          F - T < 1 + (l - gxSh[0]) * gxSh[1] && (gxSh = null);
        }
      }
      if (gxSh) {
        const [bw, bh2] = gxSh,
          dp3 = Math.max(1, window.devicePixelRatio || 1),
          sn2 = (v) => Math.round(v * dp3) / dp3,
          h1 = Math.floor(g * dp3) / dp3,
          right = gxBig(i[T].id) % 2 === 1,
          c0 = right ? l - bw : 0,
          K2 = [];
        let n = 0;
        for (let r = 0; r < bh2; r++)
          for (let c = 0; c < l; c++) {
            if (c >= c0 && c < c0 + bw) {
              if (r === 0 && c === c0) {
                const L2 = sn2(c0 * (g + f)),
                  R2 = sn2(c0 * (g + f) + bw * g + (bw - 1) * f);
                K2.push({
                  item: i[T + n],
                  index: T + n,
                  left: L2,
                  width: R2 - L2,
                  top: 0,
                  height: sn2(bh2 * h1 + (bh2 - 1) * f),
                  big: bw * bh2,
                });
                n++;
              }
              continue;
            }
            const L = sn2(c * (g + f)),
              R = sn2(c * (g + f) + g);
            K2.push({
              item: i[T + n],
              index: T + n,
              left: L,
              width: R - L,
              top: r * (h1 + f),
              height: h1,
            });
            n++;
          }
        k.push({
          kind: "items",
          key: `r:${P}:${T}`,
          height: bh2 * h1 + bh2 * f,
          label: N,
          cells: K2,
        });
        T += n;
        gxSince = 0;
        continue;
      }
      gxSince++;
      const A = i.slice(T, Math.min(T + l, F)),
        K = [];
      let j;
      const dp2 = Math.max(1, window.devicePixelRatio || 1),
        sn = (v) => Math.round(v * dp2) / dp2;
      if (l === 3) {
        const U = A.reduce((te, ne) => te + aspectOf(ne), 0),
          q = (a - f * (A.length - 1)) / U,
          qq = A.length === l ? q : Math.min(g, q);
        j = Math.floor(qq * dp2) / dp2;
        let $ = 0;
        A.forEach((te, ne) => {
          const w2 = aspectOf(te) * qq,
            L = sn($),
            R = sn($ + w2);
          K.push({ item: te, index: T + ne, left: L, width: R - L, height: j }),
            ($ += w2 + f);
        });
      } else {
        (j = Math.floor(g * dp2) / dp2),
          A.forEach((q, $) => {
            const L = sn($ * (g + f)),
              R = sn($ * (g + f) + g);
            K.push({ item: q, index: T + $, left: L, width: R - L, height: j });
          });
      }
      k.push({
        kind: "items",
        key: `r:${P}:${T}`,
        height: j + f,
        label: N,
        cells: K,
      }),
        (T += l);
    }
    C = F;
  }
  return { rows: k, cellWidth: g };
}

export function thumbSizeFor(i, u) {
  const p = i * u;
  // 320 은 없다: 그 크기는 480 을 받아 줄여 보인다 (0.55.5)
  // 0.58.0: 160 도 없앴다. 핀치로 열 수가 바뀔 때 크기 구간이 달라지면 모든 칸이 새 주소의 그림을 처음부터 받아 번쩍였다.
  // 480 하나로 줄여 보이고, 한 줄에 한두 장일 때만 1080
  return p <= 800 ? 480 : 1080;
}

export const THUMB_MAX_TRIES = 120,
  THUMB_RETRY_STEP_MS = 400,
  THUMB_RETRY_MAX_MS = 2e3;

export function clockText(i) {
  const u = Math.round(i);
  return `${Math.floor(u / 60)}:${String(u % 60).padStart(2, "0")}`;
}

export const GX_FIXR = {
    near: "가까운 시각의 위치",
    stay: "머문 곳",
    interp: "이동 중 보간",
    other: "다른 기기",
    gps_swap: "위도·경도 뒤바뀜",
    gps_sign: "남북·동서 부호 오류",
    gps_null: "(0,0) 위치",
    gps_outlier: "동떨어진 위치",
    tz_fix: "시간대 오류",
    t_name: "파일 이름의 시각",
    t_seq: "앞뒤 번호 사진의 시각",
    t_mtime: "파일 수정 시각",
  },
  GX_FIXK = [
    ["fix", "틀린 위치(뒤바뀜·(0,0)·동떨어진 GPS)"],
    ["tz", "시간대 오류(촬영 시각이 몇 시간 어긋남)"],
    ["time", "촬영 시각이 비어 있는 사진"],
    ["fill", "위치(GPS)가 없는 사진"],
  ],
  GX_FIXKN = {
    fix: "틀린 위치",
    tz: "시간대",
    time: "촬영 시각",
    fill: "위치 채우기",
  };

export function gxGeOn() {
  try {
    return !!(sh.GxGE && sh.GxGE.layoutFor);
  } catch {
    return !!sh.GxGE;
  }
}

export function gxGeLay(T, n, w, tz, sc2) {
  if (!gxGeOn()) return null;
  try {
    return sh.GxGE.layoutFor({
      items: T,
      columns: n,
      width: w,
      gap: GRID_GAP,
      dpr: Math.max(1, window.devicePixelRatio || 1),
      groupBy: dateGrain(n),
      tz,
      filterKey: sc2 || "all",
      headerHeight: SECTION_HEADER_H,
      groupKey: (x, g) => gxRc(x, tz, g),
      header: (k, g, c) => {
        const N = groupLabel(k, g),
          tt = gxT(k, g, tz, N);
        return { label: N, k, title: tt[0], sub: tt[1], count: c };
      },
    });
  } catch (e) {
    console.warn("grid engine", e);
    sh.gxGeErr = String((e && e.message) || e);
    return null;
  }
}

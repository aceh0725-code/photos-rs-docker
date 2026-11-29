import { sh } from "./shared.js";
import { groupKey } from "./media.js";

export function gxCloseViewers(done) {
  const n = sh.gxVs ? sh.gxVs.size : 0;
  if (!n) return false;
  let tries = 0;
  const step = () => {
    if (!(sh.gxVs && sh.gxVs.size) || tries++ > 5) return done();
    [...sh.gxVs].forEach((x) => x());
    setTimeout(step, 140);
  };
  step();
  return true;
}

export const gxTabs = [
  {
    label: "타임라인",
    on: true,
    d: "M6 3h12a3 3 0 0 1 3 3v12a3 3 0 0 1-3 3H6a3 3 0 0 1-3-3V6a3 3 0 0 1 3-3z M9 7.5a1.5 1.5 0 1 0 0 3 1.5 1.5 0 1 0 0-3z M21 15l-5-5L5 21",
  },
  {
    label: "발견",
    d: "M12 3a9 9 0 1 0 0 18 9 9 0 1 0 0-18z M15.8 8.2l-2 5.6-5.6 2 2-5.6 5.6-2z",
  },
  {
    label: "폴더",
    d: "M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z",
  },
  {
    label: "지도",
    d: "M12 21s-7-6.2-7-11a7 7 0 0 1 14 0c0 4.8-7 11-7 11z M12 7.5a2.5 2.5 0 1 0 0 5 2.5 2.5 0 1 0 0-5z",
  },
  {
    label: "앨범",
    d: "M8 3h11a2 2 0 0 1 2 2v11a2 2 0 0 1-2 2H8a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2z M3 7v12a2 2 0 0 0 2 2h12 M12 3v6l2-1.5L16 9V3",
  },
];

export function gxT(P, p, d, N) {
  if (p !== "day") return [N, null];
  const t = groupKey(new Date().toISOString(), d, p),
    y = groupKey(new Date(Date.now() - 864e5).toISOString(), d, p);
  if (P === t) return ["오늘", N];
  if (P === y) return ["어제", N];
  return [N, null];
}

export function gxRc(x, d, p) {
  let c = x.__k;
  if (!c || c.d !== d) {
    c = {
      d,
      day: groupKey(x.taken_at, d, "day"),
      month: groupKey(x.taken_at, d, "month"),
      year: groupKey(x.taken_at, d, "year"),
    };
    x.__k = c;
  }
  return c[p];
}

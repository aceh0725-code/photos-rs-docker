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

// 0.86.1 (사용자 결정 2026-12-07): 앱과 같은 탭 3개. 폴더·즐겨찾기·최근 추가는 앨범 탭 위 바로가기, 발견은 지도의 ⋮ 메뉴에서 연다.
export const gxTabs = [
  {
    label: "타임라인",
    on: true,
    d: "M6 3h12a3 3 0 0 1 3 3v12a3 3 0 0 1-3 3H6a3 3 0 0 1-3-3V6a3 3 0 0 1 3-3z M9 7.5a1.5 1.5 0 1 0 0 3 1.5 1.5 0 1 0 0-3z M21 15l-5-5L5 21",
  },
  {
    label: "앨범",
    d: "M8 3h11a2 2 0 0 1 2 2v11a2 2 0 0 1-2 2H8a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2z M3 7v12a2 2 0 0 0 2 2h12 M12 3v6l2-1.5L16 9V3",
  },
  {
    label: "지도",
    d: "M9 4 3 6.5v13.5l6-2.5 6 2.5 6-2.5V4l-6 2.5z M9 4v13.5 M15 6.5V20",
  },
];

export function gxT(P, p, d, N) {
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

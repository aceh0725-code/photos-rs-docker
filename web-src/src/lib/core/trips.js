// 해외여행 찾기 (0.88.12, 앱 0.21.23 TripPlan.kt 와 같게). 사진이 가장 많은 나라를 집으로 보고, 집이 아닌 나라의 사진이 더 많은 날들을
// 한 여행으로 묶는다. 집 밖 날 사이가 3일 이하여야 하고 그 사이에 집 나라의 날(집 밖이 아닌 사진 있는 날)이 끼면 끊는다.
// 집 밖 사진이 열 장 안 되는 것은 여행이 아니다. 카드에 적는 나라는 그 여행 집 밖 사진의 10% 미만인 나라를 빼되(0.88.12, 앱 0.21.24) 가장 많은 첫 나라는 둔다. 서버는 그대로: 날마다·칸마다 사진 수(/api/map/time-cells)와 나라 경계만 쓴다.
export const TRIP_MIN = 10;
export const TRIP_JOIN = 3;
const Y2000 = 10957; // 이보다 앞선 날짜는 잘못 찍힌 것으로 본다

/**
 * @param {{day:Int32Array,cell:Int32Array,cnt:Int32Array}} T time-cells 자료(날 번호는 UTC 날)
 * @param {(cell:number)=>string|null} iso 칸 번호 → 나라 id (바다 등은 null)
 * @param {number} today 오늘의 UTC 날 번호 + 1 (이보다 뒤는 뺀다)
 * @returns {{d0:number,d1:number,countries:string[],photos:number,days:number[]}[]} 최근 여행이 먼저. d1 은 마지막 날 + 1
 */
export function planTrips(T, iso, today) {
  const byDay = new Map(), total = new Map();
  for (let i = 0; i < T.day.length; i++) {
    const day = T.day[i];
    if (day < Y2000 || day > today) continue;
    const c = iso(T.cell[i]);
    if (!c) continue;
    let m = byDay.get(day);
    m || byDay.set(day, (m = new Map()));
    m.set(c, (m.get(c) || 0) + T.cnt[i]);
    total.set(c, (total.get(c) || 0) + T.cnt[i]);
  }
  let home = null, most = -1;
  for (const [k, v] of total) if (v > most) (most = v), (home = k);
  if (home == null) return [];
  const out = [];
  let cur = null, lastAway = 0, sawHome = false;
  for (const day of [...byDay.keys()].sort((a, b) => a - b)) {
    const m = byDay.get(day), here = m.get(home) || 0;
    let away = 0;
    for (const [k, v] of m) k !== home && (away += v);
    if (away <= here) { sawHome = true; continue; }
    let t = cur;
    if (!(t && !sawHome && day - lastAway <= TRIP_JOIN)) out.push((t = { d0: day, d1: day, n: 0, days: [], by: new Map() }));
    cur = t;
    t.d1 = day;
    t.days.push(day);
    for (const [k, v] of m) if (k !== home) (t.n += v), t.by.set(k, (t.by.get(k) || 0) + v);
    lastAway = day;
    sawHome = false;
  }
  return out
    .filter((t) => t.n >= TRIP_MIN)
    .sort((a, b) => b.d0 - a.d0)
    .map((t) => ({ d0: t.d0, d1: t.d1 + 1, countries: [...t.by].sort((a, b) => b[1] - a[1]).filter((e, i) => i === 0 || e[1] * 10 >= t.n).map((e) => e[0]), photos: t.n, days: t.days }));
}

const ymd = (day) => {
  const d = new Date(day * 864e5);
  return [d.getUTCFullYear(), d.getUTCMonth() + 1, d.getUTCDate()];
};
/** "2025.3.2 – 3.6" (한 해 안), "2025.12.30 – 2026.1.2" (해를 넘김), 하루면 "2025.3.2" */
export function tripDates(t) {
  const [y0, m0, d0] = ymd(t.d0), [y1, m1, d1] = ymd(t.d1 - 1), x = `${y0}.${m0}.${d0}`;
  return t.d0 === t.d1 - 1 ? x : y0 === y1 ? `${x} – ${m1}.${d1}` : `${x} – ${y1}.${m1}.${d1}`;
}
/** 많은 순 두 곳까지 " · " 로 잇고, 더 있으면 " 외 N곳" (names: 나라 id → 이름) */
export function tripPlace(t, names) {
  const n = (k) => (names && names[k]) || k;
  return t.countries.slice(0, 2).map(n).join(" · ") + (t.countries.length > 2 ? ` 외 ${t.countries.length - 2}곳` : "");
}
/** 칩 아래 줄 "3.2" */
export function tripDay(day) {
  const [, m, d] = ymd(day);
  return `${m}.${d}`;
}
/** 여행 전체 / 하루의 UTC 기간 (경로를 그릴 때 /api/map/photos 의 t_from·t_to) */
export function tripSpan(d0, d1) {
  return { f: new Date(d0 * 864e5).toISOString(), t: new Date(d1 * 864e5).toISOString() };
}

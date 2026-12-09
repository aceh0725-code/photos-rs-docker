// 해외여행 찾기 (0.88.12, 앱 0.21.23~0.21.26 TripPlan.kt 와 같게). 집 나라는 여행에서 뺀다(나라 안 여행은 나중에).
// - 하루의 나라: 그날 사진이 가장 많은 나라. 사진이 3장 미만인 날은 목록에서 뺀다(집도 여행도 아님, 잘못 찍힌 위치 한두 장이 여행이 되지 않게).
// - 집 나라는 하나로 못 박지 않고 하루마다: 그날 앞 90일의 하루의 나라 중 날 수가 가장 많은 나라(back), 뒤 90일의 것(fwd).
//   그날의 나라가 back 이나 fwd 와 같으면 집인 날, 둘 다와 다르면(back·fwd 중 하나라도 있을 때) 집 밖 날. 사진 수가 아니라 날 수로 센다.
//   (이사하면 새 나라의 첫 몇 달이 여행으로 안 잡히고, 사진을 많이 찍은 여행이 집을 바꾸지 않는다)
// - 집 밖 날들은 사이가 3일 이하이고 그 사이에 집인 날이 끼지 않으면 한 여행(3장 미만으로 빠진 날은 끊지 않는다). 여행 사진은 집 밖 날의
//   사진 중 그날의 back·fwd 나라가 아닌 것만 센다. 10장 미만, 또는 집 밖 날이 하루뿐인데 30장 미만이면 여행이 아니다.
// - 여행마다 "집 나라 집합"(그 여행의 집 밖 날마다 back·fwd 로 판정된 나라들의 합): 경로를 그릴 때 이 나라 안의 사진(출발 공항 등)은 뺀다(0.88.13, 앱 0.21.27).
// - 카드에 적는 나라는 그 여행 사진의 10% 이상인 나라(가장 많은 첫 나라는 항상).
// 서버는 그대로: 날마다·칸마다 사진 수(/api/map/time-cells)와 나라 경계만 쓴다.
export const TRIP_MIN = 10;
export const TRIP_MIN_ONE_DAY = 30;
export const TRIP_MIN_DAY = 3;
export const TRIP_JOIN = 3;
export const TRIP_HOME = 90;
const Y2000 = 10957; // 이보다 앞선 날짜는 잘못 찍힌 것으로 본다

/**
 * @param {{day:Int32Array,cell:Int32Array,cnt:Int32Array}} T time-cells 자료(날 번호는 UTC 날)
 * @param {(cell:number)=>string|null} iso 칸 번호 → 나라 id (바다 등은 null)
 * @param {number} today 오늘의 UTC 날 번호 + 1 (이보다 뒤는 뺀다)
 * @returns {{d0:number,d1:number,countries:string[],photos:number,days:number[],home:string[]}[]} 최근 여행이 먼저. d1 은 마지막 날 + 1
 */
export function planTrips(T, iso, today) {
  const byDay = new Map();
  for (let i = 0; i < T.day.length; i++) {
    const day = T.day[i];
    if (day < Y2000 || day > today) continue;
    const c = iso(T.cell[i]);
    if (!c) continue;
    let m = byDay.get(day);
    m || byDay.set(day, (m = new Map()));
    m.set(c, (m.get(c) || 0) + T.cnt[i]);
  }
  // 하루의 나라 (많은 쪽, 같으면 먼저 나온 나라)
  const days = [], domList = [];
  for (const day of [...byDay.keys()].sort((a, b) => a - b)) {
    let top = null, tn = 0;
    for (const [k, v] of byDay.get(day)) if (v > tn) (tn = v), (top = k);
    if (top != null && tn >= TRIP_MIN_DAY) (days.push(day), domList.push(top));
  }
  const n = days.length;
  if (!n) return [];
  const ids = [...new Set(domList)], idx = new Map(ids.map((k, i) => [k, i])), dom = domList.map((k) => idx.get(k));
  // 나라마다 앞에서부터 날 수의 누적
  const pre = ids.map(() => new Int32Array(n + 1));
  for (let c = 0; c < ids.length; c++) for (let i = 0; i < n; i++) pre[c][i + 1] = pre[c][i] + (dom[i] === c ? 1 : 0);
  const lower = (v) => {
    let lo = 0, hi = n;
    while (lo < hi) {
      const m = (lo + hi) >> 1;
      days[m] < v ? (lo = m + 1) : (hi = m);
    }
    return lo;
  };
  const top = (a, b) => { // [a, b) 안에서 날이 가장 많은 나라, 없으면 -1
    if (b <= a) return -1;
    let best = -1, bn = 0;
    for (let c = 0; c < ids.length; c++) {
      const k = pre[c][b] - pre[c][a];
      if (k > bn) (bn = k), (best = c);
    }
    return best;
  };
  const out = [];
  let cur = null, lastAway = 0;
  for (let i = 0; i < n; i++) {
    const d = days[i], back = top(lower(d - TRIP_HOME), i), fwd = top(i + 1, lower(d + TRIP_HOME + 1));
    const away = (back >= 0 || fwd >= 0) && dom[i] !== back && dom[i] !== fwd;
    if (!away) { cur = null; continue; }
    let t = cur;
    if (!(t && d - lastAway <= TRIP_JOIN)) out.push((t = { n: 0, days: [], by: new Map(), home: new Set() }));
    cur = t;
    t.days.push(d);
    lastAway = d;
    const ha = back >= 0 ? ids[back] : null, hb = fwd >= 0 ? ids[fwd] : null;
    ha && t.home.add(ha);
    hb && t.home.add(hb);
    for (const [k, v] of byDay.get(d)) if (k !== ha && k !== hb) (t.n += v), t.by.set(k, (t.by.get(k) || 0) + v);
  }
  return out
    .filter((t) => t.n >= TRIP_MIN && (t.days.length >= 2 || t.n >= TRIP_MIN_ONE_DAY))
    .sort((a, b) => b.days[0] - a.days[0])
    .map((t) => ({ d0: t.days[0], d1: t.days[t.days.length - 1] + 1, countries: [...t.by].sort((a, b) => b[1] - a[1]).filter((e, i) => i === 0 || e[1] * 10 >= t.n).map((e) => e[0]), photos: t.n, days: t.days, home: [...t.home] }));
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

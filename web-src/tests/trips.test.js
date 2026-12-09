import { describe, expect, it } from "vitest";
import { planTrips, tripDates, tripPlace, tripSpan } from "../src/lib/core/trips.js";

// 칸 0 = 한국, 1 = 일본, 2 = 대만 (칸 번호 → 나라)
const ISO = ["KOR", "JPN", "TWN"];
const iso = (c) => ISO[c] || null;
const D0 = 20150; // 2025-03-... 쯤의 UTC 날 번호
function T(rows) {
  return { day: Int32Array.from(rows.map((r) => r[0])), cell: Int32Array.from(rows.map((r) => r[1])), cnt: Int32Array.from(rows.map((r) => r[2])) };
}
const NOW = D0 + 400;

// 하루마다 (날 번호, 칸 번호, 사진 수) 를 만든다. 칸 0 = 한국, 1 = 일본
const kor = (from, to, n = 20) => { const r = []; for (let d = from; d <= to; d++) r.push([d, 0, n]); return r; };

describe("해외여행 찾기 (앱 TripPlan 과 같게)", () => {
  it("① 한국 위주 사진 + 일본 7일 → 일본 여행 하나, 집 밖 사진만 센다", () => {
    const t = planTrips(T([...kor(D0, D0 + 59), ...kor(D0 + 60, D0 + 66).map(([d]) => [d, 1, 8]), ...kor(D0 + 67, D0 + 120)]), iso, NOW);
    expect(t).toHaveLength(1);
    expect(t[0]).toMatchObject({ d0: D0 + 60, d1: D0 + 67, photos: 56, countries: ["JPN"] });
    expect(t[0].home).toEqual(["KOR"]); // 경로에서 뺄 집 나라
    expect(t[0].days).toHaveLength(7);
  });
  it("② 3년 한국 뒤 일본으로 이사(일본 날이 계속) → 이사 뒤 일본 날들은 여행이 아님", () => {
    const t = planTrips(T([...kor(D0 - 1100, D0 - 1), ...kor(D0, D0 + 300).map(([d]) => [d, 1, 12])]), iso, D0 + 600);
    expect(t).toEqual([]);
  });
  it("③ 일본 사진이 하루 2장뿐 → 여행 아님 (그 날은 목록에서도 빠진다)", () => {
    expect(planTrips(T([...kor(D0, D0 + 30), [D0 + 31, 1, 2], ...kor(D0 + 32, D0 + 60)]), iso, NOW)).toEqual([]);
  });
  it("④ 하루 일본 40장 → 여행 (하루뿐이면 30장 이상이어야)", () => {
    const t = planTrips(T([...kor(D0, D0 + 30), [D0 + 31, 1, 40], ...kor(D0 + 32, D0 + 60)]), iso, NOW);
    expect(t).toHaveLength(1);
    expect(t[0]).toMatchObject({ d0: D0 + 31, d1: D0 + 32, photos: 40, countries: ["JPN"] });
    expect(planTrips(T([...kor(D0, D0 + 30), [D0 + 31, 1, 29], ...kor(D0 + 32, D0 + 60)]), iso, NOW)).toEqual([]);
  });
  it("집 밖 날 사이가 3일 이하면 잇고(3장 미만으로 빠진 날은 끊지 않음), 집인 날이 끼면 끊는다", () => {
    const base = kor(D0, D0 + 60);
    const away = (d, n = 20) => [d + D0, 1, n];
    const a = planTrips(T([...base.filter((r) => ![D0 + 10, D0 + 11, D0 + 12, D0 + 13].includes(r[0])), away(10), away(13), [D0 + 11, 0, 2]]), iso, NOW);
    expect(a).toHaveLength(1);
    expect(a[0].days).toEqual([D0 + 10, D0 + 13]);
    const b = planTrips(T([...base.filter((r) => r[0] !== D0 + 10 && r[0] !== D0 + 14), away(10, 40), away(14, 40)]), iso, NOW);
    expect(b).toHaveLength(2);
    const c = planTrips(T([...base.filter((r) => r[0] !== D0 + 10 && r[0] !== D0 + 12), away(10, 40), away(12, 40)]), iso, NOW);
    expect(c).toHaveLength(2); // 사이(11일)가 집인 날
  });
  it("2000년 이전·내일 뒤 날짜는 뺀다", () => {
    expect(planTrips(T([[100, 1, 50], ...kor(D0, D0 + 40), [NOW + 5, 1, 50]]), iso, NOW)).toEqual([]);
  });
  it("한두 장짜리 이웃 나라는 카드의 나라 목록에 안 붙는다 (10% 미만, 첫 나라는 항상)", () => {
    const t = planTrips(T([...kor(D0, D0 + 30), [D0 + 31, 1, 30], [D0 + 31, 2, 4], [D0 + 32, 1, 20], ...kor(D0 + 33, D0 + 60)]), iso, NOW);
    expect(t[0].countries).toEqual(["JPN"]);
    expect(t[0].photos).toBe(54);
    const u = planTrips(T([...kor(D0, D0 + 30), [D0 + 31, 1, 30], [D0 + 31, 2, 8], [D0 + 32, 1, 20], ...kor(D0 + 33, D0 + 60)]), iso, NOW);
    expect(u[0].countries).toEqual(["JPN", "TWN"]);
  });
  it("글자: 기간, 나라(많은 순 둘 + 외 N곳), 하루짜리", () => {
    const t = { d0: 20150, d1: 20155, countries: ["JPN", "TWN", "THA"], photos: 40, days: [20150] };
    expect(tripDates(t)).toBe("2025.3.3 – 3.7");
    expect(tripPlace(t, { JPN: "일본", TWN: "대만", THA: "태국" })).toBe("일본 · 대만 외 1곳");
    expect(tripDates({ ...t, d1: 20151 })).toBe("2025.3.3");
    expect(tripDates({ ...t, d0: 20086, d1: 20155 })).toBe("2024.12.29 – 2025.3.7");
    expect(tripSpan(20150, 20151)).toEqual({ f: "2025-03-03T00:00:00.000Z", t: "2025-03-04T00:00:00.000Z" });
  });
});

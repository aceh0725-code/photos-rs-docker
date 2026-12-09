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

describe("해외여행 찾기 (앱 TripPlan 과 같게)", () => {
  it("집 밖 날을 한 여행으로 묶고 집 밖 사진만 센다", () => {
    const t = planTrips(T([[D0, 0, 100], [D0 + 1, 0, 50], [D0 + 2, 1, 8], [D0 + 2, 0, 1], [D0 + 3, 1, 6], [D0 + 4, 2, 4], [D0 + 5, 0, 70]]), iso, NOW);
    expect(t).toHaveLength(1);
    expect(t[0]).toMatchObject({ d0: D0 + 2, d1: D0 + 5, photos: 18, days: [D0 + 2, D0 + 3, D0 + 4], countries: ["JPN", "TWN"] });
  });
  it("그 사이에 집 나라 날이 끼면 끊는다", () => {
    const t = planTrips(T([[D0, 0, 500], [D0 + 1, 1, 20], [D0 + 2, 0, 5], [D0 + 3, 1, 30]]), iso, NOW);
    expect(t.map((x) => x.d0)).toEqual([D0 + 3, D0 + 1]); // 최근 여행이 먼저
  });
  it("집 밖 날 사이가 3일 넘으면 끊고, 3일 이하면 잇는다", () => {
    const a = planTrips(T([[D0, 0, 900], [D0 + 1, 1, 20], [D0 + 4, 1, 20]]), iso, NOW);
    expect(a).toHaveLength(1);
    const b = planTrips(T([[D0, 0, 900], [D0 + 1, 1, 20], [D0 + 5, 1, 20]]), iso, NOW);
    expect(b).toHaveLength(2);
  });
  it("집 밖 사진이 10장 미만이면 뺀다, 2000년 이전·내일 뒤 날짜도 뺀다", () => {
    expect(planTrips(T([[D0, 0, 900], [D0 + 1, 1, 9]]), iso, NOW)).toHaveLength(0);
    expect(planTrips(T([[100, 1, 50], [D0, 0, 900], [NOW + 5, 1, 50]]), iso, NOW)).toHaveLength(0);
  });
  it("한두 장짜리 이웃 나라는 카드의 나라 목록에 안 붙는다 (10% 미만, 첫 나라는 항상)", () => {
    const t = planTrips(T([[D0, 0, 900], [D0 + 1, 1, 30], [D0 + 1, 2, 2], [D0 + 2, 1, 20]]), iso, NOW);
    expect(t[0].countries).toEqual(["JPN"]);
    expect(t[0].photos).toBe(52);
    const u = planTrips(T([[D0, 0, 900], [D0 + 1, 1, 10], [D0 + 1, 2, 2]]), iso, NOW);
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

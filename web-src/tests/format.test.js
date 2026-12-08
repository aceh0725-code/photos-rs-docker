import { describe, expect, it } from "vitest";
import { groupKey, groupLabel, ymdParts, aspectOf } from "../src/lib/core/media.js";
import { gxScrubMonth } from "../src/lib/core/scrub.js";

// 날짜 묶기·표시 이름 (core.js 분해(FE-1) 때 이름이 바뀌면 import 만 고친다)
describe("날짜 묶기", () => {
  it("시간대에 맞춰 연/월/일 키를 만든다", () => {
    // 2026-01-01 00:30 UTC 는 서울에서는 1일 09:30, LA 에서는 전날
    const t = "2026-01-01T00:30:00Z";
    expect(groupKey(t, "Asia/Seoul", "day")).toBe("2026-01-01");
    expect(groupKey(t, "America/Los_Angeles", "day")).toBe("2025-12-31");
    expect(groupKey(t, "Asia/Seoul", "month")).toBe("2026-01");
    expect(groupKey(t, "America/Los_Angeles", "year")).toBe("2025");
  });

  it("자정 경계: 서울 23:59 와 00:00 은 다른 날", () => {
    expect(ymdParts("2026-03-01T14:59:59Z", "Asia/Seoul").d).toBe("01");
    expect(ymdParts("2026-03-01T15:00:00Z", "Asia/Seoul").d).toBe("02");
  });

  it("윤일과 연말", () => {
    expect(groupKey("2024-02-29T12:00:00Z", "UTC", "day")).toBe("2024-02-29");
    expect(groupKey("2025-12-31T23:59:59Z", "UTC", "month")).toBe("2025-12");
  });

  it("묶음 제목 표시", () => {
    expect(groupLabel("2026", "year")).toBe("2026년");
    expect(groupLabel("2026-03", "month")).toBe("2026년 3월");
    // 0.87.1 (앱과 같게): 날짜 줄은 "3월 5일 (목)", 올해가 아니면 앞에 연도
    expect(groupLabel("2020-03-05", "day")).toBe("2020년 3월 5일 (목)");
    const y = new Date().getFullYear();
    expect(groupLabel(`${y}-03-05`, "day")).toMatch(/^3월 5일 \([일월화수목금토]\)$/);
  });

  it("스크롤바 월 표시: 시간대 적용, 잘못된 입력은 빈 문자열", () => {
    expect(gxScrubMonth("2026-01-01T00:30:00Z", "America/Los_Angeles")).toBe("2025년 12월");
    expect(gxScrubMonth("2026-01-01T00:30:00Z", "Asia/Seoul")).toBe("2026년 1월");
    expect(gxScrubMonth("", "Asia/Seoul")).toBe("");
    expect(gxScrubMonth("not-a-date", "Asia/Seoul")).toBe("");
    expect(gxScrubMonth("2026-01-01T00:00:00Z", "No/Such_Zone")).toBe("");
  });

  it("사진 가로세로 비율은 0.5~2.5 로 제한한다", () => {
    expect(aspectOf({ width: 4000, height: 3000 })).toBeCloseTo(4 / 3);
    expect(aspectOf({ width: 10000, height: 1000 })).toBe(2.5);
    expect(aspectOf({ width: 1000, height: 10000 })).toBe(0.5);
    expect(aspectOf({ width: 0, height: 100 })).toBe(1);
    expect(aspectOf({})).toBe(1);
  });
});

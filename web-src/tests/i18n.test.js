import { describe, expect, it } from "vitest";
import dict from "../data/i18n-dict.json";
import { run } from "../src/lib/i18n/translate.js";
import { sh } from "../src/lib/core/shared.js";

// 번역 사전을 JSON 으로 나눈 뒤(FE-5)에도 예전 번역기와 같은 결과가 나오는지 본다.
describe("i18n 번역기", () => {
  it("사전이 비어 있지 않고 값은 [영, 중, 일] 세 개다", () => {
    expect(Object.keys(dict.D).length).toBeGreaterThan(800);
    for (const v of Object.values(dict.D)) expect(v).toHaveLength(3);
    for (const v of Object.values(dict.PH)) expect(v).toHaveLength(3);
  });
  it("영어: 사전·규칙·조각 번역, 모르는 글자는 그대로", () => {
    run(dict, "en", 0);
    const tr = sh.gxTr;
    expect(tr("내 사진")).toBe("My photos");
    expect(tr("12장")).toBe("12 photos");
    expect(tr("1장")).toBe("1 photo");
    expect(tr("2024년 3월")).toBe("March 2024");
    expect(tr("여행 폴더 이름")).toBe("여행 폴더 이름");
    expect(tr("hello")).toBe("hello");
  });
  it("여행 경로 글자 (앱 0.21.23 번역표와 같게)", () => {
    run(dict, "en", 0);
    expect(sh.gxTr("3일차")).toBe("Day 3");
    expect(sh.gxTr("사진 1,234장 · 5일")).toBe("1,234 photos · 5 days");
    expect(sh.gxTr("여행을 찾는 중이에요")).toBe("Looking for your trips");
    expect(sh.gxTr(" 여행 2일차 사진 14장")).toBe(" trip · Day 2 · 14 photos");
    expect(sh.gxTr("일본 여행 사진")).toBe("일본 trip photos");
    run(dict, "ja", 2);
    expect(sh.gxTr("3일차")).toBe("3日目");
    expect(sh.gxTr("일본 · 대만 외 2곳")).toBe("일본 · 대만ほか2か所");
    expect(sh.gxTr(" 여행 사진 1,234장")).toBe(" 旅行の写真1,234枚");
    expect(sh.gxTr("대만 여행 3일차 사진")).toBe("대만旅行3日目の写真");
    expect(sh.gxTr("아래에서 여행을 골라 보세요")).toBe("下から旅行を選んでください");
    run(dict, "zh", 1);
    expect(sh.gxTr("해외에서 머문 여행을 찾지 못했어요")).toBe("没有找到出国旅行");
  });
  it("화면에 붙은 글자를 바꾸되 폴더 이름은 건드리지 않는다", async () => {
    document.body.innerHTML = '<p>내 사진</p><span class="fx-name">내 사진</span>';
    run(dict, "ja", 2);
    expect(document.querySelector("p").textContent).toBe("マイ写真");
    expect(document.querySelector(".fx-name").textContent).toBe("내 사진");
  });
});

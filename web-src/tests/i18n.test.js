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
  it("화면에 붙은 글자를 바꾸되 폴더 이름은 건드리지 않는다", async () => {
    document.body.innerHTML = '<p>내 사진</p><span class="fx-name">내 사진</span>';
    run(dict, "ja", 2);
    expect(document.querySelector("p").textContent).toBe("マイ写真");
    expect(document.querySelector(".fx-name").textContent).toBe("내 사진");
  });
});

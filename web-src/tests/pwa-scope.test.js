// pwa.js 는 번들 밖의 옛 스크립트라 보기 범위 읽기를 따로 갖고 있다: 앱의 gxScope 와 같은 답을 내야 한다.
import { readFileSync } from "node:fs";
import { expect, test } from "vitest";
import { gxScope } from "../src/lib/core/session.js";

test("pwa.js __gxScope matches gxScope", () => {
  const line = readFileSync("public/pwa.js", "utf8").split("\n").find((l) => l.includes("window.__gxScope = function"));
  const win = {};
  new Function("window", line)(win);
  for (const noscope of [null, "1"])
    for (const v of [null, "all", "personal", "shared", "keys:photo", "keys:photo,library", "junk"]) {
      localStorage.clear();
      if (v) localStorage.setItem("gx.scope", v);
      if (noscope) localStorage.setItem("gx.noscope", noscope);
      expect(win.__gxScope()).toBe(gxScope());
    }
});

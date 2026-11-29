import { defineConfig } from "vitest/config";

// 화면 빌드용 플러그인(vite.config.js)은 쓰지 않고, 순수 함수와 API 래퍼만 jsdom 에서 시험한다.
export default defineConfig({
  define: { __APP_VERSION__: JSON.stringify("test") },
  test: { environment: "jsdom", include: ["tests/**/*.test.js"] },
});

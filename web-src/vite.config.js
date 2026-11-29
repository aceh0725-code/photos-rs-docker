import { defineConfig } from "vite";
import { svelte } from "@sveltejs/vite-plugin-svelte";
import { readFileSync } from "node:fs";

const version = readFileSync(new URL("../VERSION", import.meta.url), "utf8").trim();

// public/ 에는 스킨 CSS, 테마 초기화(th-p35, 그리기 전에 동기로 실행), 공유 페이지, 글꼴·지도 파일을 둔다. 앱 스크립트는 모두 src/ 에서 빌드한다.
export default defineConfig({
  plugins: [svelte()],
  define: { __APP_VERSION__: JSON.stringify(version) },
  build: { target: "es2020", sourcemap: false, reportCompressedSize: false, assetsDir: "assets" },
  server: { proxy: { "/api": "http://127.0.0.1:8080", "/healthz": "http://127.0.0.1:8080" } },
});

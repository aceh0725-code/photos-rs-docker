import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { apiFetch, HttpError, rememberSession } from "../src/lib/core/net.js";

// apiFetch = API 호출 래퍼: CSRF 헤더, 오류, 429 Retry-After, 204
describe("API 호출 래퍼", () => {
  let calls;
  const reply = (status, body, headers = {}) =>
    vi.fn(async (url, init) => {
      calls.push({ url, init });
      return new Response(body == null ? null : JSON.stringify(body), { status, headers });
    });

  beforeEach(() => {
    calls = [];
    rememberSession({ csrf: "tok-123" }); // 로그인 응답을 받은 상태
  });
  afterEach(() => vi.unstubAllGlobals());

  it("GET 에는 CSRF 헤더를 붙이지 않고 쿠키를 보낸다", async () => {
    vi.stubGlobal("fetch", reply(200, { ok: 1 }));
    await expect(apiFetch("/api/x")).resolves.toEqual({ ok: 1 });
    expect(calls[0].init.headers.get("X-CSRF-Token")).toBeNull();
    expect(calls[0].init.credentials).toBe("same-origin");
    expect(calls[0].init.method).toBe("GET");
  });

  it("바꾸는 요청에는 CSRF 헤더와 JSON 형식을 붙인다", async () => {
    vi.stubGlobal("fetch", reply(200, {}));
    for (const method of ["POST", "PUT", "PATCH", "DELETE"]) {
      await apiFetch("/api/x", { method, body: "{}" });
    }
    for (const c of calls) {
      expect(c.init.headers.get("X-CSRF-Token")).toBe("tok-123");
      expect(c.init.headers.get("content-type")).toBe("application/json");
    }
  });

  it("204 는 빈 값", async () => {
    vi.stubGlobal("fetch", reply(204, null));
    await expect(apiFetch("/api/x", { method: "DELETE" })).resolves.toBeUndefined();
  });

  it("401 은 HTTP 오류로 던진다", async () => {
    vi.stubGlobal("fetch", reply(401, { detail: "x" }));
    const e = await apiFetch("/api/x").catch((x) => x);
    expect(e).toBeInstanceOf(HttpError);
    expect(e.status).toBe(401);
    expect(e.retryAfter).toBeUndefined();
  });

  it("429 는 Retry-After 초를 담는다 (없거나 이상하면 비움)", async () => {
    vi.stubGlobal("fetch", reply(429, {}, { "retry-after": "37" }));
    expect((await apiFetch("/api/x").catch((x) => x)).retryAfter).toBe(37);
    vi.stubGlobal("fetch", reply(429, {}, { "retry-after": "soon" }));
    expect((await apiFetch("/api/x").catch((x) => x)).retryAfter).toBeUndefined();
    vi.stubGlobal("fetch", reply(429, {}));
    expect((await apiFetch("/api/x").catch((x) => x)).status).toBe(429);
  });

  it("서버 오류(500)도 던진다", async () => {
    vi.stubGlobal("fetch", reply(500, {}));
    expect((await apiFetch("/api/x").catch((x) => x)).status).toBe(500);
  });
});

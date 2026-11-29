// 타임라인 사진 목록을 한가할 때 끝까지 미리 받아 둔다 (썸네일이 아니라 목록만, lite=1: 흐린 자리표시 없이·썸네일 만들기 예약 없이).
// 멀리 뛰었을 때 그 자리의 사진 목록을 서버에 묻지 않고 바로 꺼내, 썸네일 요청이 곧바로 나가게 한다.
// 앱을 쓰는 동안 한 번만 받는다 (범위·사진 수가 바뀌면 다시). 사진을 넘기는 중이면 잠시 쉰다.
import { apiFetch } from "./core/net.js";
import { gxIdle } from "./core/idle.js";
import { markLite } from "./placeholders.js";

const PAGE = 500; // 서버 한도
let C = null; // { key, base, items, next, done }

export function tlIndexStart(key, base, cursor, sc) {
  if (C && C.key === key) return;
  const me = (C = { key, base, items: [], next: cursor, done: cursor == null });
  (async () => {
    while (C === me && !me.done) {
      const p = new URLSearchParams({ limit: String(PAGE), cursor: me.next, lite: "1" });
      sc && sc !== "all" && p.set("scope", sc);
      let r;
      try {
        r = await apiFetch("/api/timeline?" + p);
      } catch {
        return;
      }
      if (C !== me) return;
      markLite(r.items); // 자리표시 없이 받은 항목: 칸이 그려질 때 자리표시를 따로 받는다 (lib/placeholders.js)
      for (const it of r.items) me.items.push(it);
      me.next = r.next_cursor;
      me.done = r.next_cursor == null;
      // 다음 묶음은 화면 그림을 다 받고 스크롤이 멈춘 뒤에
      await new Promise((ok) => gxIdle(ok, 1000));
    }
  })();
}

export function tlIndexStop() {
  C = null;
}

// 전체 순서로 [a, b) 범위의 사진. 아직 없으면 null
export function tlIndexSlice(key, a, b) {
  if (!C || C.key !== key) return null;
  a = Math.max(a, C.base);
  const have = C.base + C.items.length;
  if (a >= have) return null;
  b = Math.min(b, have);
  // 받아 둔 끝까지 꺼냈으면, 이어 받을 자리(next)도 같이 준다: 섬이 거기서부터 서버에 바로 물을 수 있게.
  const tail = b === have;
  return { start: a, items: C.items.slice(a - C.base, b - C.base), end: tail && C.done, next: tail && !C.done ? C.next : null };
}

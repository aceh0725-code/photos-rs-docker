// 흐린 자리표시를 나중에 받기: 미리 받아 둔 가벼운 목록(tlindex, lite=1)에는 자리표시가 없어서,
// 멀리 뛴 자리의 칸이 썸네일이 올 때까지 빈칸으로 보였다. 그런 칸이 만들어지면 id 를 모아 한 번에 묻고
// (GET /api/timeline/placeholders, DB 만 읽음), 받은 것을 사진 항목에 넣고 아직 그림이 없는 칸에 깐다.
import { apiFetch } from "./core/net.js";

const lite = new WeakSet(); // 자리표시 없이 받은 항목
const asked = new Set(); // 이미 물은 id (없다고 답한 것도 다시 묻지 않는다)
const waiting = new Map(); // id -> Set(칸이 자리표시를 까는 함수)
let queue = [];
let flushing = false;
const CHUNK = 150; // 주소 길이 (id 37자 × 150)

/** tlindex 가 받은 항목에 표시한다 */
export function markLite(items) {
  for (const it of items) lite.add(it);
}

/**
 * 칸 하나가 자리표시를 기다린다. 받으면 put(dataUrl) 을 부른다. 돌려주는 함수는 칸이 사라지거나 그림이 다 보였을 때 부른다.
 * 자리표시가 이미 있거나 가벼운 목록에서 온 항목이 아니면 아무것도 하지 않는다.
 */
export function placeholderLater(item, put) {
  if (item.placeholder || !lite.has(item)) return () => {};
  const id = item.id;
  let s = waiting.get(id);
  if (!s) waiting.set(id, (s = new Set()));
  s.add(put);
  if (!asked.has(id)) {
    asked.add(id);
    asked.size > 20000 && asked.clear();
    queue.push(item);
    if (!flushing) {
      flushing = true;
      queueMicrotask(flush);
    }
  }
  return () => {
    s.delete(put);
    if (!s.size && waiting.get(id) === s) waiting.delete(id);
  };
}

function flush() {
  flushing = false;
  const q = queue;
  queue = [];
  for (let i = 0; i < q.length; i += CHUNK) ask(q.slice(i, i + CHUNK));
}

async function ask(items) {
  let r;
  try {
    r = await apiFetch("/api/timeline/placeholders?ids=" + items.map((it) => it.id).join(","));
  } catch {
    // 의도: 자리표시는 없어도 썸네일은 그대로 뜬다. 다음에 그 칸이 다시 만들어지면 또 묻게 둔다.
    for (const it of items) asked.delete(it.id);
    return;
  }
  const got = (r && r.items) || {};
  for (const it of items) {
    const u = got[it.id];
    if (!u) continue;
    it.placeholder = u;
    const s = waiting.get(it.id);
    if (s) for (const put of s) put(u);
  }
}

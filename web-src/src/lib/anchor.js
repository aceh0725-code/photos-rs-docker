import { sh } from "./core/shared.js";
// 사진 격자 스크롤 위치 지키기 (예전 덧붙임 grid-anchor.js 를 앱 안으로 옮긴 것).
// 화면 왼쪽 위에 보이는 사진을 기억해 두었다가, 위쪽 내용이 바뀌어 그 사진이 밀리면 스크롤을 그만큼 되돌린다.
// 예전과 같은 규칙이지만 비용을 줄였다:
//  - 스크롤 이벤트는 브라우저가 이미 한 프레임에 한 번으로 묶으므로 예전처럼 바로 잰다 (늦게 재면 사진 보기를 닫을 때 위치가 어긋난다).
//  - 새 칸이 생길 때마다 문서 전체 칸을 훑지 않고, 새로 붙은 것만 본다.
const states = new WeakMap(),
  scrollers = new WeakSet(),
  scheduled = new WeakSet();

function isScroller(p) {
  if (!p || p === document.body) return false;
  const s = getComputedStyle(p);
  return /(auto|scroll|overlay)/.test(s.overflowY) && p.scrollHeight > p.clientHeight + 4;
}
function scrollParent(n) {
  // 이미 아는 스크롤 영역 안이면 스타일을 읽지 않는다
  for (let p = n && n.parentElement; p && p !== document.body; p = p.parentElement) if (scrollers.has(p)) return p;
  for (let p = n && n.parentElement; p && p !== document.body; p = p.parentElement) if (isScroller(p)) return p;
  return document.scrollingElement || document.documentElement;
}
const isDoc = (sc) => sc === document.scrollingElement || sc === document.documentElement;
const rootOf = (sc) => (isDoc(sc) ? document : sc);
const rectOf = (sc) => (isDoc(sc) ? { top: 0, bottom: innerHeight, left: 0, right: innerWidth } : sc.getBoundingClientRect());

// 예전 방식: 보이는 칸 중 가장 위, 같은 줄이면 가장 왼쪽
function scanAll(sc, r) {
  const nodes = rootOf(sc).querySelectorAll("[data-gxid]");
  let best = null,
    br = null;
  for (let i = 0; i < nodes.length; i++) {
    const n = nodes[i],
      x = n.getBoundingClientRect();
    if (x.bottom <= r.top + 1 || x.top >= r.bottom || x.right <= r.left || x.left >= r.right) continue;
    if (!best || x.top < br.top - 0.5 || (Math.abs(x.top - br.top) < 0.5 && x.left < br.left)) {
      best = n;
      br = x;
    }
  }
  // 0.58.0: 스크롤 영역 자신의 위치를 뺀 값으로 기억한다. 지도 바텀시트처럼 영역 전체가 움직일 때(translate) 사진이 밀린 것으로 오해해 스크롤을 되돌리던 문제
  return best ? { id: best.getAttribute("data-gxid"), node: best, top: br.top - r.top, left: br.left } : null;
}
function anchor(sc) {
  const r = rectOf(sc);
  return scanAll(sc, r);
}
function remember(sc) {
  const a = anchor(sc);
  if (a) states.set(sc, { a, at: performance.now() });
}
function restore(sc) {
  if (scheduled.has(sc)) return;
  scheduled.add(sc);
  requestAnimationFrame(() => {
    scheduled.delete(sc);
    const st = states.get(sc);
    if (!st || performance.now() - st.at > 8000 || !st.a.node.isConnected) return;
    const n = st.a.node.getBoundingClientRect(),
      dy = n.top - rectOf(sc).top - st.a.top;
    if (Math.abs(dy) > 1.5 && Math.abs(dy) < Math.max(500, innerHeight * 0.9)) {
      sc.scrollTop = (sc.scrollTop || 0) + dy;
      // 위치 지키기로 옮긴 만큼을 적어 둔다: 머리글 숨김 판단이 이것을 사용자의 스크롤로 보지 않게 (0.55.6)
      sc.__gxAdj = (sc.__gxAdj || 0) + dy;
      sc.__gxAdjN = (sc.__gxAdjN || 0) + dy;
      requestAnimationFrame(() => remember(sc));
    } else remember(sc);
  });
}
function observe(sc) {
  if (!sc || scrollers.has(sc)) return;
  scrollers.add(sc);
  const root = rootOf(sc);
  new MutationObserver(() => restore(sc)).observe(root, { childList: true, subtree: true });
  const content = root === document ? document.body : root;
  try {
    new ResizeObserver(() => restore(sc)).observe(content);
  } catch { /* 의도: 브라우저가 그 기능을 지원하지 않거나 허용하지 않으면 건너뜀 */ }
  sc.addEventListener("scroll", () => remember(sc), { passive: true });
  remember(sc);
}

// 새로 붙은 칸만 보고 그 스크롤 영역을 찾는다
let pend = [],
  raf = 0;
function flush() {
  raf = 0;
  const list = pend;
  pend = [];
  for (const n of list) {
    if (!n.isConnected) continue;
    const t = n.matches("[data-gxid]") ? n : n.querySelector("[data-gxid]");
    if (t) observe(scrollParent(t));
  }
}
export function startGridAnchor() {
  if (sh.gxGridAnchorV2) return;
  sh.gxGridAnchorV2 = 1;
  new MutationObserver((ms) => {
    for (const m of ms)
      for (const n of m.addedNodes)
        if (n.nodeType === 1) {
          pend.push(n);
          raf || (raf = requestAnimationFrame(flush));
        }
  }).observe(document.documentElement, { childList: true, subtree: true });
  const all = document.querySelectorAll("[data-gxid]");
  for (const n of all) observe(scrollParent(n));
}

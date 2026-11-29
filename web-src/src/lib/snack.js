// 되돌리기 스낵바: 앨범에 담기·빼기 같은 동작 뒤에 잠깐 떠서 "되돌리기"를 누를 수 있게 한다 (0.69.0).
// 한 번에 하나만 뜬다. 새 스낵바가 뜨면 앞의 것은 사라진다 (되돌리기 기회는 가장 최근 동작만).
let el = null;
let timer = 0;
let endCb = null;

function close() {
  clearTimeout(timer);
  /* 되돌리기를 누르지 않고 사라질 때(시간이 다 됐거나 다른 스낵바가 떴을 때) 한 번 불린다 */
  const cb = endCb;
  endCb = null;
  if (cb) {
    try {
      cb();
    } catch {
      /* 무시 */
    }
  }
  if (el) {
    el.remove();
    el = null;
  }
}

/**
 * @param {string} message 보여 줄 글
 * @param {{label?: string, onAction?: () => (Promise<unknown>|void), doneMsg?: string, ms?: number, onEnd?: () => void}} [opt]
 *   onAction 이 있으면 label(기본 "되돌리기") 버튼을 보여 주고, 누르면 실행한 뒤 doneMsg(기본 "되돌렸어요")를 잠깐 보인다.
 */
export function snack(message, opt) {
  const o = opt || {};
  close();
  endCb = o.onEnd || null;
  el = document.createElement("div");
  el.className = "gx-snack";
  el.setAttribute("role", "status");
  el.setAttribute("aria-live", "polite");
  const t = document.createElement("span");
  t.className = "gx-snack-t";
  t.textContent = message;
  el.appendChild(t);
  if (o.onAction) {
    const b = document.createElement("button");
    b.type = "button";
    b.className = "gx-snack-b";
    b.textContent = o.label || "되돌리기";
    b.onclick = () => {
      b.disabled = true;
      endCb = null;
      let r;
      try {
        r = o.onAction();
      } catch {
        r = null;
      }
      Promise.resolve(r).then(
        () => snack(o.doneMsg || "되돌렸어요"),
        () => snack("되돌리지 못했어요"),
      );
    };
    el.appendChild(b);
  }
  document.body.appendChild(el);
  timer = setTimeout(close, o.ms || (o.onAction ? 7000 : 2600));
}

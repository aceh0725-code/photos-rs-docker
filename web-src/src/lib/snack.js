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
  timer = setTimeout(close, o.ms || (o.onAction ? 7000 : 3000));
}

/* 0.86.3 (앱과 같게): 모든 알림은 이 스낵바 하나로 뜬다. 안내 3초, 오류 5초, 되돌릴 수 있는 일은 snack(…, {onAction}) 으로 7초.
   오류인지는 부르는 쪽이 err 로 알려 주고, 모르면 글로 가린다 ("못했어요", "실패" 같은 말). */
const ERR = /못했|못 했|실패|오류|할 수 없|수 없어요|권한이 없|안 돼요|다시 로그인/;
export function notice(message, err) {
  if (!message) return;
  snack(String(message), { ms: (err == null ? ERR.test(String(message)) : err) ? 5000 : 3000 });
}

/* 0.88.11 (앱과 같게): 진행 중 스낵바. 끝날 때까지 떠 있고, 같은 스낵바의 글만 바꾼다 (예: "받는 중 3/10"). 끝나면 notice 로 바꾼다 */
export function hold(message) {
  if (el && el.dataset.hold) {
    el.querySelector(".gx-snack-t").textContent = message;
    return;
  }
  snack(message, { ms: 10 * 60 * 1000 });
  el.dataset.hold = "1";
}

/* 진행 중 스낵바를 끝낼 것 없이 닫는다 (예: 고르기 창을 띄우기 전) */
export function unhold() {
  if (el && el.dataset.hold) close();
}

export function gxBig(id) {
  let h = 0;
  const s = String(id);
  for (let x = 0; x < s.length; x++) h = (h * 31 + s.charCodeAt(x)) | 0;
  return Math.abs(h) % 100;
}

// 사진을 넘기는 중(마지막 스크롤 1.5초 안)이면 미리받기를 미룬다: 지금 보이는 썸네일이 회선을 먼저 쓰게.
let gxLastScroll = 0;

try {
  document.addEventListener("scroll", () => (gxLastScroll = Date.now()), { capture: true, passive: true });
} catch { /* 의도: DOM 을 아직 못 찾으면 건너뜀 */ }

export function gxIdle(fn2, min) {
  let x = 0,
    dead = false;
  const t0 = Date.now(),
    tick = () => {
      if (dead) return;
      if (Date.now() - gxLastScroll < 1500) {
        x = setTimeout(tick, 500);
        return;
      }
      let busy = false;
      try {
        const s = document.querySelector("[data-testid=scroller]");
        if (s) {
          for (const im of s.querySelectorAll("img"))
            if (!im.complete) {
              busy = true;
              break;
            }
        }
      } catch { /* 의도: DOM 을 아직 못 찾으면 건너뜀 */ }
      if (Date.now() - t0 >= 25e3 || !busy) {
        dead = true;
        fn2();
        return;
      }
      x = setTimeout(tick, 500);
    };
  x = setTimeout(tick, min);
  return () => {
    dead = true;
    clearTimeout(x);
  };
}

<script>
  // Bottom navigation (gx-nav). `cur` is the label of the active tab.
  import { gxTabs } from "../lib/core/nav.js";
  import { bar } from "../lib/bar.svelte.js";
  let { cur = "타임라인", onpick = null } = $props();

  // 내려 읽는 동안에는 하단 바를 아래로 숨기고, 위로 올리면(아래로 스와이프) 다시 보인다 (0.55.6, 휴대폰 폭).
  // 머리글과 같은 규칙: 10px 넘게 움직여야 바꾸고, 맨 위 근처에서는 늘 보인다.
  // 사진 격자가 위쪽 줄 높이 보정으로 스크롤을 옮긴 만큼(__gxAdjN)은 사용자의 움직임으로 보지 않는다.
  // 0.56.0: 위쪽 알약과 같은 상태(bar.hide)를 쓴다. 스크롤이 멈추면(0.25초 동안 움직임 없음) 다시 보인다.
  const hide = $derived(bar.hide);
  $effect(() => {
    cur;
    bar.hide = false;
  });
  $effect(() => {
    const last = new WeakMap();
    let idle = 0;
    const on = (e) => {
      const el = e.target;
      if (!el || el.nodeType !== 1 || !el.closest || !el.closest(".gx-root") || el.closest(".bx-root,.mx-root,.bx-sheet,.lp-sheet,.rc-reels")) return;
      const y = el.scrollTop;
      let l = last.get(el);
      if (l == null) l = y;
      if (el.__gxAdjN) {
        l += el.__gxAdjN;
        el.__gxAdjN = 0;
      }
      const d = y - l;
      if (y < 24) {
        bar.hide = false;
        last.set(el, y);
      } else if (d > 10) {
        bar.hide = true;
        last.set(el, y);
      } else if (d < -10) {
        bar.hide = false;
        last.set(el, y);
      } else if (!last.has(el)) last.set(el, y);
      clearTimeout(idle);
      if (bar.hide) idle = setTimeout(() => (bar.hide = false), 250);
    };
    document.addEventListener("scroll", on, { capture: true, passive: true });
    return () => {
      clearTimeout(idle);
      document.removeEventListener("scroll", on, { capture: true });
    };
  });
</script>

<nav class="gx-nav{hide || bar.title ? ' gx-nav-hide' : ''}" aria-label="하단 메뉴">
  {#each gxTabs as t (t.label)}
    {@const on = onpick ? t.label === cur : t.on}
    <button type="button" class="gx-tab {on ? 'gx-tab-on' : ''}" aria-current={onpick && on ? "page" : undefined} onclick={() => onpick && onpick(t, on)}>
      <svg viewBox="0 0 24 24" width="24" height="24" fill="none" stroke="currentColor" stroke-width={on ? 2 : 1.7} stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d={t.d} /></svg>
      <span>{t.label}</span>
    </button>
  {/each}
</nav>

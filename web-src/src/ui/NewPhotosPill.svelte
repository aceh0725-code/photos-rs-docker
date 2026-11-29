<script>
  import { sh } from "../lib/core/shared.js";
  // 새 사진 알림 (0.44.8, 0.56.4 주기 확인 없앰): public/assets/nw-p1.js 를 옮긴 것이다. 동작은 같다.
  // 앱을 열 때와 새로고침한 뒤에만 /api/timeline/head 로 보이는 사진 수를 묻고, 늘었으면 "새 사진 N장" 알약을 띄운다.
  // 누르면 타임라인을 새로고침(gx:refresh)하고 맨 위로 간다. 목록이 저절로 밀리지 않는다. 사용자가 직접 새로고침하면 기준을 다시 잡는다.
  import { onMount } from "svelte";
  import { noted } from "../lib/core/safe.js";
  import { csrfToken, scoped } from "../lib/core/net.js";

  const MIN = 10000;
  let base = null;
  let last = 0;
  let busy = false;
  let waits = [];
  let n = $state(0);

  const scroller = () => document.querySelector("[data-testid=scroller]");
  const blocked = () => !!document.querySelector(".bx-root,.fx-root,.mx-root,.rc-detail,.lp-bar,.lp-scrim,.ft-layer");
  const hide = () => (n = 0);
  function show(k) {
    const s = scroller();
    if (!s || !s.offsetParent || blocked()) return;
    n = k;
  }
  function tap() {
    hide();
    try {
      window.dispatchEvent(new CustomEvent("gx:refresh", { detail: { tl: true } }));
    } catch {
      /* 의도: 이벤트를 못 보내도 맨 위로는 간다 */
    }
    const sc = scroller();
    if (sc) {
      if (sh.gxToTop) sh.gxToTop(sc);
      else sc.scrollTop = 0;
    }
  }
  function poll() {
    if (busy || document.hidden || Date.now() - last < MIN) return;
    busy = true;
    last = Date.now();
    fetch(scoped("/api/timeline/head"), { credentials: "same-origin", cache: "no-store" })
      .then((r) => {
        if (!r.ok) throw 0;
        return r.json();
      })
      .then((j) => {
        busy = false;
        const t = j && j.total;
        if (typeof t !== "number") return;
        if (base == null || t < base) {
          base = t;
          hide();
          return;
        }
        if (t > base) show(t - base);
        else hide();
      })
      .catch(() => {
        busy = false;
      });
  }
  // 0.56.4: NAS 디스크가 잠들 수 있게 주기적으로 묻지 않는다. 앱을 열 때 한 번 기준을 잡고,
  // 사용자가 새로고침(당기기·새 사진 알약)하면 서버에 사진 폴더를 한 번 확인하게 한 뒤(/api/library/refresh) 5초·15초 뒤에만 다시 본다.
  function onRefresh() {
    base = null;
    hide();
    try {
      fetch("/api/library/refresh", {
        method: "POST",
        credentials: "same-origin",
        headers: { "content-type": "application/json", "X-CSRF-Token": csrfToken || "" },
        body: "{}",
      }).catch((e) => noted("새 사진 확인 요청", e));
    } catch {
      /* 의도: 요청을 만들지 못해도 아래 다시 보기는 한다 */
    }
    waits.forEach(clearTimeout);
    last = 0;
    waits = [
      setTimeout(poll, 1500),
      setTimeout(() => {
        last = 0;
        poll();
      }, 5000),
      setTimeout(() => {
        last = 0;
        poll();
      }, 15000),
    ];
  }
  onMount(() => {
    window.addEventListener("gx:refresh", onRefresh);
    const t0 = setTimeout(poll, 3000);
    return () => {
      window.removeEventListener("gx:refresh", onRefresh);
      clearTimeout(t0);
      waits.forEach(clearTimeout);
    };
  });
  // 알약은 position:fixed 라서 화면 맨 바깥(body)에 둔다
  const toBody = (el) => {
    document.body.appendChild(el);
    return () => el.remove();
  };
</script>

{#if n > 0}
  <button {@attach toBody} type="button" class="nw-pill" onclick={tap}>↑ 새 사진 {n.toLocaleString("ko-KR")}장</button>
{/if}

<style>
  .nw-pill {
    position: fixed;
    left: 50%;
    top: calc(env(safe-area-inset-top) + 72px);
    transform: translateX(-50%);
    z-index: 55;
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 8px 16px;
    border: 0;
    border-radius: 999px;
    background: var(--bx-blue, #2563eb);
    color: #fff;
    font-family: inherit;
    box-shadow: 0 4px 14px rgba(0, 0, 0, 0.25);
    cursor: pointer;
    animation: nw-in 0.25s ease-out;
  }
  @keyframes nw-in {
    from {
      opacity: 0;
      transform: translate(-50%, -8px);
    }
  }
</style>

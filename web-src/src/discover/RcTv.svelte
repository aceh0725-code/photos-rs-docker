<script>
  import { sh } from "../lib/core/shared.js";
  import { untrack } from "svelte";
  import { attachRef } from "../lib/dom.js";
  import { watch } from "../lib/hooks.svelte.js";
let { cover } = $props();
const ref = { current: null };
watch(() => [cover && cover.id], () => {
    const el = ref.current;
    if (!el || !cover || !cover.id || !window.IntersectionObserver) return;
    const no = sh.hvNo || (sh.hvNo = new Map());
    if (no.get(cover.id) > Date.now()) return;
    const act = sh.tvAct || (sh.tvAct = new Set());
    let dead = false,
      v = null,
      io = null,
      vis = false,
      ok = false,
      loading = false;
    const tile = el.parentElement;
    const okNow = () =>
      !(sh.gvAllowed && !sh.gvAllowed()) &&
      !document.querySelector(".rc-detail,.bx-root,.gs-root");
    const sync = () => {
      if (!v || !ok) return;
      if (vis && okNow() && (act.has(cover.id) || act.size < 2)) {
        act.add(cover.id);
        v.play().catch(() => { /* 의도: 자동 재생이 막히면 멈춘 채로 둔다 */ });
      } else {
        act.delete(cover.id);
        v.pause();
      }
    };
    const start = () => {
      if (v || loading || dead || !okNow() || act.size >= 2) return;
      loading = true;
      let url = `/api/assets/${cover.id}/clip`;
      fetch(url, { method: "HEAD", credentials: "same-origin" })
        .then((r) => {
          if (dead) return;
          if (!r.ok) {
            if (cover.type === "video") url = `/api/assets/${cover.id}/video`;
            else {
              no.set(cover.id, Date.now() + (r.status === 404 ? 9e4 : 6e5));
              return;
            }
          }
          v = document.createElement("video");
          v.muted = true;
          v.defaultMuted = true;
          v.playsInline = true;
          v.loop = true;
          v.preload = "auto";
          v.disablePictureInPicture = true;
          v.setAttribute("muted", "");
          v.setAttribute("playsinline", "");
          v.setAttribute("aria-hidden", "true");
          v.addEventListener("canplay", () => {
            if (dead) return;
            ok = true;
            v.classList.add("rc-ok");
            sync();
          });
          v.addEventListener("error", () => {
            try {
              v.remove();
            } catch { /* 의도: 이미 떼어진 요소면 건너뜀 */ }
            v = null;
            no.set(cover.id, Date.now() + 6e5);
          });
          v.src = url;
          el.appendChild(v);
        })
        .catch(() => { /* 의도: 영상을 못 붙이면 그 칸은 사진 그대로 둔다 */ })
        .finally(() => {
          loading = false;
        });
    };
    io = new IntersectionObserver(
      (es) => {
        vis = es[es.length - 1].intersectionRatio >= 0.6;
        if (vis) start();
        sync();
      },
      { threshold: [0, 0.6] },
    );
    io.observe(tile || el);
    const pool =
        sh.rcTvSync || (sh.rcTvSync = { set: new Set(), timer: 0 }),
      tick = () => {
        if (vis && !v) start();
        sync();
      };
    pool.set.add(tick);
    if (!pool.timer)
      pool.timer = setInterval(
        () =>
          pool.set.forEach((fn) => {
            try {
              fn();
            } catch { /* 의도: 구독자 하나의 오류가 다른 구독자 갱신을 막지 않게 한다 */ }
          }),
        1000,
      );
    return () => {
      dead = true;
      pool.set.delete(tick);
      if (!pool.set.size && pool.timer) {
        clearInterval(pool.timer);
        pool.timer = 0;
      }
      io.disconnect();
      act.delete(cover.id);
      if (v) {
        try {
          v.pause();
          v.removeAttribute("src");
          v.load();
        } catch { /* 의도: 브라우저가 그 기능을 지원하지 않거나 허용하지 않으면 건너뜀 */ }
        v.remove();
      }
    };
  });
</script>


<span
  {@attach attachRef(ref)}
  class="rc-tv"
  aria-hidden="true"></span>

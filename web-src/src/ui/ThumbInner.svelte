<script>
  import { sh } from "../lib/core/shared.js";
  // Grid tile image: placeholder, last-loaded preview, retry with backoff, badges.
  // The parent re-creates it (keyed) when item or size change.
  import { thumbUrl } from "../lib/core/media.js";
  import { clockText, THUMB_MAX_TRIES, THUMB_RETRY_STEP_MS, THUMB_RETRY_MAX_MS } from "../lib/core/geometry.js";
  import { gxIs360, GX360_D } from "../lib/core/pano.js";
  import { onDestroy } from "svelte";
  import { thumbWant } from "../lib/thumbs.js";
  let { item: i, size: u, compact: l = false, hi: h = false, gt = false } = $props();
  const base = thumbUrl(i.id, u);
  const seen = !!(sh.gl && sh.gl.has(base));
  let ok = $state.raw(!gt || h || seen),
    tries = $state(0),
    failed = $state(false),
    m = $state(seen),
    w = $state(seen),
    ir = $state(null);
  const pv = seen ? null : (sh.gls && sh.gls.get(i.id)) || null;
  let rt;
  const a = $derived(tries === 0 ? base : `${base}${base.includes("?") ? "&" : "?"}r=${tries}`);
  function onErr() {
    // 실기기 진단용: 썸네일이 못 불러온 기록 (사진 id 앞 8자, 몇 번째 시도인지)
    try { const L = sh.gxThumbErr || (sh.gxThumbErr = []); L.push({ t: Date.now(), id: String(i.id).slice(0, 8), n: tries }); L.length > 60 && L.shift(); } catch { /* 의도: 진단 기록·미리 받기 실패는 화면에 영향 없음 */ }
    if (tries >= THUMB_MAX_TRIES) return (failed = true);
    rt = setTimeout(() => tries++, Math.min(THUMB_RETRY_STEP_MS * (tries + 1), THUMB_RETRY_MAX_MS));
  }
  // 효과(effect)를 타일마다 3개씩 만들지 않는다: 필요한 타일에서만 타이머를 쓴다.
  let rt2, rt3, tk;
  // 보이는 칸들은 묶어서 한 번에 받아 기기 저장소에 넣은 뒤 주소를 건다 (lib/thumbs.js)
  let ready = $state.raw(seen),
    blob = $state.raw(null);
  const go = () => {
    if (ready || tk) return;
    tk = thumbWant(base, i.id, u);
    tk.p.then((v) => {
      if (typeof v === "string") blob = v;
      ready = true;
    });
  };
  if (ok) go();
  else {
    rt2 = setTimeout(() => {
      ok = true;
      go();
    }, 450);
    // 화면 밖에서 만들어진 칸이 화면에 들어오면 기다리지 않고 바로 받는다
    $effect(() => {
      if (h && !ok) {
        clearTimeout(rt2);
        ok = true;
        go();
      }
    });
  }
  const settle = () => {
    clearTimeout(rt3);
    rt3 = setTimeout(() => (w = true), 400);
  };
  if (seen) settle();
  onDestroy(() => {
    clearTimeout(rt);
    clearTimeout(rt2);
    clearTimeout(rt3);
    tk && tk.cancel();
    blob && URL.revokeObjectURL(blob);
    ir && !ir.complete && (ir.src = "");
  });
  function onLoad() {
    const E = sh.gl || (sh.gl = new Set());
    E.size > 4e3 && E.clear(), E.add(base);
    const M = sh.gls || (sh.gls = new Map());
    M.size > 3e3 && M.clear();
    M.set(i.id, a);
    m = true;
    settle();
  }
</script>

<div class="relative h-full w-full overflow-hidden bg-neutral-200 dark:bg-neutral-800">
  {#if !w}
    <div aria-hidden="true" class="pointer-events-none absolute inset-0 overflow-hidden transition-opacity duration-200 {m ? 'opacity-0' : 'opacity-100'}">
      {#if i.placeholder}<div class="absolute inset-0" style:background-image="url({i.placeholder})" style:background-size="cover" style:background-position="center"></div>{/if}
    </div>
  {/if}
  {#if !w && pv && pv !== a}
    <img src={pv} alt="" aria-hidden="true" draggable="false" class="pointer-events-none absolute inset-0 h-full w-full object-cover" />
  {/if}
  {#if !failed}
    <img bind:this={ir} src={ok && (ready || tries > 0) ? (tries === 0 && blob) || a : undefined} alt="" fetchpriority={h ? "high" : "low"} decoding="async" draggable="false" onload={onLoad} onerror={onErr} class="relative h-full w-full object-cover transition-opacity duration-200 {m ? 'opacity-100' : 'opacity-0'}" />
  {:else}
    <div class="flex h-full w-full items-center justify-center text-xs text-neutral-500" role="img" aria-label="불러오지 못한 사진"><svg viewBox="0 0 24 24" width="28" height="28" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M12 3L2 20h20z M12 10v4 M12 17h.01"/></svg></div>
  {/if}
  {#if i.type === "video"}
    <div class={l ? "gx-badge gx-badge-s" : "gx-badge"}>
      {#if gxIs360(i)}<svg class="gx-b360i" viewBox="0 0 24 24" width={l ? 8 : 12} height={l ? 8 : 12} fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d={GX360_D} /></svg>{/if}
      <svg viewBox="0 0 24 24" width={l ? 7 : 10} height={l ? 7 : 10} fill="currentColor" aria-hidden="true"><path d="M8 5v14l11-7z" /></svg>
      {#if !l && i.duration != null}<span>{clockText(i.duration)}</span>{/if}
    </div>
  {/if}
  {#if i.type !== "video" && gxIs360(i)}
    <div class={(l ? "gx-b360 gx-b360-s" : "gx-b360") + (i.motion ? " gx-b360-sh" : "")} aria-hidden="true">
      <svg viewBox="0 0 24 24" width={l ? 8 : 12} height={l ? 8 : 12} fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"><path d={GX360_D} /></svg>
    </div>
  {/if}
  {#if i.motion}
    <div class={l ? "gx-mo gx-mo-s" : "gx-mo"} aria-hidden="true">
      <svg viewBox="0 0 24 24" width={l ? 9 : 13} height={l ? 9 : 13} fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round">
        <circle cx="12" cy="12" r="2.4" fill="currentColor" /><circle cx="12" cy="12" r="6.2" /><circle cx="12" cy="12" r="9.6" stroke-dasharray="2 3" />
      </svg>
    </div>
  {/if}
</div>

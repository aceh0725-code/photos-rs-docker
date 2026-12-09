<script>
  // 모션 포토·라이브 포토의 대표 사진 편집 (0.88.17, 앱 0.21.34 와 같게). 영상에서 장면을 골라 그 장면을 대표로 한 새 모션 포토 JPEG 를
  // 원본이 있던 폴더에 새 사진으로 올린다 (서버 사진은 덮어쓰지 않는다). 장면 그림·새 파일은 서버가 만든다 (convert?target=frame:… / key:…).
  import { onMount } from "svelte";
  import { csrfToken } from "../lib/core/net.js";
  import { notice } from "../lib/snack.js";
  import { closeOnBack } from "../lib/hooks.svelte.js";
  import Icon from "../ui/Icon.svelte";
  let { item, onClose } = $props();
  const id = item.id, STEPS = 24, TILE_H = 64;
  const base = `/api/assets/${id}`;
  let info = $state(null), durUs = $state(0), us = $state(0), keyUs = $state(null), failed = $state(""), saveErr = $state(false), saving = $state(false);
  let stripW = $state(0), shown = $state(""), tiles = $state([]), dragging = false;
  closeOnBack(() => true, () => onClose(false));
  const maxUs = $derived(Math.max(1, durUs - 150000));
  const ar = $derived(info && info.width && info.height ? info.width / info.height : item.width && item.height ? item.width / item.height : 4 / 3);
  const n = $derived(Math.max(4, Math.min(16, Math.round(stripW / (TILE_H * ar)))));
  const tw = $derived(stripW / n);
  const boxX = $derived(Math.max(0, Math.min(1, us / maxUs)) * Math.max(0, stripW - tw));
  const keyX = $derived(keyUs == null ? null : Math.max(0, Math.min(1, keyUs / maxUs)) * Math.max(0, stripW - tw) + tw / 2);
  const sec = (v) => (v / 1e6).toFixed(1);

  // 장면 그림: 한 번에 하나씩 받고(서버 ffmpeg 가 바쁘면 다시 시도), 받은 것은 기억한다
  const cache = new Map();
  let chain = Promise.resolve();
  function frame(t, w) {
    const k = t + "|" + w;
    if (cache.has(k)) return Promise.resolve(cache.get(k));
    const p = chain.then(async () => {
      for (let i = 0; i < 4; i++) {
        try {
          const r = await fetch(`${base}/convert?target=frame:${t}:${w}&part=still`, { credentials: "same-origin" });
          if (r.ok) {
            const u = URL.createObjectURL(await r.blob());
            cache.set(k, u);
            return u;
          }
        } catch { /* 의도: 네트워크가 잠깐 끊기면 다시 시도 */ }
        await new Promise((s) => setTimeout(s, 500 * (i + 1)));
      }
      return "";
    });
    chain = p.then(() => {}, () => {});
    return p;
  }
  let want = 0;
  async function showAt(t) {
    const my = ++want;
    const u = await frame(t, 1080);
    if (my === want && u) shown = u;
  }
  $effect(() => {
    if (durUs > 0) showAt(us);
  });
  // 필름 띠 그림: 영상 길이를 n 등분한 가운데 장면
  $effect(() => {
    if (!(durUs > 0) || !(n > 0)) return;
    const m = n, mine = {};
    tiles = new Array(m).fill("");
    (async () => {
      for (let i = 0; i < m; i++) {
        const u = await frame(Math.round(((i + 0.5) / m) * maxUs), 160);
        if (tiles.length !== m) return;
        tiles = tiles.map((x, j) => (j === i ? u : x));
      }
    })();
    return () => void mine;
  });

  onMount(() => {
    let dead = false, v = null;
    (async () => {
      try {
        const r = await fetch(`${base}/info`, { credentials: "same-origin" });
        if (!r.ok) throw 0;
        const j = await r.json();
        if (dead) return;
        info = j;
        keyUs = j.motion && j.motion.stillUs != null ? Number(j.motion.stillUs) : null;
        v = document.createElement("video");
        v.preload = "metadata";
        v.muted = true;
        v.onloadedmetadata = () => {
          if (dead) return;
          if (isFinite(v.duration) && v.duration > 0) {
            durUs = Math.round(v.duration * 1e6);
            us = keyUs != null ? Math.min(keyUs, Math.max(0, durUs - 150000)) : 0;
          } else failed = "영상 길이를 알 수 없어요";
        };
        v.onerror = () => !dead && (failed = "영상을 열지 못했어요");
        v.src = (j.motion && j.motion.playbackUrl) || `${base}/motion`;
      } catch {
        failed = "불러오지 못했어요";
      }
    })();
    return () => {
      dead = true;
      v && (v.removeAttribute("src"), v.load());
      cache.forEach((u) => URL.revokeObjectURL(u));
      cache.clear();
    };
  });

  let lastStep = -1;
  function pick(e, el) {
    const r = el.getBoundingClientRect(), span = Math.max(1, r.width - tw);
    const f = Math.max(0, Math.min(1, (e.clientX - r.left - tw / 2) / span));
    const k = Math.round(f * (STEPS - 1));
    if (k !== lastStep) {
      lastStep = k;
      navigator.vibrate && navigator.vibrate(6);
      us = Math.round((k / (STEPS - 1)) * maxUs);
      saveErr = false;
    }
  }
  const down = (e) => {
    if (!(durUs > 0)) return;
    dragging = true;
    e.currentTarget.setPointerCapture(e.pointerId);
    lastStep = -1;
    pick(e, e.currentTarget);
  };
  const move = (e) => dragging && pick(e, e.currentTarget);
  const up = () => (dragging = false);

  async function save() {
    if (saving || !(durUs > 0) || !info) return;
    saving = true;
    saveErr = false;
    try {
      const r = await fetch(`${base}/convert?target=key:${Math.round(us)}&part=still&dl=1`, { credentials: "same-origin" });
      if (!r.ok) throw 0;
      const blob = await r.blob();
      const stem = (info.filename || "motion").replace(/\.[^.]*$/, "");
      const up2 = await fetch(`/api/upload?name=${encodeURIComponent(stem + "_key.jpg")}${info.folder_id ? "&folder_id=" + info.folder_id : ""}`, {
        method: "PUT",
        body: blob,
        credentials: "same-origin",
        headers: { "X-CSRF-Token": csrfToken || "", "X-File-Type": "image/jpeg" },
      });
      if (!up2.ok) throw 0;
      window.dispatchEvent(new CustomEvent("gx:uploaded"));
      notice("새 사진으로 저장했어요");
      onClose(true);
    } catch {
      saveErr = true;
    }
    saving = false;
  }
</script>

<div class="mke" role="dialog" aria-label="편집">
  <header class="mke-top">
    <button type="button" class="mke-x" aria-label="닫기" onclick={() => onClose(false)}>
      <svg viewBox="0 0 24 24" width="24" height="24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" aria-hidden="true"><path d="M6 6l12 12M18 6L6 18" /></svg>
    </button>
    <b>편집</b>
    <button type="button" class="mke-save" disabled={saving || !(durUs > 0)} onclick={save}>{saving ? "저장 중…" : "다른 사진으로 저장"}</button>
  </header>
  <div class="mke-main">{#if shown}<img src={shown} alt="" draggable="false" />{:else if !failed}<i class="mke-spin"></i>{/if}</div>
  <div class="mke-lab">{#if durUs > 0}{sec(us)}초 / {sec(durUs)}초{:else}&nbsp;{/if}</div>
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div class="mke-strip" bind:clientWidth={stripW} style="height:{TILE_H}px" onpointerdown={down} onpointermove={move} onpointerup={up} onpointercancel={up}>
    {#each tiles as t, i (i)}<div class="mke-tile" style="left:{i * tw}px;width:{tw}px">{#if t}<img src={t} alt="" draggable="false" />{/if}</div>{/each}
    {#if keyX != null}<div class="mke-key" style="left:{keyX - 1}px"><span>대표</span></div>{/if}
    {#if durUs > 0}<div class="mke-box" style="left:{boxX}px;width:{tw}px"></div>{/if}
  </div>
  <p class="mke-hint" class:mke-err={saveErr || !!failed}>{saveErr ? "저장하지 못했어요. 다시 시도해 주세요" : failed || "틀을 밀어 대표 사진을 고르세요."}</p>
  <nav class="mke-tabs">
    <div class="mke-tab">
      <Icon d="M12 8a4 4 0 1 0 0 8 4 4 0 0 0 0-8zM12 2.5a9.5 9.5 0 1 0 0 19 9.5 9.5 0 0 0 0-19z" size={24} w={1.8} /><span>모션 포토</span><i></i>
    </div>
  </nav>
</div>

<style>
  .mke{position:fixed;inset:0;z-index:70;background:#000;color:#fff;display:flex;flex-direction:column;font-family:var(--gx-font);touch-action:none;user-select:none}
  .mke-top{display:flex;align-items:center;gap:12px;padding:calc(env(safe-area-inset-top,0px) + 8px) 8px 8px;height:56px;box-sizing:content-box}
  .mke-top b{flex:1;font-size:18px;font-weight:600}
  .mke-x{width:44px;height:44px;display:grid;place-items:center;background:none;border:0;color:#fff;cursor:pointer}
  .mke-save{height:40px;padding:0 16px;border-radius:12px;border:0;background:#fff;color:#16152a;font:inherit;font-size:14px;font-weight:600;cursor:pointer}
  .mke-save:disabled{opacity:.45;cursor:default}
  .mke-main{flex:1;min-height:0;display:grid;place-items:center;padding:0 0 8px}
  .mke-main img{max-width:100%;max-height:100%;object-fit:contain}
  .mke-spin{width:28px;height:28px;border-radius:50%;border:3px solid rgba(255,255,255,.25);border-top-color:#fff;animation:mkes 0.8s linear infinite}
  @keyframes mkes{to{transform:rotate(360deg)}}
  .mke-lab{text-align:center;font-size:14px;font-variant-numeric:tabular-nums;color:rgba(255,255,255,.85);padding:4px 0 10px}
  .mke-strip{position:relative;margin:0 16px;touch-action:none;cursor:ew-resize;overflow:visible;background:#111}
  .mke-tile{position:absolute;top:0;height:100%;overflow:hidden;background:#1b1b22}
  .mke-tile img{width:100%;height:100%;display:block;object-fit:fill;pointer-events:none}
  .mke-key{position:absolute;top:-14px;bottom:0;width:2px;background:#ffc83d;pointer-events:none}
  .mke-key span{position:absolute;top:0;left:50%;transform:translateX(-50%);padding:1px 4px;border-radius:0 0 4px 4px;background:#ffc83d;color:#000;font-size:9px;font-weight:700;line-height:12px;white-space:nowrap}
  .mke-box{position:absolute;top:0;bottom:0;box-sizing:border-box;border:3px solid #fff;border-radius:2px;pointer-events:none}
  .mke-hint{text-align:center;font-size:13px;color:rgba(255,255,255,.65);margin:14px 16px 16px}
  .mke-err{color:#ff5a5a}
  .mke-tabs{background:#16161c;padding:6px 0 calc(env(safe-area-inset-bottom,0px) + 6px);display:flex;justify-content:center}
  .mke-tab{position:relative;display:flex;flex-direction:column;align-items:center;gap:2px;padding:6px 24px 10px;font-size:12px;color:#fff}
  .mke-tab i{position:absolute;left:50%;bottom:0;width:28px;height:3px;margin-left:-14px;background:#a25cf6;border-radius:2px}
</style>

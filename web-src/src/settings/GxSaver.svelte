<script>
  // 0.81.0 설정 > 저장공간 절약: 중복 의심 · 큰 파일 · RAW(DNG).
  // 서버는 색인(DB)만 읽는다 (NAS 디스크를 깨우지 않는다). 아무것도 저절로 지우지 않고, 사용자가 고른 사진만 기존 삭제(권한·읽기 전용 확인)로 지운다.
  // 0.82.0 (사용자 요청): 폴더 경로가 다 보이게 목록 보기. 줄을 누르면 크게 보기, 오른쪽 동그라미로 고르기.
  //   고른 것이 있으면 아래 막대의 펼치기 단추로 고른 사진 목록을 위로 올리고 내린다.
  import { sh } from "../lib/core/shared.js";
  import { apiFetch } from "../lib/core/net.js";
  import { thumbUrl } from "../lib/core/media.js";
  import { gxReg } from "../lib/core/registry.js";
  import { closeOnBack } from "../lib/hooks.svelte.js";
  import Viewer from "../viewer/Viewer.svelte";
  import GxIp from "../ui/Thumb.svelte";

  let { tz } = $props();

  const fb = (n) => (n >= 1e12 ? (n / 1e12).toFixed(2) + " TB" : n >= 1e9 ? (n / 1e9).toFixed(1) + " GB" : n >= 1e6 ? Math.round(n / 1e6) + " MB" : Math.max(1, Math.round(n / 1e3)) + " KB");
  const num = (n) => (n || 0).toLocaleString("ko-KR");
  // 0.87.7 (앱과 같게): 위에 정리 거리 네 칸 카드(크게 보이는 숫자 = 지우면 비는 용량), 아래에 같은 크기 칸의 사진 격자.
  //   같은 사진·연속 촬영은 묶음마다 머리 줄. 누르면 크게 보기, 길게 누르면 고르기 시작(고르는 동안은 눌러서 고르기)
  const CARDS = [
    ["dup", "같은 사진", "M8 8h11v13H8zM5 16V3h11", "정리하면 비는 용량", "크기·촬영 시각·가로세로가 같은 사진 묶음이에요. 묶음마다 한 장만 남기고 지우면 돼요."],
    ["near", "연속 촬영", "M3 5v14M6 5v14M9 5h12v14H9zM11 16l3-4 2 2 2-3 2 5", "정리하면 비는 용량", '같은 카메라로 2초 안에 이어 찍은 사진이에요. 직접 보고 남길 사진에서 "이것만 남기기"를 누르세요.'],
    ["big", "큰 파일", "M3 7h18v13H3zM3 7l3-4M9 7l3-4M15 7l3-4", "", "50MB 이상인 파일이에요. 필요 없는 긴 동영상부터 보세요."],
    ["raw", "RAW", "M12 3a9 9 0 1 0 0 18 9 9 0 1 0 0-18zM12 3l3 7M21 12l-7 2M12 21l-3-7M3 12l7-2", "DNG 원본", "카메라 원본(DNG)이에요. 같은 사진의 JPEG 가 있으면 지워도 돼요."],
  ];
  const card = $derived(CARDS.find((c) => c[0] === tab));

  let sum = $state.raw(null);
  let err = $state(false);
  let tab = $state("dup");
  let items = $state.raw([]);
  let more = $state(false);
  let next = $state(0);
  let busy = $state(false);
  let sel = $state.raw(new Set());
  let open = $state(false); // 고른 사진 목록을 펼쳤는지
  let viewer = $state.raw(null);
  // 크게 보기(z-index 50)는 설정 창(z-index 60) 뒤에 가려진다. 여기서 연 동안만 위로 올린다 (CSS .sv-vw-on)
  $effect(() => {
    if (!viewer) return;
    document.documentElement.classList.add("sv-vw-on");
    return () => document.documentElement.classList.remove("sv-vw-on");
  });
  closeOnBack(() => viewer != null, () => (viewer = null));
  closeOnBack(() => open, () => (open = false));

  function loadSum() {
    apiFetch("/api/saver/summary").then((r) => (sum = r), () => (err = true));
  }
  function load(reset) {
    if (busy) return;
    busy = true;
    const off = reset ? 0 : next;
    apiFetch(`/api/saver/list?kind=${tab}&offset=${off}&limit=${tab === "dup" || tab === "near" ? 30 : 60}`)
      .then((r) => {
        gxReg(r);
        items = reset ? r.items : items.concat(r.items);
        more = !!r.more;
        next = r.next_offset;
      }, () => (err = true))
      .finally(() => (busy = false));
  }
  // 0.83.0: "중복 의심" 탭 안에서 같은 사진 / 연속 촬영을 고른다
  const grouped = $derived(tab === "dup" || tab === "near");
  function keepThis(x) {
    const s = new Set(sel);
    for (const y of groups.find((g) => g[0].group === x.group) || []) y.id === x.id ? s.delete(y.id) : s.add(y.id);
    sel = s;
  }
  function go(k) {
    if (k === tab) return;
    tab = k;
    items = [];
    sel = new Set();
    open = false;
    load(true);
  }
  loadSum();
  load(true);

  // 중복 묶음
  const groups = $derived.by(() => {
    if (!grouped) return [];
    const m = new Map();
    for (const x of items) (m.get(x.group) || m.set(x.group, []).get(x.group)).push(x);
    return [...m.values()];
  });
  // 0.82.3: 묶음마다 한 장은 꼭 남긴다. 한 장만 고르지 않은 채 남으면 그 한 장의 체크박스를 막는다 (locked)
  const locked = $derived.by(() => {
    const s = new Set();
    for (const g of groups) {
      const rest = g.filter((x) => !sel.has(x.id));
      if (rest.length === 1) s.add(rest[0].id);
    }
    return s;
  });
  const picked = $derived(items.filter((x) => sel.has(x.id)));
  const selBytes = $derived(picked.reduce((a, x) => a + (x.size || 0), 0));
  $effect(() => {
    if (!sel.size) open = false;
  });

  let selMode = $state(false);
  $effect(() => {
    if (!sel.size) selMode = false;
  });
  closeOnBack(() => selMode, () => ((sel = new Set()), (selMode = false)));
  // 길게 누르기: 0.48초. 움직이면 취소. 길게 누른 뒤 따라오는 click 은 무시
  let lpT = 0, lpX = 0, lpY = 0, lpAt = 0;
  const lpStop = () => (clearTimeout(lpT), (lpT = 0));
  function lpDown(e, x) {
    lpX = e.clientX;
    lpY = e.clientY;
    lpStop();
    lpT = setTimeout(() => {
      lpT = 0;
      lpAt = Date.now();
      selMode = true;
      sel.has(x.id) || flip(x.id);
    }, 480);
  }
  function lpMove(e) {
    lpT && (Math.abs(e.clientX - lpX) > 8 || Math.abs(e.clientY - lpY) > 8) && lpStop();
  }
  function tap(x) {
    if (Date.now() - lpAt < 700) return;
    selMode ? flip(x.id) : show(x);
  }
  // 머리 줄의 동그라미: 그 묶음에서 첫 장만 남기고 고른다 (다시 누르면 그 묶음 고르기 해제)
  function pickGroup(g) {
    const s = new Set(sel), all = g.slice(1).every((x) => s.has(x.id));
    g.forEach((x) => s.delete(x.id));
    if (!all) g.slice(1).forEach((x) => s.add(x.id));
    sel = s;
    selMode = s.size > 0;
  }
  function flip(id) {
    if (!sel.has(id) && locked.has(id)) return;
    const s = new Set(sel);
    s.has(id) ? s.delete(id) : s.add(id);
    sel = s;
  }
  // 묶음마다 처음 들어온 한 장만 남기고 나머지를 고른다 (고르기만 하고 지우지는 않는다)
  function keepOne() {
    const s = new Set();
    for (const g of groups) g.slice(1).forEach((x) => s.add(x.id));
    sel = s;
    selMode = s.size > 0;
  }
  function show(x) {
    const ix = items.indexOf(x);
    if (ix >= 0) viewer = { index: ix };
  }
  function del() {
    const ids = [...sel];
    if (!ids.length) return;
    const T = sh.GxFt;
    if (!T || !T.delChecked) return;
    T.delChecked(ids, () => {
      sel = new Set();
      loadSum();
      load(true);
    });
  }
</script>

<div class="svc-cards">
  {#each CARDS as c (c[0])}{@const x = sum && sum[c[0]]}<button type="button" class={"svc-card" + (tab === c[0] ? " on" : "")} aria-pressed={tab === c[0]} onclick={() => go(c[0])}>
      <span class="svc-ct"><svg viewBox="0 0 24 24" width="20" height="20" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d={c[2]} /></svg>{c[1]}</span>
      <b class="svc-cb">{!sum ? "…" : !x || !x.files ? "없음" : fb(x.bytes || 0)}</b>
      <small>{c[0] === "big" ? (sum ? fb(sum.big_min) + " 이상" : "50MB 이상") : c[3]}</small>
      {#if x && x.files}<small>{(c[0] === "dup" || c[0] === "near" ? num(x.groups) + "묶음 · " : "") + num(x.files) + "장"}</small>{/if}
    </button>{/each}
</div>
<div class="svc-how">
  <p>{card[4]}</p>
  {#if grouped && groups.length}<button type="button" class="svc-keep" onclick={keepOne}>묶음마다 한 장만 남기고 모두 고르기</button>{/if}
  <small>길게 눌러 골라 지워요. 서버가 모두 확인한 뒤에만 지워요.</small>
</div>

{#if err && !items.length}<div class="gs-note">불러오지 못했어요</div>
{:else if busy && !items.length}<div class="gs-note">찾는 중</div>
{:else if !items.length}<div class="gs-note">해당하는 사진이 없어요</div>
{:else if grouped}
  {#each groups as g (g[0].group)}{@const gOn = g.slice(1).every((x) => sel.has(x.id))}<div class="svc-gh"><b>{`${tab === "near" ? "연속 촬영" : "같은 사진"} ${g.length}장 · ${fb(g.reduce((a, x) => a + (x.size || 0), 0))}`}</b><button type="button" class={"svc-gc" + (gOn ? " on" : "")} aria-pressed={gOn} aria-label="이 묶음에서 한 장만 남기고 고르기" onclick={() => pickGroup(g)}></button></div>
    <div class="svc-grid">{#each g as x (x.id)}{@render cell(x)}{/each}</div>{/each}
{:else}
  <div class="svc-grid">{#each items as x (x.id)}{@render cell(x)}{/each}</div>
{/if}
{#if more}<button type="button" class="ft-btn sv-more" disabled={busy} onclick={() => load(false)}>{busy ? "불러오는 중…" : "더 보기"}</button>{/if}

{#if sel.size}<div class={"sv-bar" + (open ? " sv-open" : "")} role="region" aria-label="고른 사진">
    {#if open}<div class="sv-picked" role="list" aria-label="고른 사진 목록">{#each picked as x (x.id)}<div class="sv-pk" role="listitem">
          <button type="button" class="sv-pkb" onclick={() => show(x)}><img src={thumbUrl(x.id, 480)} alt="" loading="lazy" decoding="async" draggable="false" /><span class="sv-tx"><span class="sv-nm">{x.name}</span><span class="sv-wh">{x.where}</span></span><span class="sv-sz">{fb(x.size || 0)}</span></button>
          <button type="button" class="sv-un" aria-label={`${x.name} 고르기 취소`} onclick={() => flip(x.id)}><svg viewBox="0 0 24 24" width="18" height="18" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" aria-hidden="true"><path d="M6 6l12 12M18 6L6 18" /></svg></button>
        </div>{/each}</div>{/if}
    <div class="sv-bar-r">
      <button type="button" class="sv-exp" aria-expanded={open} aria-label={open ? "고른 사진 목록 내리기" : "고른 사진 목록 올리기"} onclick={() => (open = !open)}><svg viewBox="0 0 24 24" width="22" height="22" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d={open ? "M6 9l6 6 6-6" : "M6 15l6-6 6 6"} /></svg></button>
      <span class="sv-bar-t">{`${num(sel.size)}장 · ${fb(selBytes)}`}</span>
      {#if grouped && picked.length === 1 && picked[0].group > 0}<button type="button" class="ft-btn" onclick={() => keepThis(picked[0])}>이것만 남기기</button>{/if}
      <button type="button" class="ft-btn ft-danger" onclick={del}>삭제</button>
    </div>
  </div>{/if}

{#if viewer && items[viewer.index]}<Viewer {items} index={viewer.index} timeZone={tz} onIndexChange={(i) => (viewer = { index: i })} onClose={() => (viewer = null)} />{/if}

{#snippet cell(x)}<button type="button" class={"svc-c" + (sel.has(x.id) ? " on" : "") + (locked.has(x.id) && selMode ? " lock" : "")} aria-pressed={selMode ? sel.has(x.id) : undefined} aria-label={x.name} onclick={() => tap(x)} onpointerdown={(e) => lpDown(e, x)} onpointermove={lpMove} onpointerup={lpStop} onpointercancel={lpStop} onpointerleave={lpStop} oncontextmenu={(e) => e.preventDefault()}>
    <GxIp item={x} size={480} />
    <span class="svc-sz">{fb(x.size || 0)}</span>
    {#if selMode}<i class="svc-ck" aria-hidden="true"></i>{/if}
  </button>{/snippet}

<style>
  .svc-cards { display: grid; grid-template-columns: 1fr 1fr; gap: 8px; margin: 8px 0; }
  .svc-card { display: flex; flex-direction: column; gap: 4px; align-items: flex-start; padding: 16px; border: 0; border-radius: 12px; background: #ecebf3; color: var(--bx-t1); text-align: left; font: inherit; cursor: pointer; }
  .svc-card.on { background: #e2e0fa; }
  .svc-ct { display: flex; align-items: center; gap: 8px; font-size: 14px; font-weight: 500; color: var(--bx-t1); }
  .svc-ct svg { color: var(--bx-t2); }
  .svc-cb { font-size: 22px; font-weight: 400; }
  .svc-card small { font-size: 12px; color: var(--bx-t2); }
  .svc-how { display: flex; flex-direction: column; align-items: flex-start; gap: 8px; padding: 8px 4px 12px; }
  .svc-how p { margin: 0; font-size: 14px; line-height: 1.6; color: var(--bx-t1); }
  .svc-how small { font-size: 12px; color: var(--bx-t2); }
  .svc-keep { height: 40px; padding: 0 24px; border: 0; border-radius: 20px; background: #e2e0fa; color: var(--bx-t1); font: inherit; font-size: 14px; font-weight: 600; cursor: pointer; }
  .svc-gh { display: flex; align-items: center; justify-content: space-between; height: 48px; padding: 0 4px; }
  .svc-gh b { font-size: 15px; font-weight: 600; }
  .svc-gc { width: 24px; height: 24px; border-radius: 50%; border: 2px solid var(--bx-t2); background: none; cursor: pointer; }
  .svc-gc.on { border-color: var(--bx-blue); background: var(--bx-blue); box-shadow: inset 0 0 0 3px var(--bx-surface, #fff); }
  .svc-grid { display: grid; grid-template-columns: repeat(3, 1fr); gap: 2px; margin: 0 -16px 8px; }
  .svc-c { position: relative; display: block; aspect-ratio: 1; padding: 0; border: 0; overflow: hidden; background: var(--bx-line); cursor: pointer; -webkit-touch-callout: none; user-select: none; }
  .svc-c.on :global(img) { opacity: 0.7; }
  .svc-sz { position: absolute; right: 6px; bottom: 6px; padding: 2px 8px; border-radius: 10px; background: rgba(0, 0, 0, 0.55); color: #fff; font-size: 12px; }
  .svc-ck { position: absolute; left: 6px; top: 6px; width: 22px; height: 22px; border-radius: 50%; border: 2px solid #fff; background: rgba(0, 0, 0, 0.3); }
  .svc-c.on .svc-ck { background: var(--bx-blue); }
  .svc-c.lock .svc-ck { opacity: 0.35; }
  @media (prefers-color-scheme: dark) { :global(:root:not([data-theme="light"])) .svc-card, :global(:root:not([data-theme="light"])) .svc-keep { background: #1d1c30; } :global(:root:not([data-theme="light"])) .svc-card.on { background: #2b2950; } }
  :global(:root[data-theme="dark"]) .svc-card, :global(:root[data-theme="dark"]) .svc-keep { background: #1d1c30; }
  :global(:root[data-theme="dark"]) .svc-card.on { background: #2b2950; }
</style>

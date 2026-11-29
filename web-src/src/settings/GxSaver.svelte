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

  let { tz } = $props();

  const fb = (n) => (n >= 1e12 ? (n / 1e12).toFixed(2) + " TB" : n >= 1e9 ? (n / 1e9).toFixed(1) + " GB" : n >= 1e6 ? Math.round(n / 1e6) + " MB" : Math.max(1, Math.round(n / 1e3)) + " KB");
  const num = (n) => (n || 0).toLocaleString("ko-KR");
  const TABS = [
    ["dup", "중복 의심"],
    ["big", "큰 파일"],
    ["raw", "RAW"],
  ];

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

<div class="gs-sec"><span>저장공간 절약</span></div>
<div class="gs-hint">색인된 정보(크기·촬영 시각·이름)로만 찾아요. 파일 내용을 비교하지 않아서 "중복 의심"이에요. 고른 사진만 지우고, 지우기 전에 권한을 다시 확인해요.</div>
<div class="gs-seg sv-seg" style="--n:3" role="group">
  {#each TABS as [k, l] (k)}<button type="button" class={"gs-segb" + (tab === k || (k === "dup" && tab === "near") ? " on" : "")} aria-pressed={tab === k || (k === "dup" && tab === "near")} onclick={() => go(k)}>{l}{#if sum}<small class="sv-n">{num(sum[k].files)}</small>{/if}</button>{/each}
</div>
{#if grouped}<div class="gs-seg sv-seg" style="--n:2" role="group" aria-label="묶는 방법">
    {#each [["dup", "같은 사진"], ["near", "연속 촬영"]] as [k, l] (k)}<button type="button" class={"gs-segb" + (tab === k ? " on" : "")} aria-pressed={tab === k} onclick={() => go(k)}>{l}{#if sum}<small class="sv-n">{num(sum[k].files)}</small>{/if}</button>{/each}
  </div>{/if}
{#if tab === "near"}<div class="gs-hint">같은 폴더에서 같은 카메라로 2초 안에 이어 찍은 사진을 묶어요. 비슷한지는 직접 보고, 남길 사진에서 "이것만 남기기"를 누르세요.</div>{/if}
{#if sum}<div class="sv-sum">
    {#if tab === "near"}{#if sum.near.groups}{`연속 촬영 묶음 ${num(sum.near.groups)}개 · ${num(sum.near.files)}장`}{:else}연속으로 찍은 사진이 없어요{/if}
    {:else if tab === "dup"}{#if sum.dup.groups}{`비슷한 묶음 ${num(sum.dup.groups)}개 · 한 장씩만 남기면 약 ${fb(sum.dup.bytes)} 아껴요`}{:else}중복으로 보이는 사진이 없어요{/if}
    {:else if tab === "big"}{`${fb(sum.big_min)} 이상 ${num(sum.big.files)}개 · 모두 ${fb(sum.big.bytes)}`}
    {:else}{`DNG ${num(sum.raw.files)}개 · 모두 ${fb(sum.raw.bytes)}`}{/if}
  </div>{/if}
{#if tab === "raw"}<div class="gs-hint">이 앱은 RAW 중 DNG만 색인해요. CR2·NEF·ARW 같은 다른 RAW 파일은 목록에 나오지 않아요.</div>{/if}
{#if tab === "dup" && groups.length}<div class="sv-tools"><button type="button" class="ft-btn" onclick={keepOne}>묶음마다 한 장만 남기고 고르기</button>{#if sel.size}<button type="button" class="ft-btn" onclick={() => (sel = new Set())}>고르기 취소</button>{/if}</div>{/if}

{#if err && !items.length}<div class="gs-note">불러오지 못했어요</div>
{:else if busy && !items.length}<div class="gs-note">찾는 중</div>
{:else if !items.length}<div class="gs-note">해당하는 사진이 없어요</div>
{:else if grouped}
  {#each groups as g (g[0].group)}<div class="sv-grp">
      <div class="sv-gh">{tab === "near" ? `${g.length}장` : `${g.length}장 · 한 장 ${fb(g[0].size || 0)}`}{#if g.every((x) => sel.has(x.id) || locked.has(x.id)) && g.some((x) => locked.has(x.id))}{" · 한 장은 남겨요"}{/if}</div>
      <div class="sv-list">{#each g as x, i (x.id)}{@render row(x, tab === "dup" && i === 0)}{#if tab === "near"}<button type="button" class="ft-btn sv-keep" onclick={() => keepThis(x)}>이것만 남기기</button>{/if}{/each}</div>
    </div>{/each}
{:else}
  <div class="sv-list">{#each items as x (x.id)}{@render row(x, false)}{/each}</div>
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
      <button type="button" class="ft-btn ft-danger" onclick={del}>삭제</button>
    </div>
  </div>{/if}

{#if viewer && items[viewer.index]}<Viewer {items} index={viewer.index} timeZone={tz} onIndexChange={(i) => (viewer = { index: i })} onClose={() => (viewer = null)} />{/if}

{#snippet row(x, first)}<div class={"sv-r" + (sel.has(x.id) ? " on" : "")}>
    <button type="button" class="sv-rb" onclick={() => show(x)}>
      <span class="sv-th"><img src={thumbUrl(x.id, 480)} alt="" loading="lazy" decoding="async" draggable="false" />{#if x.type === "video"}<i class="sv-vid" aria-hidden="true"></i>{/if}</span>
      <span class="sv-tx"><span class="sv-nm">{x.name}</span><span class="sv-wh">{x.where}</span><span class="sv-meta"><b class="sv-sz">{fb(x.size || 0)}</b>{#if first}<em class="sv-old">먼저 들어온 것</em>{/if}</span></span>
    </button>
    <button type="button" class={"sv-ck" + (locked.has(x.id) ? " sv-lock" : "")} aria-pressed={sel.has(x.id)} aria-disabled={locked.has(x.id)} disabled={locked.has(x.id)} aria-label={locked.has(x.id) ? `${x.name}: 한 장은 남겨야 해서 고를 수 없어요` : `${x.name} 고르기`} title={locked.has(x.id) ? "한 장은 남겨야 해요" : null} onclick={() => flip(x.id)}><svg viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" stroke-width="3" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M5 12l5 5L20 7" /></svg></button>
  </div>{/snippet}

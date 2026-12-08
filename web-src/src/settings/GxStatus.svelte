<script>
  // 0.87.7 (앱 StatusScreen 과 같게): 서버 저장공간. 맨 위 요약 카드(전체 용량 · 종류별 막대 · 비율 칩 · 내역 펼치기),
  // 썸네일(다 만들었으면 한 줄), 폴더별 용량(큰 순, 눌러 펼침), 서버 캐시(접힘). 저절로 다시 묻지 않고 머리의 다시 받기로만
  import { FX_PLACE } from "../lib/core/folders.js";
  let { st, err } = $props();
  const fb = (n) => (n >= 1e12 ? (n / 1e12).toFixed(2) + " TB" : n >= 1e9 ? (n / 1e9).toFixed(1) + " GB" : n >= 1e6 ? Math.round(n / 1e6) + " MB" : Math.max(1, Math.round((n || 0) / 1e3)) + " KB");
  const num = (n) => (n || 0).toLocaleString("ko-KR");
  const KINDS = [
    ["photo", "사진", "#2563eb"],
    ["live", "라이브 포토", "#8b5cf6"],
    ["pano360", "360도", "#14b8a6"],
    ["raw", "RAW", "#ec4899"],
    ["video", "동영상", "#f59e0b"],
  ];
  const DER = [
    ["thumb", "썸네일", "#2563eb"],
    ["mid", "중간 크기", "#38bdf8"],
    ["preview", "큰 이미지", "#94a3b8"],
    ["poster", "동영상 표지", "#cbd5e1"],
  ];
  const ks = (o, k) => (o && o[k] && o[k].size) || 0;
  const kc = (o, k) => (o && o[k] && (o[k].count ?? o[k].total)) || 0;
  let open = $state.raw(new Set());
  const flip = (k) => {
    const s = new Set(open);
    s.has(k) ? s.delete(k) : s.add(k);
    open = s;
  };
  const kinds = $derived((st && st.kinds) || {});
  const kTot = $derived(KINDS.reduce((a, k) => a + ks(kinds, k[0]), 0));
  const shown = $derived(KINDS.filter((k) => kc(kinds, k[0]) > 0));
  const total = $derived((st && st.total) || 0);
  const done = $derived(Math.min((st && st.done) || 0, total));
  const srcs = $derived(st ? [...(st.sources || [])].sort((a, b) => (b.bytes || 0) - (a.bytes || 0)) : []);
  const sSum = $derived(Math.max(1, srcs.reduce((a, x) => a + (x.bytes || 0), 0)));
  const cache = $derived((st && st.bytes) || {});
  const cTot = $derived(DER.reduce((a, d) => a + ks(cache, d[0]), 0));
  const label = (x) => x.label || { homes: "개인 폴더", home: "개인 폴더", photo: "공유 폴더", shared: "공유 폴더" }[x.name] || x.name;
</script>

{#snippet stack(parts, tot, h)}<div class="st-stk" style:height="{h}px">{#each parts.filter((p) => p[1] > 0) as p, i (i)}<i style:flex-grow={p[1] / Math.max(1, tot)} style:background={p[0]}></i>{/each}{#if tot > parts.reduce((a, p) => a + p[1], 0)}<i style:flex-grow={(tot - parts.reduce((a, p) => a + p[1], 0)) / Math.max(1, tot)}></i>{/if}</div>{/snippet}
{#snippet leg(c, name, v)}<div class="st-leg"><i style:background={c}></i><span>{name}</span><em>{v}</em></div>{/snippet}
{#snippet chev(on)}<svg viewBox="0 0 24 24" width="20" height="20" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d={on ? "M6 15l6-6 6 6" : "M6 9l6 6 6-6"} /></svg>{/snippet}

{#if !st}<div class="gs-note">{err ? "상태를 불러오지 못했어요" : "확인하는 중…"}</div>
{:else}
  <div class="st-card">
    <div><b class="st-big">{kTot > 0 ? fb(kTot) : num(total) + "장"}</b><small>{`사진·동영상 ${num(total)}장`}</small></div>
    {#if kTot > 0}
      {@render stack(shown.map((k) => [k[2], ks(kinds, k[0])]), kTot, 12)}
      <div class="st-chips">{#each shown as k (k[0])}<span><i style:background={k[2]}></i>{`${k[1]} ${Math.floor((ks(kinds, k[0]) * 100) / kTot)}%`}</span>{/each}</div>
      <button type="button" class="st-link" onclick={() => flip("kinds")}>{open.has("kinds") ? "종류별 내역 접기" : "종류별 내역 보기"}</button>
      {#if open.has("kinds")}<div class="st-legs">{#each shown as k (k[0])}{@render leg(k[2], k[1], `${num(kc(kinds, k[0]))}장 · ${fb(ks(kinds, k[0]))}`)}{/each}</div>{/if}
    {/if}
  </div>
  {#if done >= total}<div class="st-ok"><svg viewBox="0 0 24 24" width="20" height="20" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M12 3a9 9 0 1 0 0 18 9 9 0 1 0 0-18zM8 12l3 3 5-6" /></svg>썸네일을 모두 만들었어요</div>
  {:else}<div class="st-prog"><div class="st-row"><span>썸네일 만드는 중</span><em>{`${num(done)} / ${num(total)}장`}</em></div><div class="st-bar"><i style:width="{total ? (done * 100) / total : 100}%"></i></div>{#if st.processing}<small>{`${st.processing} 처리 중`}</small>{/if}</div>{/if}
  {#if srcs.length}<div class="gs-sec"><span>폴더별 용량</span></div>{/if}
  {#each srcs as x, i (x.name + i)}{@const fk = x.kinds}{@const ft = fk ? KINDS.reduce((a, k) => a + ks(fk, k[0]), 0) : 0}{@const key = "f" + i}<button type="button" class="st-src" disabled={!(fk && ft > 0)} onclick={() => flip(key)}>
      <div class="st-row"><span class="st-sn"><b>{label(x)}</b><small>{`${num(x.total)}장` + ((x.done || 0) < (x.total || 0) ? ` · 썸네일 ${num(x.done)}장 만듦` : "")}{#if x.place && FX_PLACE[x.place]}{" · " + FX_PLACE[x.place].sub}{/if}</small></span><em>{fb(x.bytes || 0)}</em>{#if fk && ft > 0}{@render chev(open.has(key))}{/if}</div>
      {@render stack([["var(--bx-blue)", x.bytes || 0]], sSum, 6)}
      {#if open.has(key) && fk}<div class="st-legs">{#each KINDS.filter((k) => kc(fk, k[0]) > 0) as k (k[0])}{@render leg(k[2], k[1], `${num(kc(fk, k[0]))}장 · ${fb(ks(fk, k[0]))}`)}{/each}</div>{/if}
    </button>{/each}
  {#if cTot > 0}<hr class="st-hr" /><button type="button" class="st-src" onclick={() => flip("cache")}><div class="st-row"><span class="st-sn"><b>서버 캐시</b></span><em>{fb(cTot)}</em>{@render chev(open.has("cache"))}</div></button>
    {#if open.has("cache")}<div class="st-cache">{@render stack(DER.map((d) => [d[2], ks(cache, d[0])]), cTot, 8)}{#each DER.filter((d) => ks(cache, d[0]) > 0) as d (d[0])}{@render leg(d[2], d[1], `${num(cache[d[0]].count)}개 · ${fb(ks(cache, d[0]))}`)}{/each}<small>썸네일 등 서버가 만든 그림이에요. 서버 전체의 합계예요.</small></div>{/if}{/if}
  <p class="st-foot">용량은 앱이 색인한 사진·동영상 파일 크기의 합이에요.</p>
{/if}

<style>
  .st-card { display: flex; flex-direction: column; gap: 12px; margin: 8px 0; padding: 20px; border-radius: 12px; background: #ecebf3; }
  .st-big { display: block; font-size: 32px; font-weight: 500; line-height: 1.2; }
  .st-card small, .st-prog small, .st-cache small { font-size: 13px; color: var(--bx-t2); }
  .st-stk { display: flex; width: 100%; overflow: hidden; border-radius: 6px; background: var(--bx-line); }
  .st-stk i { display: block; flex-basis: 0; }
  .st-chips { display: flex; flex-wrap: wrap; gap: 6px 12px; font-size: 12px; color: var(--bx-t2); }
  .st-chips span { display: flex; align-items: center; gap: 6px; }
  .st-chips i, .st-leg i { width: 10px; height: 10px; border-radius: 50%; flex: none; }
  .st-link { align-self: flex-start; padding: 0; border: 0; background: none; color: var(--bx-blue); font: inherit; font-size: 13px; cursor: pointer; }
  .st-legs { display: flex; flex-direction: column; gap: 6px; padding-top: 4px; }
  .st-leg { display: flex; align-items: center; gap: 8px; font-size: 13px; }
  .st-leg span { flex: 1; }
  .st-leg em { font-style: normal; color: var(--bx-t2); }
  .st-ok { display: flex; align-items: center; gap: 8px; padding: 12px 4px; font-size: 14px; }
  .st-ok svg { color: var(--bx-blue); }
  .st-prog { display: flex; flex-direction: column; gap: 8px; padding: 12px 4px; }
  .st-bar { height: 4px; border-radius: 2px; background: var(--bx-line); overflow: hidden; }
  .st-bar i { display: block; height: 100%; background: var(--bx-blue); }
  .st-row { display: flex; align-items: center; gap: 4px; width: 100%; }
  .st-row > span:first-child { flex: 1; font-size: 15px; }
  .st-row em { font-style: normal; font-size: 14px; color: var(--bx-t1); }
  .st-src { display: flex; flex-direction: column; gap: 6px; width: 100%; padding: 10px 4px; border: 0; background: none; color: var(--bx-t1); font: inherit; text-align: left; cursor: pointer; }
  .st-src:disabled { cursor: default; color: var(--bx-t1); }
  .st-src svg { color: var(--bx-t2); }
  .st-sn { display: flex; flex-direction: column; min-width: 0; }
  .st-sn b { font-size: 15px; font-weight: 400; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .st-sn small { font-size: 12px; color: var(--bx-t2); }
  .st-hr { margin: 12px 0 0; border: 0; border-top: 1px solid var(--bx-line); }
  .st-cache { display: flex; flex-direction: column; gap: 6px; padding: 0 4px; }
  .st-foot { margin: 0; padding: 20px 4px; font-size: 12px; color: var(--bx-t2); }
  @media (prefers-color-scheme: dark) { :global(:root:not([data-theme="light"])) .st-card { background: #1d1c30; } }
  :global(:root[data-theme="dark"]) .st-card { background: #1d1c30; }
</style>

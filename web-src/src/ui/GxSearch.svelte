<script>
  // 공통 검색 창 (0.62.2): 모든 메뉴의 위쪽 알약 돋보기가 이 창 하나를 연다.
  // 검색어를 넣고 0.5초 동안 더 입력이 없으면, 맞는 것이 있는 분류만 아래에 추천으로 뜬다 (지역 · 태그 · 촬영 정보 · 폴더 · 사진 이름).
  // 추천을 누르면 그 분류의 결과로 들어간다. 지역은 지도의 나라 묶음(나의 발자취)과 같은 방식으로 센다.
  import { untrack } from "svelte";
  import { sh } from "../lib/core/shared.js";
  import { apiFetch } from "../lib/core/net.js";
  import { fxReg } from "../lib/core/folders.js";
  import { mxSc } from "../lib/core/map-data.js";
  import { mxCqLoad, mxCqCount, mxEn } from "../lib/core/map-country.js";
  import { mxCqPhotos } from "../lib/core/map-cq.js";
  import { closeOnBack } from "../lib/hooks.svelte.js";
  import GxIp from "./Thumb.svelte";
  import GxFavs from "./GxFavs.svelte";
  import EmptyArt from "./EmptyArt.svelte";
  import Viewer from "../viewer/Viewer.svelte";

  let { tz, onClose, onFolder, onRegion, hidden = false } = $props();
  // 0.63.0: 최근 검색어 (이 기기에만 저장, 최대 8개)
  const RK = "gx.sq";
  const recLoad = () => { try { const v = JSON.parse(localStorage.getItem(RK) || "[]"); return Array.isArray(v) ? v.filter((x) => typeof x === "string").slice(0, 8) : []; } catch { return []; } };
  let recent = $state.raw(recLoad());
  const recSave = (l) => { recent = l; try { localStorage.setItem(RK, JSON.stringify(l)); } catch { /* 저장 못 해도 화면은 그대로 */ } };
  const recAdd = (t) => { t = String(t || "").trim(); if (t) recSave([t, ...recent.filter((x) => x !== t)].slice(0, 8)); };
  const DELAY = 500;
  let q = $state("");
  let sug = $state.raw(null); // null: 아직 안 찾음, { pending, files, folders, regions, error }
  let mode = $state.raw(null); // null: 추천 목록, { kind: "photo"|"folder"|"region", region? }
  let rp = $state.raw(null); // 지역 사진: { items, busy, fail }
  let viewer = $state.raw(null);
  let curLive = null;
  let inp = $state(null);
  let reqN = 0;

  // 지역 색인: 나라 폴리곤 + 가 본 칸 수 세기. 창을 처음 쓸 때 한 번만 만든다 (이후 재사용)
  let idx = null;
  function regionIndex() {
    if (idx) return idx;
    const sc = mxSc !== "all" ? "?scope=" + encodeURIComponent(mxSc) : "";
    idx = Promise.all([mxCqLoad(), fetch("/api/map/visited-cells" + sc, { credentials: "same-origin" }).then((r) => (r.ok ? r.json() : Promise.reject(new Error("cells"))))])
      .then(([G2, v]) => new Promise((res) => mxCqCount(G2, v.cells || [], () => res({ G2, lvd: 90 / Math.pow(2, v.level || 13) }))))
      .catch(() => ((idx = null), null));
    return idx;
  }
  let tagIdx = null;
  const tagList = () => (tagIdx ||= apiFetch("/api/tags").then((r) => r.tags || []).catch(() => ((tagIdx = null), [])));
  // 0.62.8: 지도 데이터의 정식 이름(예: 중화인민공화국) 말고 흔히 부르는 이름으로도 찾는다
  const ALIAS = { CHN: ["중국", "차이나"], TWN: ["대만", "타이완", "타이뻬이"], PRK: ["북한", "조선"], KOR: ["한국", "남한", "코리아"], USA: ["미합중국", "아메리카", "usa"], GBR: ["uk", "잉글랜드", "영국"], AUS: ["호주"], TUR: ["튀르키예", "터키"], SWZ: ["스와질란드"], MKD: ["마케도니아"], MMR: ["버마"], VAT: ["바티칸"], COD: ["dr콩고"], CIV: ["아이보리코스트"], ARE: ["uae", "두바이", "아부다비"], CZE: ["체코", "체코공화국"], ZAF: ["남아공"], DOM: ["도미니카"], BIH: ["보스니아"], RUS: ["러시아", "소련"], HKG: ["홍콩"], MAC: ["마카오"], VNM: ["월남"], NLD: ["홀란드", "화란"], DEU: ["독일", "도이칠란트"], GEO: ["그루지야"] };
  const norm = (s) => String(s || "").toLowerCase().replace(/\s+/g, "");

  $effect(() => {
    inp && inp.focus();
  });
  $effect(() => {
    const t = q.trim();
    untrack(() => (mode = null));
    if (!t) {
      sug = null;
      return;
    }
    const my = ++reqN;
    const tm = setTimeout(() => {
      untrack(() => (sug = { pending: true, files: [], folders: [], regions: [], tags: [], exif: [] }));
      const p = new URLSearchParams({ q: t, scope: "all", kind: "all", limit: "100" });
      const a = apiFetch("/api/folders/search?" + p).catch(() => null);
      const b = regionIndex().then((x) => {
        if (!x) return [];
        const k = norm(t);
        return x.G2.c
          .filter((r) => r.n > 0 && (norm(r.f.properties.n).includes(k) || norm(mxEn(r.f.properties.id, "")).includes(k) || norm(r.f.properties.e).includes(k) || (ALIAS[r.f.properties.id] || []).some((a) => norm(a).includes(k))))
          .sort((m, n) => n.n - m.n)
          .slice(0, 3)
          .map((r) => ({ id: r.f.properties.id, name: r.f.properties.n, n: r.n, r, lvd: x.lvd }));
      });
      const c = tagList().then((l) => l.filter((x) => norm(x.name).includes(norm(t))).slice(0, 3));
      const d = apiFetch("/api/exif/suggest?" + new URLSearchParams({ q: t })).then((r) => r.values || []).catch(() => []);
      Promise.all([a, b, c, d]).then(([r, regions, tags, exif]) => {
        if (my !== reqN) return;
        if (r) fxReg(r.files);
        sug = { pending: false, error: !r, files: (r && r.files) || [], folders: (r && r.folders) || [], regions, tags, exif };
      });
    }, DELAY);
    return () => clearTimeout(tm);
  });
  closeOnBack(() => viewer != null, () => (viewer = null));
  closeOnBack(() => mode != null, () => ((mode = null), (rp = null)));
  closeOnBack(() => true, () => onClose());

  function pick(kind, region) {
    recAdd(q);
    if (kind === "region" && onRegion && onRegion(region)) return;
    mode = { kind, region };
    if (kind === "tag" || kind === "exif") {
      curLive && (curLive.on = false);
      const live = (curLive = { on: true });
      rp = { items: [], busy: true, live };
      apiFetch(kind === "tag" ? "/api/tags/items?limit=100&name=" + encodeURIComponent(region.name) : "/api/exif/items?limit=100&kind=" + region.kind + "&value=" + encodeURIComponent(region.value))
        .then((r) => {
          fxReg(r.items);
          if (rp && rp.live === live) rp = { items: r.items || [], busy: false, live };
        })
        .catch(() => rp && rp.live === live && (rp = { items: [], busy: false, live }));
      return;
    }
    if (kind !== "region") return;
    curLive && (curLive.on = false);
    const live = (curLive = { on: true, want: 300 });
    rp = { items: [], busy: true, live };
    mxCqPhotos({ ...region.r }, region.lvd, live, (items, _d, _t, end) => {
      if (rp && rp.live === live) rp = { items, busy: !end, live };
    });
  }
  $effect(() => () => curLive && (curLive.on = false));

  function open(items, ix, e) {
    const im = e && e.currentTarget && e.currentTarget.querySelector("img");
    if (e && e.currentTarget)
      sh.gxFrom = {
        id: items[ix].id,
        r: e.currentTarget.getBoundingClientRect(),
        s: im && im.complete && im.naturalWidth ? im.currentSrc || im.src : null,
        nw: im ? im.naturalWidth : 0,
        nh: im ? im.naturalHeight : 0,
      };
    viewer = { items, index: ix };
  }
  const D = {
    region: "M12 21s-7-6.2-7-11a7 7 0 1 1 14 0c0 4.8-7 11-7 11zM12 7.5a2.5 2.5 0 1 0 0 5 2.5 2.5 0 1 0 0-5z",
    tag: "M3 12V4h8l10 10-8 8L3 12zM7.5 7.3a1.2 1.2 0 1 0 0 2.4 1.2 1.2 0 1 0 0-2.4z",
    exif: "M4 8h3l1.5-2h7L17 8h3a1 1 0 0 1 1 1v9a1 1 0 0 1-1 1H4a1 1 0 0 1-1-1V9a1 1 0 0 1 1-1zM12 10a3.2 3.2 0 1 0 0 6.4 3.2 3.2 0 1 0 0-6.4z",
    folder: "M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z",
    search: "M11 4a7 7 0 1 0 0 14 7 7 0 1 0 0-14zM21 21l-4.3-4.3",
    photo: "M6 3h12a3 3 0 0 1 3 3v12a3 3 0 0 1-3 3H6a3 3 0 0 1-3-3V6a3 3 0 0 1 3-3zM9 7.5a1.5 1.5 0 1 0 0 3 1.5 1.5 0 1 0 0-3zM21 15l-5-5L5 21",
  };
  const none = $derived(sug && !sug.pending && !sug.error && !sug.regions.length && !sug.tags.length && !sug.exif.length && !sug.tags.length && !sug.exif.length && !sug.folders.length && !sug.files.length);
</script>

{#snippet ico(k, s = 22)}<svg viewBox="0 0 24 24" width={s} height={s} fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d={D[k]} /></svg>{/snippet}

<div class="ps-root" role="dialog" aria-label="검색" style={hidden ? "display:none" : undefined}>
  <div class="ps-bar">
    <button type="button" class="fx-ib" aria-label="검색 닫기" onclick={() => history.back()}>
      <svg viewBox="0 0 24 24" width="22" height="22" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M15 5l-7 7 7 7" /></svg>
    </button>
    <input bind:this={inp} bind:value={q} type="search" placeholder="지역, 폴더, 사진 이름 검색" aria-label="검색어" enterkeyhint="search" onkeydown={(e) => e.key === "Enter" && e.currentTarget.blur()} />
  </div>
  <div class="ps-body" class:ps-gm={mode && mode.kind !== "photo" && mode.kind !== "folder" && rp && rp.items.length}>
    {#if mode}
      <div class="ps-chip">{@render ico(mode.kind, 16)}<span>{mode.kind === "region" ? mode.region.name : mode.kind === "tag" ? "#" + mode.region.name : mode.kind === "exif" ? mode.region.value : q.trim()}</span></div>
      {#if mode.kind === "photo"}
        {#each sug.files as it, ix (it.id)}
          <div class="fx-sr">
            <button type="button" class="fx-srmain" onclick={(e) => (recAdd(q), open(sug.files, ix, e))} aria-label={it.name}>
              <span class="fx-th"><GxIp item={it} size={160} compact={true} /></span>
              <span class="fx-meta"><b class="fx-name">{it.name}</b><span class="fx-sub">{[it.type === "video" ? "동영상" : "사진", ...(it.path || [])].join(" · ")}</span></span>
            </button>
            {#if onFolder}
              <button type="button" class="fx-go" aria-label="이 파일이 있는 폴더로 이동" onclick={() => onFolder(it.folder_id)}>
                <svg viewBox="0 0 24 24" width="18" height="18" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M9 5l7 7-7 7" /></svg>
              </button>
            {/if}
          </div>
        {/each}
      {:else if mode.kind === "folder"}
        {#each sug.folders as f (f.id)}
          <button type="button" class="fx-sr" onclick={() => (recAdd(q), onFolder && onFolder(f.id))}>
            <span class="fx-ficon">{@render ico("folder", 24)}</span>
            <span class="fx-meta"><b class="fx-name">{f.name}</b><span class="fx-sub">{["폴더", ...(f.path || [])].join(" · ") + (f.total ? ` · ${Number(f.total.files).toLocaleString("ko-KR")}개` : "")}</span></span>
          </button>
        {/each}
      {:else if rp}
        {#if !rp.items.length}
          <p class="ps-note">{rp.busy ? "사진을 찾는 중이에요…" : "사진을 찾지 못했어요"}</p>
        {:else}
          <div class="ps-gwrap"><GxFavs inline={true} {tz} topPad={0} items0={rp.items} busy0={rp.busy} onMore0={() => rp.live && rp.live.want != null && (rp.live.want += 300)} /></div>
          {#if rp.busy}<p class="ps-note">{`${rp.items.length.toLocaleString("ko-KR")}장 · 더 찾는 중…`}</p>{/if}
        {/if}
      {/if}
    {:else if !sug}
      {#if recent.length}
        <div class="ps-rh"><span>최근 검색어</span><button type="button" onclick={() => recSave([])}>모두 지우기</button></div>
        {#each recent as t (t)}
          <div class="ps-rr"><button type="button" class="ps-rq" onclick={() => (q = t)}>{@render ico("search", 18)}<span>{t}</span></button><button type="button" class="ps-rx" aria-label={t + " 지우기"} onclick={() => recSave(recent.filter((x) => x !== t))}><svg viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" aria-hidden="true"><path d="M6 6l12 12M18 6L6 18"/></svg></button></div>
        {/each}
      {:else}
        <EmptyArt kind="search" text="지역, 폴더, 사진 이름으로 찾아요" />
      {/if}
    {:else if sug.error && !sug.regions.length && !sug.tags.length && !sug.exif.length}
      <EmptyArt kind="search" text="검색하지 못했어요" sub="잠시 뒤 다시 시도해 주세요" />
    {:else if none}
      <EmptyArt kind="search" text={`'${q.trim()}'에 맞는 것이 없어요`} />
    {:else if sug.pending}
      <p class="ps-note">찾는 중이에요…</p>
    {:else}
      {#each sug.regions as r (r.id)}
        <button type="button" class="ps-sg" onclick={() => pick("region", r)}>{@render ico("region")}<b>{r.name}</b><em>지역</em><small>{`${r.n.toLocaleString("ko-KR")}곳`}</small></button>
      {/each}
      {#each sug.tags as t (t.name)}
        <button type="button" class="ps-sg" onclick={() => pick("tag", t)}>{@render ico("tag")}<b>{"#" + t.name}</b><em>태그</em><small>{`${Number(t.count).toLocaleString("ko-KR")}개`}</small></button>
      {/each}
      {#each sug.exif as x (x.kind + x.value)}
        <button type="button" class="ps-sg" onclick={() => pick("exif", x)}>{@render ico("exif")}<b>{x.value}</b><em>{x.kind === "make" ? "카메라 제조사" : x.kind === "lens" ? "렌즈" : "카메라 바디"}</em><small>{`${Number(x.count).toLocaleString("ko-KR")}장`}</small></button>
      {/each}
      {#if sug.folders.length}
        <button type="button" class="ps-sg" onclick={() => pick("folder")}>{@render ico("folder")}<b>{q.trim()}</b><em>폴더 이름</em></button>
      {/if}
      {#if sug.files.length}
        <button type="button" class="ps-sg" onclick={() => pick("photo")}>{@render ico("photo")}<b>{q.trim()}</b><em>사진 이름</em></button>
      {/if}
    {/if}
  </div>
  {#if viewer && viewer.items[viewer.index]}
    <Viewer items={viewer.items} index={viewer.index} timeZone={tz} onIndexChange={(i) => (viewer = { ...viewer, index: i })} onClose={() => (viewer = null)} />
  {/if}
</div>

<style>
  .ps-root {
    position: fixed;
    inset: 0;
    z-index: 40;
    display: flex;
    flex-direction: column;
    background: var(--bx-canvas, #fff);
    color: var(--bx-t1, #111);
    padding-top: env(safe-area-inset-top);
  }
  .ps-bar {
    flex: none;
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 8px 10px;
  }
  .ps-bar input {
    flex: 1;
    min-width: 0;
    height: 44px;
    border: 0;
    border-radius: 999px;
    padding: 0 16px;
    font: inherit;
    font-size: 16px;
    color: inherit;
    background: var(--bx-subtle, #f1f3f5);
    outline: none;
  }
  .ps-body {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    padding: 4px 12px calc(24px + env(safe-area-inset-bottom));
  }
  .ps-body.ps-gm {
    display: flex;
    flex-direction: column;
    overflow: hidden;
    padding: 4px 0 0;
  }
  .ps-body.ps-gm .ps-chip {
    align-self: flex-start;
    margin-left: 12px;
  }
  .ps-gwrap {
    position: relative;
    flex: 1;
    min-height: 0;
  }
  .ps-rh {
    display: flex;
    justify-content: space-between;
    align-items: center;
    padding: 8px 2px;
    font-size: 13px;
    color: var(--bx-t3, #6b7280);
  }
  .ps-rh button {
    border: 0;
    background: none;
    color: inherit;
    font: inherit;
    cursor: pointer;
  }
  .ps-rr {
    display: flex;
    align-items: center;
    border-bottom: 1px solid var(--bx-line, #f1f3f5);
  }
  .ps-rq {
    flex: 1;
    min-width: 0;
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 13px 2px;
    border: 0;
    background: none;
    color: inherit;
    font-size: 16px;
    text-align: left;
    cursor: pointer;
  }
  .ps-rq span {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .ps-rx {
    flex: none;
    width: 40px;
    height: 40px;
    border: 0;
    background: none;
    color: var(--bx-t3, #6b7280);
    cursor: pointer;
  }
  .ps-sg {
    display: flex;
    align-items: center;
    gap: 14px;
    width: 100%;
    border: 0;
    background: none;
    color: inherit;
    font: inherit;
    font-size: 16px;
    text-align: left;
    padding: 14px 6px;
    border-bottom: 1px solid var(--bx-line2, #e5e7eb);
    cursor: pointer;
  }
  .ps-sg :global(svg) {
    color: var(--bx-t2, #495057);
    flex: none;
  }
  .ps-sg b {
    font-weight: 500;
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .ps-sg em {
    flex: none;
    font-style: normal;
    font-size: 11px;
    color: var(--bx-t3, #868e96);
    background: var(--bx-subtle, #f1f3f5);
    border-radius: 999px;
    padding: 2px 8px;
  }
  .ps-sg small {
    flex: none;
    min-width: 3.2em;
    text-align: right;
    color: var(--bx-t3, #868e96);
    font-size: 12px;
  }
  .ps-chip {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    margin: 4px 0 10px;
    padding: 6px 12px;
    border-radius: 999px;
    background: var(--bx-subtle, #f1f3f5);
    font-size: 14px;
  }
  .ps-note {
    color: var(--bx-t3, #868e96);
    font-size: 13px;
    text-align: center;
    margin: 16px 0;
  }
  .ps-grid {
    display: grid;
    grid-template-columns: repeat(3, minmax(0, 1fr));
    gap: 2px;
    margin: 0 -12px;
  }
  .ps-cell {
    position: relative;
    display: block;
    aspect-ratio: 1;
    border: 0;
    padding: 0;
    overflow: hidden;
    background: var(--bx-line, #e5e7eb);
    cursor: pointer;
  }
</style>

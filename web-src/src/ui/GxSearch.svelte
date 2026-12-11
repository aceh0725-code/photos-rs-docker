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
  import { notice } from "../lib/snack.js";
  import GxIp from "./Thumb.svelte";
  import GxFavs from "./GxFavs.svelte";
  import EmptyArt from "./EmptyArt.svelte";
  import Viewer from "../viewer/Viewer.svelte";
  import { axApi } from "../lib/core/albums.js";
  import { rcMem, rcLoad, rcSave, rcScope, dsumNow, dsumFetch } from "../lib/core/discover.js";

  let { tz, onClose, onFolder, onMap, scope, hidden = false } = $props();
  // 0.87.5 (앱과 같게): 검색어가 없을 때 기록 · 종류별(장소 + 동영상 등) · 연도별 · 태그. 모두 색인(DB)만 읽는다
  const sk = untrack(() => rcScope(scope)); // 검색 창이 열려 있는 동안의 보기 범위
  let recs = $state.raw((rcMem.cards && rcMem.key === sk ? rcMem.cards : (rcLoad(sk) || {}).cards) || []);
  let sum = $state.raw(dsumNow(sk));
  let lst = $state.raw(null); // { title, src }: 기록·종류·연도 사진
  $effect(() => {
    let dead = false;
    axApi("/api/discover/records?scope=" + encodeURIComponent(sk)).then((r) => {
      rcMem.cards = r.cards; rcMem.key = sk; rcMem.at = Date.now(); rcSave(sk, r);
      if (!dead) recs = r.cards || [];
    }, () => {});
    const stop = dsumFetch(sk, (v) => (sum = v));
    return () => { dead = true; stop(); };
  });
  const KN = { video: "동영상", live: "모션·라이브 포토", pano: "360°", raw: "RAW" };
  const sq = "scope=" + encodeURIComponent(sk);
  const nf = (n) => Number(n || 0).toLocaleString("ko-KR");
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
  closeOnBack(() => lst != null, () => (lst = null));
  closeOnBack(() => true, () => onClose());

  // 0.87.7 (앱과 같게): 지역 · 태그 · 촬영 정보를 누르면 "← 이름" 화면(태그는 ⋮ 이름 바꾸기 · 태그 지우기)에 사진 격자
  let ddOpen = $state(false);
  closeOnBack(() => ddOpen, () => (ddOpen = false));
  const detailTitle = $derived(lst && !q.trim() ? lst.title : mode ? (mode.kind === "tag" ? "#" + mode.region.name : mode.kind === "exif" ? (mode.region.label ? `${mode.region.label} (${mode.region.value})` : mode.region.value) : mode.region.name) : "");
  function tagMenu(act) {
    ddOpen = false;
    const name = mode.region.name;
    if (act === "rename") sh.GxFt.renameTag(name, (v) => { tagIdx = null; pick("tag", { ...mode.region, name: v }); });
    else sh.GxFt.deleteTag(name, () => { tagIdx = null; sum = { ...sum, tags: (sum.tags || []).filter((t) => t.name !== name) }; history.back(); });
  }
  function pick(kind, region) {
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
    map: "M9 4 3 6v14l6-2 6 2 6-2V4l-6 2-6-2zM9 4v14M15 6v14",
    kind: "M12 3 7 11h10zM17.5 14a3.5 3.5 0 1 0 0 7 3.5 3.5 0 0 0 0-7zM3 14h7v7H3z",
    phone: "M8 2h8a2 2 0 0 1 2 2v16a2 2 0 0 1-2 2H8a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2zM11 18h2",
    spark: "M12 3l1.8 5.2L19 10l-5.2 1.8L12 17l-1.8-5.2L5 10l5.2-1.8zM19 15l.8 2.2L22 18l-2.2.8L19 21l-.8-2.2L16 18l2.2-.8z",
  };
  const none = $derived(sug && !sug.pending && !sug.error && !sug.regions.length && !sug.tags.length && !sug.exif.length && !sug.tags.length && !sug.exif.length && !sug.folders.length && !sug.files.length);
</script>

{#snippet ico(k, s = 22)}<svg viewBox="0 0 24 24" width={s} height={s} fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d={D[k]} /></svg>{/snippet}

<div class="ps-root" role="dialog" aria-label="검색" style={hidden ? "display:none" : undefined}>
  {#if detailTitle}
  <div class="ps-top">
    <button type="button" class="ps-tb" aria-label="뒤로" onclick={() => history.back()}><svg viewBox="0 0 24 24" width="24" height="24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M19 12H5M12 19l-7-7 7-7" /></svg></button>
    <b>{detailTitle}</b>
    {#if mode && mode.kind === "tag"}<button type="button" class="ps-tb" aria-label="더보기" onclick={() => (ddOpen = true)}><svg viewBox="0 0 24 24" width="22" height="22" fill="none" stroke="currentColor" stroke-width="2.6" stroke-linecap="round" aria-hidden="true"><path d="M12 5h.01M12 12h.01M12 19h.01" /></svg></button>{/if}
  </div>
  {#if ddOpen}<button type="button" class="pt-ddx" aria-label="닫기" onclick={() => (ddOpen = false)}></button><div class="pt-dd ax-dd" role="menu"><button type="button" role="menuitem" onclick={() => tagMenu("rename")}>이름 바꾸기</button><button type="button" role="menuitem" onclick={() => tagMenu("delete")}>태그 지우기</button></div>{/if}
  {/if}
  <div class="ps-bar" hidden={!!detailTitle}>
    <label class="ps-field">
      <button type="button" class="ps-fb" aria-label="뒤로" onclick={() => history.back()}>
        <svg viewBox="0 0 24 24" width="20" height="20" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M15 5l-7 7 7 7" /></svg>
      </button>
      <input bind:this={inp} bind:value={q} type="text" placeholder="지역, 폴더, 태그, 사진 검색" aria-label="검색어" enterkeyhint="search" onkeydown={(e) => e.key === "Enter" && e.currentTarget.blur()} />
      {#if q}<button type="button" class="ps-fb" aria-label="지우기" onclick={() => ((q = ""), inp && inp.focus())}><svg viewBox="0 0 24 24" width="20" height="20" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" aria-hidden="true"><path d="M6 6l12 12M18 6L6 18" /></svg></button>{/if}
    </label>
  </div>
  <div class="ps-body" class:ps-gm={(lst && !q.trim()) || (mode && rp && rp.items.length)}>
    {#if lst && !q.trim()}
      <div class="ps-gwrap">{#key lst.src}<GxFavs inline={true} days={true} {tz} topPad={0} src={lst.src} title={lst.title} />{/key}</div>
    {:else if mode}
      {#if rp}
        {#if !rp.items.length}
          <p class="ps-note">{rp.busy ? "사진을 찾는 중이에요…" : "사진을 찾지 못했어요"}</p>
        {:else}
          <div class="ps-gwrap"><GxFavs inline={true} days={true} {tz} topPad={0} items0={rp.items} busy0={rp.busy} onMore0={() => rp.live && rp.live.want != null && (rp.live.want += 300)} /></div>
          {#if rp.busy}<p class="ps-note">{`${rp.items.length.toLocaleString("ko-KR")}장 · 더 찾는 중…`}</p>{/if}
        {/if}
      {/if}
    {:else if !sug}
      <button type="button" class="ps-ln" onclick={() => notice("이 기기의 사진은 안드로이드 앱에서 볼 수 있어요")}>{@render ico("phone")}<span><b>이 기기의 사진</b><small>휴대폰에 있는 사진과 아직 올리지 않은 사진</small></span></button>
      <button type="button" class="ps-ln" onclick={() => notice("개발 중입니다")}>{@render ico("spark")}<span><b>AI에게 물어보기</b></span></button>
      {#if recs.length}
        <h3 class="ps-h">기록</h3>
        <div class="ps-hs">{#each recs as c (c.kind)}<button type="button" class="ps-rc" onclick={() => (lst = { title: c.headline || c.title, src: `/api/discover/records/${encodeURIComponent(c.kind)}/photos?${sq}&` })}>{#if c.cover}<GxIp item={c.cover} size={480} />{/if}<i aria-hidden="true"></i><b>{c.headline || c.title}</b></button>{/each}</div>
      {/if}
      {#if sum.home && (sum.home.kinds || []).length}<h3 class="ps-h">종류별</h3>{/if}
      <button type="button" class="ps-ln" onclick={() => onMap && onMap()}>{@render ico("map")}<span><b>장소</b></span></button>
      {#each (sum.home && sum.home.kinds) || [] as x (x.k)}
        <button type="button" class="ps-ln" onclick={() => (lst = { title: KN[x.k] || x.k, src: `/api/discover/items?k=${encodeURIComponent(x.k)}&${sq}&` })}>{@render ico("kind")}<span><b>{KN[x.k] || x.k}</b><small>{nf(x.n) + "장"}</small></span></button>
      {/each}
      {#if sum.home && (sum.home.years || []).length}
        <h3 class="ps-h">연도별</h3>
        <div class="ps-hs">{#each sum.home.years as x (x.y)}<button type="button" class="ps-yr" onclick={() => (lst = { title: x.y + "년", src: `/api/discover/items?k=y${x.y}&${sq}&` })}><span class="ps-yc">{#if x.cover}<GxIp item={x.cover} size={480} />{/if}</span><b>{x.y + "년"}</b><small>{nf(x.n) + "장"}</small></button>{/each}</div>
      {/if}
      {#if (sum.tags || []).length}
        <h3 class="ps-h">태그</h3>
        {#each sum.tags as t (t.name)}
          <button type="button" class="ps-ln" onclick={() => pick("tag", t)}>{@render ico("tag")}<span><b>{t.name}</b><small>{nf(t.count) + "장"}</small></span></button>
        {/each}
      {/if}
    {:else if sug.error && !sug.regions.length && !sug.tags.length && !sug.exif.length}
      <EmptyArt kind="search" text="검색하지 못했어요" sub="잠시 뒤 다시 시도해 주세요" />
    {:else if none}
      <EmptyArt kind="search" text={`'${q.trim()}'에 맞는 것이 없어요`} />
    {:else if sug.pending}
      <p class="ps-note">검색 중…</p>
    {:else}
      {#each sug.regions as r (r.id)}
        <button type="button" class="ps-ln" onclick={() => pick("region", r)}>{@render ico("region")}<span><b>{r.name}</b><small>{`지역 · ${nf(r.n)}장`}</small></span></button>
      {/each}
      {#each sug.tags as t (t.name)}
        <button type="button" class="ps-ln" onclick={() => pick("tag", t)}>{@render ico("tag")}<span><b>{t.name}</b><small>{`태그 · ${nf(t.count)}장`}</small></span></button>
      {/each}
      {#each sug.exif as x (x.kind + x.value)}
        <button type="button" class="ps-ln" onclick={() => pick("exif", x)}>{@render ico("exif")}<span><b>{x.label ? `${x.label} (${x.value})` : x.value}</b><small>{`${{ make: "제조사", model: "기기", lens: "렌즈" }[x.kind] || "촬영 정보"} · ${nf(x.count)}장`}</small></span></button>
      {/each}
      {#each sug.folders as f (f.id)}
        <button type="button" class="ps-ln" onclick={() => onFolder && onFolder(f.id)}>{@render ico("folder")}<span><b>{f.name}</b>{#if (f.path || []).length}<small>{f.path.join(" / ")}</small>{/if}</span></button>
      {/each}
      {#if sug.files.length}
        <div class="ps-fg">{#each sug.files as it, ix (it.id)}<button type="button" class="ps-fc" aria-label={it.name} onclick={(e) => open(sug.files, ix, e)}><GxIp item={it} size={480} /></button>{/each}</div>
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
  /* 0.87.5 (앱과 같게): 연한 남색 입력칸(모서리 10) 안에 ‹ 와 지우기 */
  .ps-bar {
    padding: 12px;
  }
  .ps-field {
    flex: 1;
    min-width: 0;
    display: flex;
    align-items: center;
    height: 56px;
    border-radius: 10px;
    background: #ecebf3;
  }
  :global(:root[data-theme="dark"]) .ps-field {
    background: #1d1c30;
  }
  @media (prefers-color-scheme: dark) {
    :global(:root:not([data-theme="light"])) .ps-field {
      background: #1d1c30;
    }
  }
  .ps-field input {
    flex: 1;
    min-width: 0;
    height: 100%;
    border: 0;
    padding: 0 4px;
    font: inherit;
    font-size: 16px;
    color: inherit;
    background: none;
    outline: none;
  }
  .ps-fb {
    flex: none;
    width: 48px;
    height: 48px;
    border: 0;
    background: none;
    color: inherit;
    display: flex;
    align-items: center;
    justify-content: center;
    cursor: pointer;
  }
  .ps-h {
    margin: 0;
    padding: 18px 4px 6px;
    font-size: 15px;
    font-weight: 700;
  }
  .ps-hs {
    display: flex;
    gap: 8px;
    overflow-x: auto;
    margin: 0 -12px;
    padding: 8px 16px;
    scrollbar-width: none;
  }
  .ps-rc {
    position: relative;
    flex: none;
    width: 136px;
    height: 188px;
    border: 0;
    padding: 0;
    border-radius: 10px;
    overflow: hidden;
    background: #ecebf3;
    cursor: pointer;
  }
  .ps-rc :global(img) {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }
  .ps-rc i {
    position: absolute;
    inset: 0;
    background: linear-gradient(transparent 50%, rgba(0, 0, 0, 0.7));
  }
  .ps-rc b {
    position: absolute;
    left: 16px;
    right: 12px;
    bottom: 16px;
    color: #fff;
    font-size: 14px;
    font-weight: 500;
    text-align: left;
    line-height: 1.3;
  }
  .ps-ln {
    display: flex;
    align-items: center;
    gap: 20px;
    width: calc(100% + 24px);
    margin: 0 -12px;
    min-height: 56px;
    padding: 8px 16px 8px 20px;
    border: 0;
    background: none;
    color: inherit;
    font: inherit;
    text-align: left;
    cursor: pointer;
  }
  .ps-ln > span {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .ps-ln b {
    font-size: 16px;
    font-weight: 400;
  }
  .ps-ln small {
    font-size: 13px;
    color: var(--bx-t2, #6b7280);
  }
  .ps-yr {
    flex: none;
    width: 140px;
    border: 0;
    padding: 0;
    background: none;
    color: inherit;
    font: inherit;
    text-align: left;
    cursor: pointer;
  }
  .ps-yc {
    display: block;
    aspect-ratio: 1;
    border-radius: 6px;
    overflow: hidden;
    background: #ecebf3;
  }
  .ps-yc :global(img) {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }
  .ps-yr b {
    display: block;
    padding: 6px 6px 0;
    font-size: 14px;
    font-weight: 500;
  }
  .ps-yr small {
    display: block;
    padding: 0 6px;
    font-size: 12px;
    color: var(--bx-t2, #6b7280);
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
  .ps-gwrap {
    position: relative;
    flex: 1;
    min-height: 0;
  }
  .ps-top { flex: none; display: flex; align-items: center; gap: 8px; height: 56px; padding: env(safe-area-inset-top) 4px 0; box-sizing: content-box; }
  .ps-top b { flex: 1; min-width: 0; font-size: 20px; font-weight: 500; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .ps-tb { flex: none; display: flex; align-items: center; justify-content: center; width: 48px; height: 48px; border: 0; background: none; color: inherit; cursor: pointer; }
  .ps-bar[hidden] { display: none; }
  .ps-fg { display: grid; grid-template-columns: repeat(3, minmax(0, 1fr)); gap: 2px; margin: 8px -12px 0; }
  .ps-fc { position: relative; aspect-ratio: 1; padding: 0; border: 0; background: var(--bx-subtle); overflow: hidden; cursor: pointer; }
  .ps-fc :global(img) { width: 100%; height: 100%; object-fit: cover; }
  .ps-note {
    color: var(--bx-t3, #868e96);
    font-size: 13px;
    text-align: center;
    margin: 16px 0;
  }
</style>

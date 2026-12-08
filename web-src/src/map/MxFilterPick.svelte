<script>
  // 0.88.8 (앱 0.21.20 과 같게): 지도 태그·앨범별 보기의 고르기 시트. 아래에서 반쯤 올라오고 끌어 올리면 커진다.
  // 고르면 onPick({ q, k, label }), 바깥을 누르거나 끌어 내리면 onClose. cur = 지금 거르기(없으면 null)
  import { scoped } from "../lib/core/net.js";
  import Icon from "../ui/Icon.svelte";
  import Thumb from "../ui/Thumb.svelte";
  import Portal from "../ui/Portal.svelte";
  let { cur = null, onPick, onClose } = $props();
  let tags = $state.raw(null),
    albums = $state.raw(null),
    err = $state(false);
  const get = (u) => fetch(scoped(u), { credentials: "same-origin" }).then((r) => (r.ok ? r.json() : Promise.reject(r)));
  get("/api/tags").then((d) => (tags = (d.tags || []).slice().sort((a, b) => (b.count || 0) - (a.count || 0))), () => (err = true));
  get("/api/albums").then((d) => (albums = d.albums || []), () => (err = true));
  const num = (x) => (x || 0).toLocaleString("ko-KR");
  // 처음 탭: 지금 거르기가 앨범이면 앨범, 아니면 태그. 태그가 없고 앨범만 있으면 앨범
  // svelte-ignore state_referenced_locally
  let albumTab = $state(cur != null && cur.q.album != null),
    autoTab = false,
    find = $state("");
  $effect(() => {
    if (autoTab || tags == null || albums == null) return;
    autoTab = true;
    !tags.length && albums.length && (albumTab = true);
  });
  const list = $derived((albumTab ? albums : tags) || []);
  const q = $derived(find.trim().toLowerCase());
  const shown = $derived(q ? list.filter((o) => String(o.name || "").toLowerCase().includes(q)) : list);
  const tab = (a) => {
    albumTab = a;
    find = "";
  };
  // 높이: 처음은 화면의 55%, 끌어 올리면 92%, 처음 높이의 60% 아래로 끌어 내리면 닫는다
  const vh = () => window.innerHeight;
  let h = $state(Math.round(vh() * 0.55)),
    drag = $state.raw(null);
  function down(e) {
    if (e.button) return;
    drag = { y: e.clientY, h, id: e.pointerId };
    e.currentTarget.setPointerCapture(e.pointerId);
  }
  function move(e) {
    if (!drag || e.pointerId !== drag.id) return;
    h = Math.max(80, Math.min(Math.round(vh() * 0.92), drag.h + drag.y - e.clientY));
  }
  function up(e) {
    if (!drag || e.pointerId !== drag.id) return;
    const lo = vh() * 0.55;
    drag = null;
    if (h < lo * 0.6) return void onClose();
    h = Math.round(h > lo * 1.2 ? vh() * 0.92 : lo);
  }
</script>

{#snippet ico(d, s = 18)}<svg viewBox="0 0 24 24" width={s} height={s} fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path {d}></path></svg>{/snippet}
{#snippet tagI(s)}{@render ico("M3 12V4a1 1 0 0 1 1-1h8l9 9-9 9-9-9zM7.5 7.5h.01", s)}{/snippet}
<Portal>
<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
<div class="mx-fsh-back" onclick={onClose}></div>
<div class="mx-fsh" role="dialog" aria-label="지도에 볼 사진" style:height={h + "px"} class:mx-fsh-drag={drag}>
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div class="mx-fsh-grip" onpointerdown={down} onpointermove={move} onpointerup={up} onpointercancel={up}><i></i></div>
  <div class="mx-fsh-in">
    <h3>지도에 볼 사진</h3>
    <p class="mx-fsh-sub">고른 것의 사진만 지도에 보여요</p>
    <div class="mx-fsh-tabs">
      <button type="button" class:on={!albumTab} onclick={() => tab(false)}>{@render tagI(18)}태그 {num(tags ? tags.length : 0)}</button>
      <button type="button" class:on={albumTab} onclick={() => tab(true)}><Icon k="album" size={18} />앨범 {num(albums ? albums.length : 0)}</button>
    </div>
    {#if list.length > 12}<label class="mx-fsh-find">{@render ico("M11 18a7 7 0 1 1 0-14 7 7 0 0 1 0 14zM21 21l-5-5", 20)}<input type="search" bind:value={find} placeholder={albumTab ? "앨범 찾기" : "태그 찾기"} /></label>{/if}
    {#if tags == null && albums == null}<div class="mx-fsh-m">{err ? "불러오지 못했어요" : "불러오는 중…"}</div>
    {:else if !shown.length}<div class="mx-fsh-m">{albumTab ? (q ? "찾는 앨범이 없어요" : "앨범이 아직 없어요") : q ? "찾는 태그가 없어요" : "태그를 붙인 사진이 아직 없어요"}</div>
    {:else if !albumTab}<div class="mx-fsh-tags">
        {#each shown as t (t.name)}{@const on = cur != null && cur.q.tag === t.name}<button type="button" class:on onclick={() => onPick({ q: { tag: t.name }, k: "t:" + t.name, label: "#" + t.name })}>{#if on}{@render ico("M5 12l5 5L20 7", 16)}{/if}<span>{t.name}</span><small>{num(t.count)}</small></button>{/each}
      </div>
    {:else}<div class="mx-fsh-albs">
        {#each shown as a (a.id)}{@const on = cur != null && cur.q.album === a.id}<button type="button" class:on onclick={() => onPick({ q: { album: a.id }, k: "a:" + a.id, label: a.name })}><span class="mx-fsh-cv">{#if a.cover}<Thumb item={a.cover} size={480} />{:else}<Icon k="album" size={34} />{/if}</span><b>{a.name}</b><small>{num(a.count)}장</small></button>{/each}
      </div>{/if}
  </div>
</div>
</Portal>

<script>
  // 0.88.5: 지도 태그·앨범별 보기의 고르기 창 (앱 MapFilterPicker 와 같게). 고르면 onPick({ q, k, label }), 닫으면 onClose
  import { scoped } from "../lib/core/net.js";
  let { onPick, onClose } = $props();
  let tags = $state.raw(null),
    albums = $state.raw(null),
    err = $state(false);
  const get = (u) => fetch(scoped(u), { credentials: "same-origin" }).then((r) => (r.ok ? r.json() : Promise.reject(r)));
  get("/api/tags").then((d) => (tags = d.tags || []), () => (err = true));
  get("/api/albums").then((d) => (albums = d.albums || []), () => (err = true));
  const n = (x) => (x || 0).toLocaleString("ko-KR") + "장";
  const ready = $derived(tags != null || albums != null);
  const none = $derived(tags != null && albums != null && !tags.length && !albums.length);
</script>

{#snippet ico(d)}<svg viewBox="0 0 24 24" width="22" height="22" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path {d}></path></svg>{/snippet}
<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
<div class="gs-dlgback" onclick={onClose}>
  <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
  <div class="gs-dlg mx-fdlg" role="dialog" tabindex="-1" aria-label="태그·앨범 고르기" onclick={(e) => e.stopPropagation()}>
    <p>태그·앨범 고르기</p>
    {#if !ready}<div class="mx-fdlg-m">{err ? "불러오지 못했어요" : "불러오는 중…"}</div>
    {:else if none}<div class="mx-fdlg-m">태그나 앨범이 아직 없어요</div>
    {:else}<div class="mx-fdlg-l">
        {#if tags && tags.length}<h4>태그</h4>{/if}
        {#each tags || [] as t (t.name)}<button type="button" onclick={() => onPick({ q: { tag: t.name }, k: "t:" + t.name, label: "#" + t.name })}>{@render ico("M3 12V4a1 1 0 0 1 1-1h8l9 9-9 9-9-9zM7.5 7.5h.01")}<span><b>#{t.name}</b><small>{n(t.count)}</small></span></button>{/each}
        {#if albums && albums.length}<h4>앨범</h4>{/if}
        {#each albums || [] as a (a.id)}<button type="button" onclick={() => onPick({ q: { album: a.id }, k: "a:" + a.id, label: a.name })}>{@render ico("M4 4h16v16H4zM9 4v7l2.5-1.5L14 11V4")}<span><b>{a.name}</b><small>{n(a.count)}</small></span></button>{/each}
      </div>{/if}
    <div class="mx-fdlg-b"><button type="button" onclick={onClose}>취소</button></div>
  </div>
</div>

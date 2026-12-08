<script>
  // 0.88.9 (앱 0.21.22 PlaceSearch 와 같게): 지도 장소 찾기. 검색어만 OpenStreetMap Nominatim 에 보낸다 (쿠키·자격 증명 없이).
  // Nominatim 이용 규칙대로 글자마다 찾지 않고 엔터(검색)로만, 1초에 한 번까지. 고르면 onPick({ name, lat, lon, box: [남, 북, 서, 동] | null })
  import Portal from "../ui/Portal.svelte";
  let { onPick, onClose } = $props();
  let q = $state(""),
    found = $state.raw(null),
    busy = $state(false),
    error = $state(false),
    last = 0;
  function go(e) {
    e.preventDefault();
    const s = q.trim();
    if (!s || busy || Date.now() - last < 1000) return;
    last = Date.now();
    busy = true;
    error = false;
    const lang = (navigator.language || "ko").split("-")[0] || "ko";
    fetch(`https://nominatim.openstreetmap.org/search?format=jsonv2&limit=8&accept-language=${lang},en&q=${encodeURIComponent(s)}`, { credentials: "omit", referrerPolicy: "no-referrer" })
      .then((r) => (r.ok ? r.json() : Promise.reject(r)))
      .then((a) => {
        found = (Array.isArray(a) ? a : []).map((o) => {
          const full = o.display_name || "";
          return { name: o.name || full.split(",")[0], detail: full, lat: +o.lat, lon: +o.lon, box: Array.isArray(o.boundingbox) ? o.boundingbox.map(Number) : null };
        });
      })
      .catch(() => (error = true))
      .finally(() => (busy = false));
  }
  const focus = (el) => void el.focus();
</script>

{#snippet ico(d, s = 22)}<svg viewBox="0 0 24 24" width={s} height={s} fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path {d}></path></svg>{/snippet}
<Portal>
<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
<div class="mx-fsh-back" onclick={onClose}></div>
<div class="mx-fsh mx-psh" role="dialog" aria-label="장소 찾기">
  <div class="mx-fsh-grip"><i></i></div>
  <div class="mx-fsh-in">
    <h3>장소 찾기</h3>
    <form onsubmit={go}><label class="mx-fsh-find">{@render ico("M11 18a7 7 0 1 1 0-14 7 7 0 0 1 0 14zM21 21l-5-5", 20)}<input type="search" enterkeyhint="search" bind:value={q} placeholder="도시, 동네, 장소 이름" {@attach focus} /></label></form>
    <p class="mx-psh-n">검색어는 OpenStreetMap 에 보내 찾아요</p>
    {#if busy}<div class="mx-fsh-m">찾는 중…</div>
    {:else if error}<div class="mx-fsh-m">찾지 못했어요. 인터넷 연결을 확인해 주세요</div>
    {:else if found && !found.length}<div class="mx-fsh-m">찾는 곳이 없어요</div>
    {:else if found}<div class="mx-psh-l">
        {#each found as p, i (i)}<button type="button" onclick={() => onPick(p)}>{@render ico("M12 21s-7-6.2-7-11.5a7 7 0 0 1 14 0C19 14.8 12 21 12 21zM12 7.5a2 2 0 1 0 0 4 2 2 0 0 0 0-4z")}<span><b>{p.name}</b><small>{p.detail}</small></span></button>{/each}
      </div>{/if}
  </div>
</div>
</Portal>

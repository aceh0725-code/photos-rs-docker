<script>
  // Viewer entry: rendered at the end of <body>, with the 360° button.
  import Portal from "../ui/Portal.svelte";
  import ViewerCore from "./ViewerCore.svelte";
  import PanoView from "./PanoView.svelte";
  import { gxIs360, GX360_D } from "../lib/core/pano.js";
  let props = $props();
  const it = $derived(props.items && props.items[props.index]);
  let pv = $state(false);
  let lastId;
  $effect.pre(() => {
    const k = it && it.id;
    if (k !== lastId) {
      lastId = k;
      pv = false;
    }
  });
</script>

<Portal>
  <ViewerCore items={props.items} index={props.index} timeZone={props.timeZone} onIndexChange={props.onIndexChange} onClose={props.onClose} />
  {#if gxIs360(it) && !pv}<button type="button" class="gx-360" aria-label="360° 보기" title="360° 보기" onclick={() => (pv = true)}
      ><svg viewBox="0 0 24 24" width="24" height="24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"
        ><path d={GX360_D} /></svg
      ></button
    >{/if}
  {#if pv}<PanoView item={it} onClose={() => (pv = false)} />{/if}
</Portal>

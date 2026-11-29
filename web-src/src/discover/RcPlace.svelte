<script>
  import { untrack } from "svelte";
  import { text } from "../lib/dom.js";
  import { gxLoadGeo, gxRegion } from "../lib/core/geo.js";
  import { watch } from "../lib/hooks.svelte.js";
let { geo, cls } = $props();
let _s0 = $state.raw(0);
const t = (v) => { _s0 = typeof v === "function" ? v(_s0) : v; };
watch(() => [geo && geo[0]], () => {
    if (geo) gxLoadGeo(() => t((x) => x + 1));
  });


const n = $derived(geo ? gxRegion(geo[0], geo[1]) : null);
</script>


{#if n}<span
  class={cls || "rc-place"}><svg
    viewBox="0 0 24 24"
    width="12"
    height="12"
    fill="currentColor"
    aria-hidden="true"><path
      d="M12 2a7 7 0 0 0-7 7c0 5 7 13 7 13s7-8 7-13a7 7 0 0 0-7-7zm0 9.5A2.5 2.5 0 1 1 12 6.5a2.5 2.5 0 0 1 0 5z"></path></svg>{text(n)}</span>{/if}

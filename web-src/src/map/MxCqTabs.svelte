<script>
  import { untrack } from "svelte";
  import { watch } from "../lib/hooks.svelte.js";
let { cq, onTab } = $props();
const tab = $derived(cq.tab || "c");


</script>
{#snippet tb(k, n, lab)}<button
  type="button"
  role="tab"
  aria-selected={tab === k}
  class={tab === k ? "on" : ""}
  onclick={() => onTab(k)}><b>{n}</b>{lab}</button>{/snippet}


<div
  class="mx-cq-tabs"
  role="tablist">{@render tb("c", cq.nC, "나라")}{@render tb("k", cq.nK, "도시")}</div>

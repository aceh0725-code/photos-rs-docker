<script>
  import { sh } from "../lib/core/shared.js";
  import { untrack } from "svelte";
  
  import { watch } from "../lib/hooks.svelte.js";
  import AxPicker from "../albums/AxPicker.svelte";
let { toast } = $props();
let item = $state.raw(null);
const setItem = (v) => { item = typeof v === "function" ? v(item) : v; };
watch(() => [], () => {
    sh.axAdd = (it) => setItem(it);
    return () => {
      sh.axAdd = null;
    };
  });
</script>


{#if item}<AxPicker {item} {toast} onClose={() => setItem(null)} />{/if}

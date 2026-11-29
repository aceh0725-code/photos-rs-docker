<script>
  // Place name for coordinates once the offline geo table is loaded.
  import { untrack } from "svelte";
  import { gxLoadGeo, gxRegion } from "../lib/core/geo.js";
  let { lat, lon } = $props();
  let t = $state(0);
  $effect(() => {
    // 이미 받아 둔 표면 바로 불린다: 그때 t 를 읽으면 이 효과가 자기 자신을 다시 부른다
    gxLoadGeo(() => untrack(() => t++));
  });
  const txt = $derived(
    (t, gxRegion(lat, lon)) ||
      `${Math.abs(lat).toFixed(2)}° ${lat >= 0 ? "N" : "S"}, ${Math.abs(lon).toFixed(2)}° ${lon >= 0 ? "E" : "W"}`,
  );
</script>

{txt}

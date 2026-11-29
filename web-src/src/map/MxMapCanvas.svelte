<script>
  import { untrack } from "svelte";
  import { attachRef } from "../lib/dom.js";
  import { mxLoadLib } from "../lib/core/map-core.js";
  import { watch } from "../lib/hooks.svelte.js";
let { onReady } = $props();
const box = { current: null };
watch(() => [], () => {
    const el = box.current;
    let alive = true,
      map = null;
    mxLoadLib()
      .then((g) => alive && onReady.current({ g, el, set: (m) => (map = m) }))
      .catch(() => alive && onReady.current({ error: true }));
    return () => {
      alive = false;
      try {
        map && map.remove();
      } catch { /* 의도: 이미 정리됐거나 정리 중 오류는 무시 */ }
    };
  });
</script>


<div
  {@attach attachRef(box)}
  class="mx-canvas"></div>

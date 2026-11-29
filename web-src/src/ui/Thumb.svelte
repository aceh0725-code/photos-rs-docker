<script>
  // 사진 칸 썸네일. 칸 안쪽은 lib/tile.svelte.js 가 DOM 으로 직접 만든다 (칸마다 컴포넌트·상태를 만들지 않는다).
  // 사진이나 크기가 바뀌면 처음부터 다시 만든다 (예전 {#key id:size} 와 같음).
  import { thumbTile } from "../lib/tile.svelte.js";
  let { item, size, compact = false, hi = false, gt = false } = $props();
</script>

<div class="relative h-full w-full overflow-hidden bg-neutral-200 dark:bg-neutral-800" {@attach thumbTile(item, size, () => compact, () => hi, gt)}></div>

<script>
  // 선 그림 아이콘. k = 앨범·폴더 아이콘 이름, b = 정보 카드 아이콘 이름, d = 경로 직접
  import { AX_ICON } from "../lib/core/albums.js";
  import { FX_ICON } from "../lib/core/folders.js";
  import { BXI } from "../lib/core/info.js";
  let { k = null, b = null, d = null, size = 20, w = 1.9 } = $props();
  const path = $derived(d ?? (b != null ? BXI[b] : AX_ICON[k] || FX_ICON[k]));
</script>

<svg
  viewBox="0 0 24 24"
  width={size}
  height={size}
  fill="none"
  stroke="currentColor"
  stroke-width={w}
  stroke-linecap="round"
  stroke-linejoin="round"
  aria-hidden="true"><path d={path} /></svg>

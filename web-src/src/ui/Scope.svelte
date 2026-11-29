<script>
  import { sh } from "../lib/core/shared.js";
  // 전체 / 개인 / 공유 toggle in the avatar menu.
  import { gxScope, gxScopeSet } from "../lib/core/session.js";
  const cur = gxScope();
  const O = [
    ["all", "전체 (개인 + 공유)", "M4 4h6v6H4zM14 4h6v6h-6zM4 14h6v6H4zM14 14h6v6h-6z"],
    ["personal", "개인 폴더 (내 사진만)", "M12 12a4 4 0 1 0 0-8 4 4 0 0 0 0 8zM4 21a8 8 0 0 1 16 0"],
    ["shared", "공유 폴더", "M9 11a3.5 3.5 0 1 0 0-7 3.5 3.5 0 0 0 0 7zM2 20a7 7 0 0 1 14 0M16 4.2a3.5 3.5 0 0 1 0 6.6M18 14.5a7 7 0 0 1 4 5.5"],
  ];
</script>

<div class="gx-scope" role="group" aria-label="보기 범위">
  {#each O as o (o[0])}
    <button type="button" aria-pressed={cur === o[0]} aria-label={o[1]} title={o[1]} onclick={() => cur !== o[0] && (sh.gxSetScope ? sh.gxSetScope(o[0]) : gxScopeSet(o[0]))}>
      <svg viewBox="0 0 24 24" width="22" height="22" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d={o[2]} /></svg>
    </button>
  {/each}
</div>

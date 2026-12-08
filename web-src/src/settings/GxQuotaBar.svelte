<script>
  // 0.88.0: 설정 맨 위 프로필 줄 아래 "내 저장 공간". 개인 폴더에 색인된 사진·영상 크기의 합과 한도(관리자가 정한 것).
  // 설정을 열 때 한 번만 묻는다 (DB 만 읽음, 디스크는 깨우지 않는다)
  import { axApi } from "../lib/core/albums.js";
  import { qfb } from "../lib/core/quota.js";
  let q = $state(null);
  axApi("/api/quota").then((r) => (q = r), () => {});
  const pct = $derived(q && q.quota ? Math.min(100, (q.used / q.quota) * 100) : 0);
</script>

{#if q}
  <div class="gq">
    <div class="gq-t"><span>내 저장 공간</span><span class="gq-n">{q.quota ? `${qfb(q.quota)} 중 ${qfb(q.used)} 사용` : `${qfb(q.used)} 사용`}</span></div>
    {#if q.quota}<div class="gq-bar" role="progressbar" aria-label="내 저장 공간" aria-valuemin="0" aria-valuemax="100" aria-valuenow={Math.round(pct)}><span class:gq-full={pct >= 90} style:width="{pct}%"></span></div>{/if}
    <div class="gq-s">{q.quota ? (q.used >= q.quota ? "한도가 다 찼어요. 개인 폴더로는 더 올릴 수 없어요" : "개인 폴더의 사진·영상 기준") : "개인 폴더의 사진·영상 기준 · 한도 없음"}</div>
  </div>
{/if}

<style>
  .gq { margin: 0 20px 12px; padding: 12px 16px; border-radius: 12px; background: #ecebf3; }
  :global([data-theme="dark"]) .gq { background: #1d1c30; }
  @media (prefers-color-scheme: dark) { :global(:root:not([data-theme="light"])) .gq { background: #1d1c30; } }
  .gq-t { display: flex; justify-content: space-between; gap: 8px; font-size: 14px; font-weight: 500; }
  .gq-n { color: var(--bx-t2); font-weight: 400; }
  .gq-bar { height: 6px; margin-top: 8px; border-radius: 3px; background: var(--bx-line); overflow: hidden; }
  .gq-bar span { display: block; height: 100%; border-radius: 3px; background: var(--bx-blue); }
  .gq-bar span.gq-full { background: #dc2626; }
  .gq-s { margin-top: 6px; font-size: 12px; color: var(--bx-t2); }
</style>

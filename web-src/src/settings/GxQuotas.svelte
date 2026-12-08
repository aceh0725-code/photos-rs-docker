<script>
  // 0.88.0: 관리자용 계정별 용량 한도 (사용자 결정 2026-12-08: 계정마다 하나). 앱 계정과 로그인한 적 있는 시놀로지 계정.
  // 한도는 앱으로 개인 폴더에 올릴 때만 막는다. 비우면 무제한
  import { axApi } from "../lib/core/albums.js";
  import { qfb } from "../lib/core/quota.js";
  let list = $state(null),
    err = $state(false),
    open = $state(null),
    gb = $state(""),
    busy = $state(false),
    msg = $state("");
  const load = () =>
    axApi("/api/quotas").then(
      (r) => ((list = r.items), (err = false)),
      () => (err = true),
    );
  load();
  function toggle(u) {
    open = open === u.account ? null : u.account;
    gb = u.quota ? String(+(u.quota / 1e9).toPrecision(3)) : "";
    msg = "";
  }
  async function save(u, clear) {
    const n = Number(gb);
    if (!clear && !(n > 0)) return void (msg = "1 이상의 숫자(GB)를 넣어 주세요");
    busy = true;
    try {
      await axApi("/api/quotas/" + encodeURIComponent(u.account), "PUT", { quota_bytes: clear ? null : Math.round(n * 1e9) });
      open = null;
      await load();
    } catch {
      msg = "저장하지 못했어요";
    } finally {
      busy = false;
    }
  }
</script>

<div class="gs-sec"><span>용량 한도</span></div>
{#if err}
  <div class="gs-row"><span class="gs-sm">목록을 불러오지 못했어요</span><button type="button" class="gs-act" onclick={load}>다시 시도</button></div>
{:else if list == null}
  <div class="gs-note">불러오는 중…</div>
{:else}
  <div class="gs-hint">개인 폴더의 사진·영상 크기로 셉니다. 공유 폴더는 세지 않아요. 한도는 앱으로 개인 폴더에 올릴 때만 막아요.</div>
  {#each list as u (u.account)}
    <button type="button" class="gqa-ln" aria-expanded={open === u.account} onclick={() => toggle(u)}
      ><span class="gx-col"><span class="gqa-t">{u.account}</span><span class="gqa-s">{u.quota ? `${qfb(u.quota)} 중 ${qfb(u.used)} 사용` : `${qfb(u.used)} 사용 · 한도 없음`}</span></span
      >{#if u.quota}<span class="gqa-bar" aria-hidden="true"><span class:gqa-full={u.used >= u.quota * 0.9} style:width="{Math.min(100, (u.used / u.quota) * 100)}%"></span></span>{/if}</button
    >
    {#if open === u.account}
      <div class="gqa-form">
        <label class="gqa-in"><input class="ft-in" type="number" inputmode="decimal" min="0.001" step="any" placeholder="한도 (GB)" bind:value={gb} /><span>GB</span></label>
        {#if msg}<span class="gs-sm gs-lk-w" role="alert">{msg}</span>{/if}
        <div class="gqa-acts">
          <button type="button" class="gqa-tb" disabled={busy || !gb} onclick={() => save(u, false)}>저장</button>
          {#if u.quota}<button type="button" class="gqa-tb" disabled={busy} onclick={() => save(u, true)}>한도 없애기</button>{/if}
        </div>
      </div>
    {/if}
  {/each}
{/if}

<style>
  .gqa-ln { display: flex; align-items: center; gap: 16px; width: 100%; min-height: 56px; padding: 8px 4px 8px 8px; border: 0; background: none; color: var(--bx-t1); font: inherit; text-align: left; cursor: pointer; }
  .gqa-ln .gx-col { flex: 1; min-width: 0; }
  .gqa-t { font-size: 16px; }
  .gqa-s { font-size: 13px; color: var(--bx-t2); }
  .gqa-bar { flex: none; width: 72px; height: 6px; border-radius: 3px; background: var(--bx-line); overflow: hidden; }
  .gqa-bar span { display: block; height: 100%; background: var(--bx-blue); }
  .gqa-bar span.gqa-full { background: #dc2626; }
  .gqa-form { display: flex; flex-direction: column; gap: 8px; padding: 4px 4px 8px; }
  .gqa-in { display: flex; align-items: center; gap: 8px; }
  .gqa-in :global(.ft-in) { flex: 1; height: 52px; border-radius: 4px; }
  .gqa-acts { display: flex; gap: 8px; }
  .gqa-tb { height: 40px; padding: 0 12px; border: 0; background: none; color: var(--bx-blue); font: inherit; font-size: 14px; font-weight: 600; cursor: pointer; }
  .gqa-tb:disabled { opacity: 0.5; }
</style>

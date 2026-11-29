<script>
  // 설정 맨 위 프로필 줄: 사진(연필로 바꾸기) · 이름 · 오른쪽 끝 로그아웃 글자(누르면 가운데에 취소/확인)
  import AvImg from "../ui/AvImg.svelte";
  import { av, avatarSet, avatarDel } from "../lib/avatar.svelte.js";
  let { session, onLogout, onMsg = () => {} } = $props();
  let ask = $state(false);
  let busy = $state(false);
  let file;
  const initial = $derived((session.account || "?").slice(0, 1).toUpperCase());
  async function pick(e) {
    const f = e.currentTarget.files && e.currentTarget.files[0];
    e.currentTarget.value = "";
    if (!f) return;
    busy = true;
    try {
      await avatarSet(f);
    } catch {
      onMsg("프로필 사진을 바꾸지 못했어요");
    }
    busy = false;
  }
  async function del() {
    busy = true;
    try {
      await avatarDel();
    } catch {
      onMsg("프로필 사진을 지우지 못했어요");
    }
    busy = false;
  }
</script>

<div class="gs-prof">
  <div class="gs-avwrap">
    <div class="gx-avatar gx-avatar-lg gs-av">{initial}<AvImg /></div>
    <button type="button" class="gs-avedit" aria-label="프로필 사진 바꾸기" disabled={busy} onclick={() => file && file.click()}>
      <svg viewBox="0 0 24 24" width="12" height="12" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M12 20h9M16.5 3.5a2.1 2.1 0 0 1 3 3L7 19l-4 1 1-4z" /></svg>
    </button>
    <input bind:this={file} type="file" accept="image/*" class="gs-avfile" onchange={pick} tabindex="-1" aria-hidden="true" />
  </div>
  <div class="gx-col gs-pcol">
    <div class="gs-name">{session.account}</div>
    <div class="gs-mail">NAS 계정{#if av.has}<button type="button" class="gs-avdel" disabled={busy} onclick={del}>사진 지우기</button>{/if}</div>
  </div>
  <button type="button" class="gs-out" aria-label="로그아웃" title="로그아웃" onclick={() => (ask = true)}>
    로그아웃
  </button>
</div>

{#if ask}
  <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
  <div class="gs-dlgback" onclick={() => (ask = false)}>
    <div class="gs-dlg" role="alertdialog" aria-label="로그아웃" onclick={(e) => e.stopPropagation()}>
      <p>로그아웃할까요?</p>
      <div class="gs-dlgb">
        <button type="button" onclick={() => (ask = false)}>취소</button>
        <button type="button" class="gs-dlgok" onclick={() => ((ask = false), onLogout && onLogout())}>확인</button>
      </div>
    </div>
  </div>
{/if}

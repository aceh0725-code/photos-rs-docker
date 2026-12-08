<script>
  // 앱 계정을 쓰는 방식(AUTH_MODE=local, hybrid)에서만 보인다: 앱 계정 본인의 비밀번호 바꾸기, 그리고 관리자의 앱 계정 관리.
  // 시놀로지 계정은 DSM 이 관리하므로 여기에 나오지 않는다.
  import { axApi } from "../lib/core/albums.js";
  import { sh } from "../lib/core/shared.js";
  let { session } = $props();

  let msg = $state("");
  let msgT = 0;
  const flash = (m) => {
    msg = m;
    clearTimeout(msgT);
    msgT = setTimeout(() => (msg = ""), 2500);
  };
  let busy = $state(false);
  let minPw = $state(8);
  const short = (p) => [...p].length < minPw;

  // ---- 내 비밀번호
  let cur = $state(""),
    nw = $state(""),
    nw2 = $state(""),
    pwErr = $state("");
  async function changePw(e) {
    e.preventDefault();
    pwErr = "";
    if (short(nw)) return void (pwErr = `새 비밀번호는 ${minPw}자 이상이어야 해요`);
    if (nw !== nw2) return void (pwErr = "새 비밀번호가 서로 달라요");
    busy = true;
    try {
      await axApi("/api/auth/password", "POST", { current: cur, new: nw });
      cur = nw = nw2 = "";
      flash("비밀번호를 바꿨어요. 다른 기기는 로그아웃됐어요");
      // 아래 "로그인된 기기" 목록도 새로 받게 알린다
      window.dispatchEvent(new Event("gx:sessions"));
    } catch (x) {
      pwErr = x && x.status === 403 ? "지금 비밀번호가 맞지 않아요" : x && x.status === 429 ? "시도가 너무 많아요. 잠시 뒤에 다시 해 주세요" : "바꾸지 못했어요";
    } finally {
      busy = false;
    }
  }

  // ---- 계정 관리 (관리자)
  let list = $state.raw(null),
    listErr = $state(false),
    open = $state(null), // 펼친 계정
    rpw = $state(""), // 펼친 계정의 새 비밀번호
    na = $state(""),
    np = $state(""),
    nAdmin = $state(false),
    addErr = $state("");
  const load = () =>
    axApi("/api/accounts")
      .then((r) => {
        list = r.items;
        minPw = r.min_password || 8;
        listErr = false;
      })
      .catch(() => (listErr = true));
  if (session.is_admin) load();

  async function add(e) {
    e.preventDefault();
    addErr = "";
    const a = na.trim().toLowerCase();
    if (!/^[a-z0-9][a-z0-9._-]{0,31}$/.test(a) || a.includes("..")) return void (addErr = "아이디는 영문 소문자, 숫자, . - _ 만 쓸 수 있어요 (32자까지)");
    if (short(np)) return void (addErr = `비밀번호는 ${minPw}자 이상이어야 해요`);
    busy = true;
    try {
      await axApi("/api/accounts", "POST", { account: a, password: np, is_admin: nAdmin });
      na = np = "";
      nAdmin = false;
      flash(`${a} 계정을 만들었어요`);
      await load();
    } catch (x) {
      addErr = x && x.status === 409 ? (session.auth_mode === "hybrid" ? "이미 쓰는 아이디예요 (앱 계정 또는 시놀로지 계정)" : "같은 아이디가 이미 있어요") : "만들지 못했어요";
    } finally {
      busy = false;
    }
  }
  async function act(u, body, done) {
    busy = true;
    try {
      await axApi("/api/accounts/" + encodeURIComponent(u.account), body ? "PATCH" : "DELETE", body || undefined);
      flash(done);
      rpw = "";
      if (!body) open = null;
      await load();
    } catch (x) {
      flash(x && x.status === 409 ? "관리자가 한 명은 남아 있어야 해요" : "처리하지 못했어요");
    } finally {
      busy = false;
    }
  }
  const resetPw = (u) => (short(rpw) ? flash(`비밀번호는 ${minPw}자 이상이어야 해요`) : act(u, { password: rpw }, `${u.account} 의 비밀번호를 바꿨어요`));
  // 0.87.7 (앱과 같게): 확인은 앱과 같은 창으로
  const del = (u) => sh.GxFt && sh.GxFt.sure("계정 삭제", `${u.account} 계정을 지울까요? 사진과 폴더는 그대로 남고, 이 계정으로 로그인만 할 수 없게 돼요.`, "삭제", () => act(u, null, `${u.account} 계정을 지웠어요`));
  const day = (s) => new Date(s).toLocaleDateString("ko-KR", { year: "numeric", month: "numeric", day: "numeric" });
</script>

<!-- 0.87.7 (앱 AccountsPart 와 같게): 내 비밀번호 칸은 늘 펼쳐 두고, 계정 줄을 누르면 관리, 새 계정 입력칸도 늘 펼쳐 둔다 -->
{#if session.local_account}
<div class="gs-sec"><span>{`비밀번호 바꾸기 · ${session.account}`}</span></div>
<form class="ga-form" onsubmit={changePw}>
  <input class="ft-in" type="password" autocomplete="current-password" placeholder="지금 비밀번호" bind:value={cur} required />
  <input class="ft-in" type="password" autocomplete="new-password" placeholder={`새 비밀번호 (${minPw}자 이상)`} bind:value={nw} required />
  <input class="ft-in" type="password" autocomplete="new-password" placeholder="새 비밀번호 다시 입력" bind:value={nw2} required />
  {#if pwErr}<span class="gs-sm gs-lk-w" role="alert">{pwErr}</span>{/if}
  <button type="submit" class="ga-btn" disabled={busy || !cur || !nw || !nw2}>바꾸기</button>
</form>
{/if}
{#if msg}<div class="gs-hint" role="status">{msg}</div>{/if}
{#if session.is_admin}
  <div class="gs-sec"><span>{session.auth_mode === "hybrid" ? "앱 계정 관리" : "계정 관리"}</span></div>
  {#if listErr}
    <div class="gs-row"><span class="gs-sm">목록을 불러오지 못했어요</span><button type="button" class="gs-act" onclick={load}>다시 시도</button></div>
  {:else if list == null}
    <div class="gs-note">불러오는 중…</div>
  {:else}
    {#each list as u (u.account)}
      <button type="button" class="ga-ln" aria-expanded={u.me ? undefined : open === u.account} onclick={() => { if (!u.me) { open = open === u.account ? null : u.account; rpw = ""; } }}><svg class="ga-i" viewBox="0 0 24 24" width="24" height="24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M12 4a4 4 0 1 0 0 8 4 4 0 1 0 0-8zM4 20a8 8 0 0 1 16 0" /></svg><span class="gx-col"><span class="ga-t">{u.account}{u.me ? " (나)" : ""}</span><span class="ga-s">{u.is_admin ? "관리자" : "사용자"} · {u.last_login_at ? `마지막 로그인 ${day(u.last_login_at)}` : "로그인한 적 없음"}</span></span></button>
      {#if open === u.account}
        <div class="ga-form">
          <input class="ft-in" type="password" autocomplete="new-password" placeholder={`새 비밀번호 (${minPw}자 이상)`} bind:value={rpw} />
          <div class="ga-acts">
            <button type="button" class="ga-tb" disabled={busy || !rpw} onclick={() => resetPw(u)}>비밀번호 변경</button>
            <button type="button" class="ga-tb" disabled={busy} onclick={() => act(u, { is_admin: !u.is_admin }, u.is_admin ? `${u.account} 을(를) 사용자로 바꿨어요` : `${u.account} 을(를) 관리자로 지정했어요`)}>{u.is_admin ? "관리자 해제" : "관리자 지정"}</button>
            <button type="button" class="ga-tb ga-red" disabled={busy} onclick={() => del(u)}>삭제</button>
          </div>
        </div>
      {/if}
    {/each}
    <div class="gs-sec"><span>새 계정</span></div>
    <form class="ga-form" onsubmit={add}>
      <input class="ft-in" autocomplete="off" autocapitalize="none" autocorrect="off" spellcheck="false" maxlength="32" placeholder="아이디 (영문 소문자, 숫자)" bind:value={na} required />
      <input class="ft-in" type="password" autocomplete="new-password" placeholder={`비밀번호 (${minPw}자 이상)`} bind:value={np} required />
      <div class="ga-sw"><span>관리자 권한 주기</span><button type="button" class="gs-sw" role="switch" aria-checked={nAdmin} aria-label="관리자 권한 주기" onclick={() => (nAdmin = !nAdmin)}><span class="gs-sw-k" aria-hidden="true"></span></button></div>
      {#if addErr}<span class="gs-sm gs-lk-w" role="alert">{addErr}</span>{/if}
      <button type="submit" class="ga-btn" disabled={busy || !na || !np}>계정 만들기</button>
    </form>
  {/if}
{/if}

<style>
  .ga-form { display: flex; flex-direction: column; align-items: stretch; gap: 8px; padding: 4px 4px 8px; }
  .ga-form :global(.ft-in) { height: 52px; border-radius: 4px; }
  .ga-btn { align-self: flex-start; height: 40px; padding: 0 24px; border: 0; border-radius: 20px; background: var(--bx-blue); color: #fff; font: inherit; font-size: 14px; font-weight: 600; cursor: pointer; }
  .ga-btn:disabled { background: var(--bx-line); color: var(--bx-t3); cursor: default; }
  .ga-ln { display: flex; align-items: center; gap: 20px; width: 100%; min-height: 56px; padding: 8px 4px 8px 8px; border: 0; background: none; color: var(--bx-t1); font: inherit; text-align: left; cursor: pointer; }
  .ga-ln :global(.ga-i) { flex: none; color: var(--bx-t2); }
  .ga-t { font-size: 16px; }
  .ga-s { font-size: 13px; color: var(--bx-t2); }
  .ga-acts { display: flex; gap: 8px; flex-wrap: wrap; }
  .ga-tb { height: 40px; padding: 0 12px; border: 0; background: none; color: var(--bx-blue); font: inherit; font-size: 14px; font-weight: 600; cursor: pointer; }
  .ga-tb:disabled { opacity: 0.5; }
  .ga-red { color: #dc2626; }
  .ga-sw { display: flex; align-items: center; justify-content: space-between; min-height: 56px; font-size: 16px; }
</style>

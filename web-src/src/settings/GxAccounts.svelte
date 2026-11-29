<script>
  // 앱 계정을 쓰는 방식(AUTH_MODE=local, hybrid)에서만 보인다: 앱 계정 본인의 비밀번호 바꾸기, 그리고 관리자의 앱 계정 관리.
  // 시놀로지 계정은 DSM 이 관리하므로 여기에 나오지 않는다.
  import { axApi } from "../lib/core/albums.js";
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
  let pwOpen = $state(false),
    cur = $state(""),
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
      pwOpen = false;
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
    addOpen = $state(false),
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
      addOpen = false;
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
  const del = (u) => confirm(`${u.account} 계정을 지울까요?\n사진과 폴더는 그대로 남고, 이 계정으로 로그인만 할 수 없게 됩니다.`) && act(u, null, `${u.account} 계정을 지웠어요`);
  const day = (s) => new Date(s).toLocaleDateString("ko-KR", { year: "numeric", month: "numeric", day: "numeric" });
</script>

{#if session.local_account}
<div class="gs-sec"><span>내 계정</span></div>
<div class="gs-rows">
  <div class="gs-row">
    <div class="gx-col">
      <span class="gs-k">{session.account}</span>
      <span class="gs-sm">{session.is_admin ? "관리자" : "사용자"}</span>
    </div>
    <button type="button" class="gs-act" onclick={() => ((pwOpen = !pwOpen), (pwErr = ""))}>{pwOpen ? "닫기" : "비밀번호 바꾸기"}</button>
  </div>
  {#if pwOpen}
    <form class="gs-row gs-col" onsubmit={changePw}>
      <input class="ft-in" type="password" autocomplete="current-password" placeholder="지금 비밀번호" bind:value={cur} required />
      <input class="ft-in" type="password" autocomplete="new-password" placeholder={`새 비밀번호 (${minPw}자 이상)`} bind:value={nw} required />
      <input class="ft-in" type="password" autocomplete="new-password" placeholder="새 비밀번호 다시 입력" bind:value={nw2} required />
      {#if pwErr}<span class="gs-sm gs-lk-w" role="alert">{pwErr}</span>{/if}
      <div class="gs-lk-b"><button type="submit" class="ft-btn ft-pri" disabled={busy || !cur || !nw || !nw2}>바꾸기</button></div>
    </form>
  {/if}
</div>
{/if}
{#if msg}<div class="gs-hint" role="status">{msg}</div>{/if}

{#if session.is_admin}
  <div class="gs-sec"><span>{session.auth_mode === "hybrid" ? "앱 계정 관리" : "계정 관리"}</span></div>
  <div class="gs-rows">
    {#if listErr}
      <div class="gs-row"><span class="gs-sm">목록을 불러오지 못했어요</span><button type="button" class="gs-act" onclick={load}>다시 시도</button></div>
    {:else if list == null}
      <div class="gs-row"><span class="gs-sm">불러오는 중</span></div>
    {:else}
      {#each list as u (u.account)}
        <div class="gs-row">
          <div class="gx-col">
            <span class="gs-k">{u.account}{u.me ? " (나)" : ""}</span>
            <span class="gs-sm">{u.is_admin ? "관리자" : "사용자"} · {u.last_login_at ? `마지막 로그인 ${day(u.last_login_at)}` : "아직 로그인한 적 없음"}</span>
          </div>
          {#if !u.me}<button type="button" class="gs-act" aria-expanded={open === u.account} onclick={() => ((open = open === u.account ? null : u.account), (rpw = ""))}>{open === u.account ? "닫기" : "관리"}</button>{/if}
        </div>
        {#if open === u.account}
          <div class="gs-row gs-col">
            <div class="ftk-pw">
              <input class="ft-in" type="password" autocomplete="new-password" placeholder={`새 비밀번호 (${minPw}자 이상)`} bind:value={rpw} />
              <button type="button" class="ft-btn" disabled={busy || !rpw} onclick={() => resetPw(u)}>비밀번호 변경</button>
            </div>
            <div class="gs-lk-b">
              <button type="button" class="ft-btn" disabled={busy} onclick={() => act(u, { is_admin: !u.is_admin }, u.is_admin ? `${u.account} 을(를) 사용자로 바꿨어요` : `${u.account} 을(를) 관리자로 지정했어요`)}>{u.is_admin ? "관리자 해제" : "관리자로 지정"}</button>
              <button type="button" class="ft-btn gs-danger" disabled={busy} onclick={() => del(u)}>계정 삭제</button>
            </div>
          </div>
        {/if}
      {/each}
      <div class="gs-row">
        <span class="gs-k">새 계정</span>
        <button type="button" class="gs-act" onclick={() => ((addOpen = !addOpen), (addErr = ""))}>{addOpen ? "닫기" : "계정 추가"}</button>
      </div>
      {#if addOpen}
        <form class="gs-row gs-col" onsubmit={add}>
          <input class="ft-in" autocomplete="off" autocapitalize="none" autocorrect="off" spellcheck="false" maxlength="32" placeholder="아이디 (영문 소문자, 숫자)" bind:value={na} required />
          <input class="ft-in" type="password" autocomplete="new-password" placeholder={`비밀번호 (${minPw}자 이상)`} bind:value={np} required />
          <label class="gs-acc-ck"><input type="checkbox" bind:checked={nAdmin} /><span>관리자 권한 주기</span></label>
          {#if addErr}<span class="gs-sm gs-lk-w" role="alert">{addErr}</span>{/if}
          <div class="gs-lk-b"><button type="submit" class="ft-btn ft-pri" disabled={busy || !na || !np}>만들기</button></div>
        </form>
      {/if}
    {/if}
  </div>
  <div class="gs-hint">{session.auth_mode === "hybrid" ? "여기서 만든 앱 계정은 앱 전용 폴더(library)의 공용 사진과 자기 개인 폴더만 봅니다. 시놀로지 폴더는 시놀로지 계정으로 로그인한 사람만 봅니다." : session.scopes === false ? "연결된 폴더는 모든 계정이 함께 봅니다." : "계정마다 개인 폴더(homes/아이디/Photos)가 따로 있고, 공용 폴더는 모든 계정이 함께 봅니다."} 계정을 지워도 사진 파일은 지워지지 않습니다.</div>
{/if}

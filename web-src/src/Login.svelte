<script>
  // Login screen: same markup and messages.
  import { loginErrorText } from "./lib/core/media.js";
  import { GXV } from "./lib/core/version.js";
  import { authApi, gxNoScope } from "./lib/core/net.js";
  let { onLogin } = $props();
  // 로그인 방식: null = 시놀로지(DSM) 계정, local = 앱이 직접 관리하는 계정. setup = 첫 관리자를 만들어야 한다.
  let local = $state(false),
    hybrid = $state(false),
    setup = $state(false),
    minPw = $state(8),
    pw2 = $state(""),
    // 0.76.0: syn = "Synology 계정으로 로그인" 을 쓸 수 있다. prov = 지금 보이는 로그인 종류 ("app" | "synology")
    syn = $state(false),
    prov = $state("app");
  const PROV_KEY = "gx.login.prov";
  function lastProv() {
    try {
      const v = localStorage.getItem(PROV_KEY);
      return v === "app" || v === "synology" ? v : null;
    } catch {
      return null;
    }
  }
  authApi
    .mode()
    .then((m) => {
      if (!m || (m.mode !== "local" && m.mode !== "hybrid")) return;
      // hybrid: 시놀로지 계정과 앱 계정 둘 다 여기서 로그인한다
      hybrid = m.mode === "hybrid";
      local = true;
      setup = !!m.setup;
      minPw = m.min_password || 8;
      gxNoScope(m.scopes === false);
      syn = hybrid && m.synology !== false;
      // 마지막에 쓴 쪽을 먼저 보인다. 처음이면 앱 계정, 앱 계정이 아직 하나도 없으면 Synology 로그인부터.
      prov = !syn ? "app" : lastProv() || (m.accounts === false ? "synology" : "app");
    })
    .catch(() => {
      /* 의도: 못 물어봤으면 예전과 같은 로그인 화면 그대로 */
    });
  let acct = $state(""),
    pw = $state(""),
    err = $state(null),
    busy = $state(false),
    see = $state(false),
    otp = $state(""),
    need = $state(false);
  function swap() {
    prov = prov === "app" ? "synology" : "app";
    pw = "";
    otp = "";
    need = false;
    err = null;
  }
  async function submit(e) {
    e.preventDefault();
    if (busy) return;
    err = null;
    if (setup) {
      const a = acct.trim().toLowerCase();
      if (!/^[a-z0-9][a-z0-9._-]{0,31}$/.test(a) || a.includes("..")) return void (err = "아이디는 영문 소문자, 숫자, . - _ 만 쓸 수 있습니다 (32자까지).");
      if ([...pw].length < minPw) return void (err = `비밀번호는 ${minPw}자 이상이어야 합니다.`);
      if (pw !== pw2) return void (err = "비밀번호가 서로 다릅니다.");
    }
    busy = true;
    try {
      if (setup) {
        try {
          await authApi.setup(acct.trim().toLowerCase(), pw);
        } catch (P) {
          // 404 = 그 사이에 다른 사람이 먼저 만들었다: 보통 로그인으로 돌아간다
          if (P && P.status === 404) {
            setup = false;
            pw = pw2 = "";
            err = "이미 관리자 계정이 있습니다. 그 계정으로 로그인하세요.";
            return;
          }
          throw P;
        }
        setup = false;
      }
      // hybrid 에서만 종류를 보낸다 (시놀로지 계정만 쓰는 설치·단독 실행은 예전 요청 그대로)
      await onLogin(acct.trim(), pw, need ? otp.trim() : undefined, hybrid ? prov : undefined);
      if (hybrid) {
        try {
          localStorage.setItem(PROV_KEY, prov);
        } catch {
          /* 의도: 저장을 못 해도 로그인은 됐다 */
        }
      }
    } catch (P) {
      if (P && P.status === 428) {
        need = true;
        err = "2단계 인증 코드를 입력하세요.";
      } else {
        err = need && P && P.status === 401 ? "계정, 비밀번호 또는 인증 코드가 올바르지 않습니다." : loginErrorText(P);
        // 앱 계정 칸에 Synology 계정을 넣은 경우가 많다: 아래 버튼을 알려 준다
        if (syn && prov === "app" && P && P.status === 401) err += " Synology 계정이라면 아래 버튼으로 로그인하세요.";
        pw = "";
        otp = "";
      }
    } finally {
      busy = false;
    }
  }
</script>

<main class="lg-root">
  <div class="lg-bg" aria-hidden="true"></div>
  <img
    class="lg-photo"
    src="/assets/login-bg-2.jpg"
    alt=""
    draggable="false"
    onload={(e) => e.currentTarget.classList.add("lg-photo-on")}
    onerror={(e) => (e.currentTarget.style.display = "none")}
  />
  <div class="lg-scrim" aria-hidden="true"></div>
  <div class="lg-wrap">
    <header class="lg-head">
      <div class="lg-logo lg-logo-img">
        <img src="/icons/icon-192.png?v=3" alt="" width="88" height="88" draggable="false" />
      </div>
      <h1 class="lg-title">Photos</h1>
      <p class="lg-sub">{setup ? "처음 쓸 관리자 계정을 만드세요" : hybrid && prov === "synology" ? "Synology 계정으로 로그인하세요" : local ? "계정으로 로그인하세요" : "NAS 계정으로 로그인하세요"}</p>
    </header>
    <form onsubmit={submit} class="lg-form" aria-label={setup ? "관리자 계정 만들기" : "로그인"}>
      <label class="lg-field">
        <span class="lg-label">계정</span>
        <span class="lg-input">
          <span class="lg-ic">
            <svg viewBox="0 0 24 24" width="20" height="20" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
              <circle cx="12" cy="8" r="4" /><path d="M4 21a8 8 0 0 1 16 0" />
            </svg>
          </span>
          <!-- svelte-ignore a11y_autofocus -->
          <input bind:value={acct} placeholder={hybrid && prov === "synology" ? "Synology 아이디" : local ? "아이디" : "NAS 아이디"} autocomplete="username" autocapitalize="none" autocorrect="off" spellcheck="false" maxlength="64" required autofocus />
        </span>
      </label>
      <label class="lg-field">
        <span class="lg-label">비밀번호</span>
        <span class="lg-input">
          <span class="lg-ic">
            <svg viewBox="0 0 24 24" width="20" height="20" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
              <rect x="4" y="11" width="16" height="10" rx="2.5" /><path d="M8 11V8a4 4 0 0 1 8 0v3" />
            </svg>
          </span>
          <input type={see ? "text" : "password"} bind:value={pw} placeholder={setup ? `비밀번호 (${minPw}자 이상)` : "비밀번호 입력"} autocomplete={setup ? "new-password" : "current-password"} required />
          <button type="button" class="lg-eye" aria-label="비밀번호 보기 전환" onclick={() => (see = !see)}>
            {#if see}
              <svg viewBox="0 0 24 24" width="20" height="20" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
                <path d="M2 12s3.5-7 10-7 10 7 10 7-3.5 7-10 7-10-7-10-7z" /><circle cx="12" cy="12" r="3" />
              </svg>
            {:else}
              <svg viewBox="0 0 24 24" width="20" height="20" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
                <path d="M3 3l18 18M10.6 5.1A9.7 9.7 0 0 1 12 5c6.5 0 10 7 10 7a17 17 0 0 1-3.2 4.2M6.6 6.7A16.6 16.6 0 0 0 2 12s3.5 7 10 7a9.6 9.6 0 0 0 4.4-1.1M9.9 9.9a3 3 0 0 0 4.2 4.2" />
              </svg>
            {/if}
          </button>
        </span>
      </label>
      {#if setup}
        <label class="lg-field">
          <span class="lg-label">비밀번호 확인</span>
          <span class="lg-input">
            <span class="lg-ic">
              <svg viewBox="0 0 24 24" width="20" height="20" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
                <rect x="4" y="11" width="16" height="10" rx="2.5" /><path d="M8 11V8a4 4 0 0 1 8 0v3" />
              </svg>
            </span>
            <input type={see ? "text" : "password"} bind:value={pw2} placeholder="비밀번호 다시 입력" autocomplete="new-password" required />
          </span>
        </label>
      {/if}
      {#if need}
        <label class="lg-field">
          <span class="lg-label">2단계 인증 코드</span>
          <span class="lg-input">
            <!-- svelte-ignore a11y_autofocus -->
            <input bind:value={otp} placeholder="인증 코드" inputmode="numeric" autocomplete="one-time-code" autocapitalize="none" spellcheck="false" maxlength="16" required autofocus />
          </span>
        </label>
      {/if}
      {#if err}<p role="alert" class="lg-err">{err}</p>{/if}
      <button type="submit" disabled={busy || !acct || !pw || (need && !otp) || (setup && !pw2)} class="lg-btn">
        {#if busy}<span class="lg-spin" aria-label="로그인 중"></span>{:else if setup}관리자 계정 만들기{:else}로그인{/if}
      </button>
      {#if syn && !setup}
        <div class="lg-or" aria-hidden="true"><span>또는</span></div>
        <button type="button" class="lg-alt" disabled={busy} onclick={swap}>
          {#if prov === "app"}
            <svg viewBox="0 0 24 24" width="18" height="18" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
              <rect x="3" y="4" width="18" height="7" rx="2" /><rect x="3" y="13" width="18" height="7" rx="2" /><path d="M7 7.5h.01M7 16.5h.01" />
            </svg>
            Synology 계정으로 로그인
          {:else}
            앱 계정으로 로그인
          {/if}
        </button>
      {/if}
    </form>
    <p class="lg-ver">버전 {GXV}</p>
  </div>
</main>

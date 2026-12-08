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
    otp = $state(""),
    need = $state(false);
  function setProv(v) {
    if (prov === v) return;
    prov = v;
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

<!-- 0.87.7 (앱과 같게): 색 번짐 바탕, "photos" · "내 서버에 로그인하세요", 앱 계정/Synology 계정 칩, 둥근 입력칸 -->
<main class="lg-root lg-pt">
  <div class="lg-bg" aria-hidden="true"></div>
  <div class="lg-wrap">
    <header class="lg-head">
      <div class="lg-logo lg-logo-img">
        <img src="/icons/icon-192.png?v=5" alt="" width="88" height="88" draggable="false" />
      </div>
      <h1 class="lg-title">photos</h1>
      <p class="lg-sub">{setup ? "처음 쓸 관리자 계정을 만드세요" : "내 서버에 로그인하세요"}</p>
    </header>
    <form onsubmit={submit} class="lg-form" aria-label={setup ? "관리자 계정 만들기" : "로그인"}>
      {#if syn && !setup}<div class="pt-pills lg-prov" role="group" aria-label="계정 종류">
        <button type="button" class={"pt-pill" + (prov === "app" ? " on" : "")} aria-pressed={prov === "app"} disabled={busy} onclick={() => setProv("app")}>앱 계정</button>
        <button type="button" class={"pt-pill" + (prov === "synology" ? " on" : "")} aria-pressed={prov === "synology"} disabled={busy} onclick={() => setProv("synology")}>Synology 계정</button>
      </div>{/if}
      <label class="lg-field">
        <span class="lg-input">
          <!-- svelte-ignore a11y_autofocus -->
          <input bind:value={acct} placeholder="아이디" aria-label="아이디" autocomplete="username" autocapitalize="none" autocorrect="off" spellcheck="false" maxlength="64" required autofocus />
        </span>
      </label>
      <label class="lg-field">
        <span class="lg-input">
          <input type="password" bind:value={pw} placeholder={setup ? `비밀번호 (${minPw}자 이상)` : "비밀번호"} aria-label="비밀번호" autocomplete={setup ? "new-password" : "current-password"} required />
        </span>
      </label>
      {#if setup}
        <label class="lg-field">
          <span class="lg-input">
            <input type="password" bind:value={pw2} placeholder="비밀번호 다시 입력" aria-label="비밀번호 확인" autocomplete="new-password" required />
          </span>
        </label>
      {/if}
      {#if need}
        <label class="lg-field">
          <span class="lg-input">
            <!-- svelte-ignore a11y_autofocus -->
            <input bind:value={otp} placeholder="2단계 인증 코드" aria-label="2단계 인증 코드" inputmode="numeric" autocomplete="one-time-code" autocapitalize="none" spellcheck="false" maxlength="16" required autofocus />
          </span>
        </label>
      {/if}
      {#if err}<p role="alert" class="lg-err">{err}</p>{/if}
      <button type="submit" disabled={busy || !acct || !pw || (need && !otp) || (setup && !pw2)} class="lg-btn">
        {#if busy}로그인 중…{:else if setup}관리자 계정 만들기{:else}로그인{/if}
      </button>
    </form>
    <p class="lg-ver">버전 {GXV}</p>
  </div>
</main>

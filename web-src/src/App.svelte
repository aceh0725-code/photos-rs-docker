<script>
  // Root: session check, login / logout, account switch.
  import { authApi, HttpError } from "./lib/core/net.js";
  import { gxAcctCheck, gxAcctSwitch, gxLoginOut, gxWipe } from "./lib/core/session.js";
  import { axMem } from "./lib/core/albums.js";
  import { fxMem } from "./lib/core/folders.js";
  import { session, setSession } from "./lib/session.svelte.js";
  import { resetGxLastAcct } from "./lib/core/session.js";
  import Login from "./Login.svelte";
  import Shell from "./Shell.svelte";
  import Main from "./Main.svelte";

  (async () => {
    try {
      const sx = await authApi.session();
      gxAcctCheck(sx);
      setSession(sx);
    } catch (f) {
      if (f instanceof HttpError && f.status === 401) setSession(null);
      else {
        // 0.77.2: 왜 못 열었는지 화면에 적는다 (서버가 답한 코드인지, 요청이 아예 닿지 않았는지)
        why = f instanceof HttpError ? `서버 응답 ${f.status}` : `요청이 서버에 닿지 않았습니다 (${(f && f.message) || "알 수 없는 오류"})`;
        session.pending = false;
        session.error = true;
        // 앱 서버가 살아 있는지 따로 물어본다: 닿으면 주소·네트워크가 아니라 서버 안쪽 문제다
        fetch("/healthz", { cache: "no-store" })
          .then((r) => (hz = r.ok ? "앱 서버에는 닿습니다 (healthz 정상)" : `앱 서버 상태 확인 응답 ${r.status}`))
          .catch(() => (hz = "앱 서버에 닿지 않습니다. 이 기기의 네트워크(와이파이·VPN·테일스케일)와 접속 주소를 확인하세요."));
      }
    }
  })();

  let why = $state(""),
    hz = $state("");
  async function onLogin(acct, pw, otp, prov) {
    const m = await authApi.login(acct, pw, otp, prov);
    if (gxAcctSwitch(m)) return;
    const go = gxLoginOut();
    setSession(m);
    go && go();
  }
  async function onLogout() {
    const lo2 = authApi.logout();
    gxWipe(true);
    resetGxLastAcct();
    try {
      localStorage.removeItem("gx.tl");
      localStorage.removeItem("gx.map");
      localStorage.removeItem("gx.fx1");
      localStorage.removeItem("gx.ax1");
      axMem.list = null;
      axMem.det.clear();
      axMem.acct = null;
      fxMem.cache.clear();
      fxMem.stats.clear();
      fxMem.names.clear();
      fxMem.acct = null;
      window.caches && Promise.all([caches.delete("gallery-thumbs"), caches.delete("gallery-mid")]);
    } catch { /* 의도: 저장소를 쓸 수 없는 환경(사생활 보호 모드 등)이면 건너뜀 */ }
    setSession(null);
    lo2.then(() => location.reload());
  }
  const shellHint = (() => {
    try {
      return localStorage.getItem("gx.s") === "1";
    } catch {
      return false;
    }
  })();
  $effect(() => {
    if (session.pending) return;
    try {
      localStorage.setItem("gx.s", session.data ? "1" : "0");
    } catch { /* 의도: 저장소를 쓸 수 없는 환경(사생활 보호 모드 등)이면 건너뜀 */ }
  });
</script>

{#if session.pending}
  {#if shellHint}<Shell />{:else}<div class="lg-root"></div>{/if}
{:else if session.error}
  <div class="gx-noconn" role="alert">
    <p>서버에 연결할 수 없습니다.</p>
    {#if why}<p class="gx-noconn-d">{why}</p>{/if}
    {#if hz}<p class="gx-noconn-d">{hz}</p>{/if}
    <p class="gx-noconn-d">{location.origin}</p>
    <button type="button" class="gx-noconn-b" onclick={() => location.reload()}>다시 시도</button>
  </div>
{:else if session.data}
  <Main session={session.data} {onLogout} />
{:else}
  <Login {onLogin} />
{/if}

<script>
  // 공유 링크 주소의 앞부분. 비워 두면 지금 앱을 연 주소를 쓴다 (테일넷 주소로 열고 있으면 그대로 테일넷 주소가 된다).
  // 링크 만들기 창(screens/tools.js)의 linkBase() 가 같은 저장 값(gx.shareBase)을 읽는다.
  const KEY = "gx.shareBase";
  const read = () => {
    try {
      return window.localStorage.getItem(KEY) || "";
    } catch {
      return "";
    }
  };
  let saved = $state(read());
  let v = $state(read());
  let msg = $state("");
  const base = $derived((saved || window.location.origin).replace(/\/+$/, ""));
  const local = $derived(/^(localhost|127\.|10\.|192\.168\.|172\.(1[6-9]|2\d|3[01])\.)/.test(hostOf(base)) || /\.local$/.test(hostOf(base)));
  function hostOf(u) {
    try {
      return new URL(u).hostname;
    } catch {
      return "";
    }
  }
  const flash = (t) => {
    msg = t;
    setTimeout(() => (msg = ""), 1800);
  };
  function save() {
    let x = v.trim().replace(/\/+$/, "");
    if (!x) return reset();
    if (!/^https?:\/\//i.test(x)) x = "https://" + x;
    try {
      new URL(x);
    } catch {
      flash("주소 형식이 맞지 않아요");
      return;
    }
    try {
      window.localStorage.setItem(KEY, x);
    } catch {
      flash("저장하지 못했어요");
      return;
    }
    saved = v = x;
    flash("저장했어요");
  }
  function reset() {
    try {
      window.localStorage.removeItem(KEY);
    } catch {
      /* 의도: 저장소를 못 쓰면 그대로 둔다 */
    }
    saved = v = "";
    flash("앱을 연 주소로 되돌렸어요");
  }
</script>

<div class="gs-sec"><span>공유 링크 주소</span></div>
<div class="gs-rows">
  <div class="gs-row gs-col">
    <div class="gx-col">
      <span class="gs-k">지금 쓰는 주소</span>
      <span class="gs-sm">{base}{saved ? "" : " (앱을 연 주소)"}</span>
    </div>
    <input class="ft-in" type="url" inputmode="url" autocomplete="off" autocapitalize="off" placeholder="https://nas.tailnet-xxxx.ts.net" bind:value={v} onkeydown={(e) => e.key === "Enter" && save()} />
    <div class="gs-lk-b">
      <button type="button" class="ft-btn ft-pri" onclick={save}>저장</button>
      {#if saved}<button type="button" class="ft-btn" onclick={reset}>앱을 연 주소로</button>{/if}
    </div>
    {#if msg}<span class="gs-sm" role="status">{msg}</span>{/if}
    {#if local}<span class="gs-sm gs-lk-w">집 안 주소라 같은 네트워크에서만 열려요. 받는 사람이 테일스케일로 접속한다면 NAS의 테일스케일 주소로 바꿔 주세요.</span>{/if}
  </div>
</div>

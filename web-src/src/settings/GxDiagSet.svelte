<script>
  import { sh } from "../lib/core/shared.js";
  import { untrack } from "svelte";
  import { text } from "../lib/dom.js";
  import { watch } from "../lib/hooks.svelte.js";
  import { jankRecord } from "../lib/jank.js";
let n = $state.raw((() => (sh.GxDiag ? sh.GxDiag.counts() : {}))());
const setN = (v) => { n = typeof v === "function" ? v(n) : v; };
let on = $state.raw((() => !!(sh.GxDiag && sh.GxDiag.fpsOn()))());
const setOn = (v) => { on = typeof v === "function" ? v(on) : v; };
let msg = $state.raw(null);
let msgT = 0;
// 알림은 기록 수 자리에 잠깐 보였다가 돌아간다
const setMsg = (v) => { msg = typeof v === "function" ? v(msg) : v; clearTimeout(msgT); if (msg && msg !== "만드는 중…") msgT = setTimeout(() => (msg = null), 3000); };
watch(() => [], () => {
    const t = setInterval(
      () => sh.GxDiag && setN(sh.GxDiag.counts()),
      2000,
    );
    return () => clearInterval(t);
  });


const D = $derived(sh.GxDiag);
// 0.65.0: 기록·앨범 열고 닫기와 지도 시트 정착을 예전(0.64.0) 그리는 방식으로 돌려 실기기에서 비교한다 (움직이는 길은 같다)
let oldFx = $state.raw((() => { try { return localStorage.getItem("gx.fx.old") === "1"; } catch { return false; } })());
let solid = $state.raw((() => { try { return localStorage.getItem("gx.pill.solid") === "1"; } catch { return false; } })());
const setSolid = (v) => {
    solid = v;
    try { v ? localStorage.setItem("gx.pill.solid", "1") : localStorage.removeItem("gx.pill.solid"); } catch { /* 저장 못 하면 이번 화면에서만 */ }
    document.documentElement.classList.toggle("gx-solid", v);
  };
const setOldFx = (v) => { oldFx = v; try { v ? localStorage.setItem("gx.fx.old", "1") : localStorage.removeItem("gx.fx.old"); } catch { /* 저장 못 하면 이번 화면에서만 */ } };
</script>


{#snippet ico(d)}<svg viewBox="0 0 24 24" width="20" height="20" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path {d}></path></svg>{/snippet}
<!-- 0.55.8 (사용자 요청): 여러 줄 행 대신 한 줄. 왼쪽에 기록 수, 오른쪽에 아이콘 버튼 (저장·복사·프레임 측정·지우기). -->
{#if !D}{:else}<div
  class="gs-sec"><span>실기기 진단</span></div><div
  class="gs-rows"><div
    class="gs-row"><div
      class="gx-col"><span
        class="gs-k">진단 정보</span><span
        class="gs-sm"
        role="status">{#if msg}{text(msg)}{:else}{text(`오류 ${n.err || 0} \xB7 끊김 ${n.lt || 0} \xB7 핀치 ${n.pinch || 0}` +
              (n.fps ? ` \xB7 프레임 ${n.fps}` : ""))}{/if}</span></div><div
      class="gs-icos"><button
      type="button"
      class="gs-ico"
      title="파일로 저장"
      aria-label="진단 정보 파일로 저장"
      onclick={() => {
              setMsg("만드는 중…");
              D.download()
                .then(() => setMsg("파일로 저장했어요"))
                .catch(() => setMsg("저장하지 못했어요"));
            }}>{@render ico("M12 4v11M7 10l5 5 5-5M5 20h14")}</button><button
      type="button"
      class="gs-ico"
      title="복사"
      aria-label="진단 정보 복사"
      onclick={() =>
              D.copy().then((ok) => setMsg(ok ? "복사했어요" : "복사하지 못해요. 파일로 저장을 쓰세요"))}>{@render ico("M9 9h10v11H9zM5 15V4h10")}</button><button
      type="button"
      class="gs-ico"
      title="기록 지우기"
      aria-label="진단 기록 지우기"
      onclick={() => {
              D.reset();
              setN(D.counts());
              setMsg("지웠어요");
            }}>{@render ico("M4 7h16M10 11v6M14 11v6M6 7l1 13h10l1-13M9 7V4h6v3")}</button></div></div><div
    class="gs-row"><div
      class="gx-col"><span
        class="gs-k">프레임 측정</span><span
        class="gs-sm">켠 뒤 핀치·스크롤을 해 보고 위에서 저장해요</span></div><button
      type="button"
      class={"gs-sw" + (on ? " on" : "")}
      role="switch"
      aria-checked={on}
      aria-label="프레임 측정"
      onclick={() => {
              D.fps(!on);
              setOn(!on);
              setMsg(on ? "프레임 측정을 껐어요" : "프레임 측정을 켰어요. 써 본 뒤 저장하세요");
            }}><span
        class="gs-sw-k"
        aria-hidden="true"></span></button></div><div
    class="gs-row"><div
      class="gx-col"><span
        class="gs-k">동작 끊김 기록</span><span
        class="gs-sm">누르면 설정이 닫히고 3초 뒤부터 8초 동안, 끊기는 동작을 하는 사이를 기록해요. 끝나면 복사할 수 있어요</span></div><button
      type="button"
      class="gs-act"
      onclick={() => jankRecord()}>시작</button></div><div
    class="gs-row"><div
      class="gx-col"><span
        class="gs-k">전환 비교: 예전 방식</span><span
        class="gs-sm">켜면 기록·앨범 열고 닫기와 지도 시트 정착을 0.64.0 방식으로 그려요. 끊김 기록을 켜고 끈 상태로 각각 재 보세요</span></div><button
      type="button"
      class={"gs-sw" + (oldFx ? " on" : "")}
      role="switch"
      aria-checked={oldFx}
      aria-label="전환 비교: 예전 방식"
      onclick={() => {
              setOldFx(!oldFx);
              setMsg(oldFx ? "예전 방식으로 그려요" : "새 방식으로 그려요");
            }}><span
        class="gs-sw-k"
        aria-hidden="true"></span></button></div><div
    class="gs-row"><div
      class="gx-col"><span
        class="gs-k">알약 배경: 불투명</span><span
        class="gs-sm">켜면 위·아래 알약의 흐림(blur) 대신 거의 불투명한 배경을 써요. 끊김 기록을 켜고 끈 상태로 각각 재 보세요</span></div><button
      type="button"
      class={"gs-sw" + (solid ? " on" : "")}
      role="switch"
      aria-checked={solid}
      aria-label="알약 배경: 불투명"
      onclick={() => setSolid(!solid)}><span
        class="gs-sw-k"
        aria-hidden="true"></span></button></div></div>{/if}

<script>
  import { sh } from "../lib/core/shared.js";
  import { untrack } from "svelte";
  import { text, noFalse } from "../lib/dom.js";
  import { watch } from "../lib/hooks.svelte.js";
let on = $state.raw((() => {
      try {
        return localStorage.getItem("gx.ge") !== "0";
      } catch {
        return true;
      }
    })());
const setOn = (v) => { on = typeof v === "function" ? v(on) : v; };
let log = $state.raw((() =>
      sh.GxGE && sh.GxGE.perfLog ? sh.GxGE.perfLog() : [])());
let msg = $state.raw(null);
const setMsg = (v) => { msg = typeof v === "function" ? v(msg) : v; };
const last = $derived(log[log.length - 1]);


const tog = () => {
    const v = !on;
    try {
      v ? localStorage.removeItem("gx.ge") : localStorage.setItem("gx.ge", "0");
    } catch { /* 의도: 저장소를 쓸 수 없는 환경(사생활 보호 모드 등)이면 건너뜀 */ }
    setOn(v);
    setMsg("다시 불러와서 적용해요");
    setTimeout(() => location.reload(), 700);
  };

const copy = () => {
    const t = JSON.stringify(log, null, 1);
    (navigator.clipboard
      ? navigator.clipboard.writeText(t)
      : Promise.reject()
    ).then(
      () =>
        setMsg(
          "기록을 복사했어요. 대화창에 붙여 넣어 주세요",
        ),
      () => setMsg("복사하지 못했어요"),
    );
  };

const sum = $derived(last
    ? `최근 ${log.length}회 \xB7 마지막 ${last.from}→${last.to}열 \xB7 첫 프레임 ${last.firstFrameMs}ms \xB7 프레임 계산 평균 ${last.workAvgMs}ms(상위 5% ${last.workP95Ms}ms) \xB7 정착 프레임 평균 ${last.avgFrameMs}ms \xB7 끊긴 프레임 ${Math.round((last.dropRatio || 0) * 100)}%`
    : "아직 기록이 없어요. 타임라인에서 핀치해 보세요");
</script>


<div
  class="gs-sec"><span>그리드</span></div><div
  class="gs-rows"><div
    class="gs-row"><div
      class="gx-col"><span
        class="gs-k">가변 블록 그리드 엔진</span><span
        class="gs-sm">타임라인 배치·핀치 전환. 끄면 예전 방식으로 돌아가요</span></div><button
      type="button"
      class={"gs-sw" + (on ? " on" : "")}
      role="switch"
      aria-checked={on}
      aria-label="가변 블록 그리드 엔진"
      onclick={tog}><span
        class="gs-sw-k"
        aria-hidden="true"></span></button></div><div
    class="gs-row"><div
      class="gx-col"><span
        class="gs-k">핀치 성능 기록</span><span
        class="gs-sm">{text(sum)}</span></div><button
      type="button"
      class="gs-act"
      onclick={copy}
      disabled={noFalse(!log.length)}>복사</button></div></div>{#if msg}<div
  class="gs-hint">{text(msg)}</div>{/if}

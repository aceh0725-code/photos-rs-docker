<script>
  import { sh } from "../lib/core/shared.js";
  import { untrack } from "svelte";
  import { text } from "../lib/dom.js";
  import { watch } from "../lib/hooks.svelte.js";
  import { hereOn, hereSet } from "../lib/core/here.js";
  import { mxHeatLv, setMxHeatLv, mxHeatAll, mxHeatInt } from "../lib/core/map-heat.js";
let { part = "look" } = $props();
let th2 = $state.raw((() => {
      try {
        return localStorage.getItem("gx.theme") || "system";
      } catch {
        return "system";
      }
    })());
const setTh = (v) => { th2 = typeof v === "function" ? v(th2) : v; };
let _s0 = $state.raw(0);
const fh2 = (v) => { _s0 = typeof v === "function" ? v(_s0) : v; };
// 0.61.0 (사용자 요청): 지도 메뉴에 있던 "히트맵 강도" 를 여기로. 지도가 열려 있으면 바로 다시 칠한다.
let heat = $state.raw(mxHeatLv);
const setHeat = (k) => {
    const v = +k;
    setMxHeatLv(v);
    heat = v;
    try {
      localStorage.setItem("mx.heat", String(v));
    } catch { /* 의도: 저장소를 쓸 수 없는 환경(사생활 보호 모드 등)이면 건너뜀 */ }
    try {
      sh.mxMap && mxHeatAll(sh.mxMap, "heatmap-intensity", mxHeatInt());
    } catch { /* 의도: 지도·WebGL 객체가 이미 정리된 뒤에 불려도 무시 */ }
  };
const lg = $derived(sh.gxLangSetting ? sh.gxLangSetting() : "system");


const setTheme = (v) => {
    setTh(v);
    try {
      v === "system"
        ? localStorage.removeItem("gx.theme")
        : localStorage.setItem("gx.theme", v);
    } catch { /* 의도: 저장소를 쓸 수 없는 환경(사생활 보호 모드 등)이면 건너뜀 */ }
    const r = document.documentElement;
    v === "system"
      ? r.removeAttribute("data-theme")
      : r.setAttribute("data-theme", v);
    window.__gxThemeMeta && window.__gxThemeMeta();
  };
</script>


{#snippet seg(cur, opts, on)}<div
  class="gs-seg"
  style={`--n:${opts.length}`}
  role="group">{#each opts as [k, l] (k)}<button
    type="button"
    class={"gs-segb" + (cur === k ? " on" : "")}
    aria-pressed={cur === k}
    onclick={() => on(k)}>{text(l)}</button>{/each}</div>{/snippet}
{#if part !== "lang"}<div
  class="gs-sec"><span>테마</span></div><div
  class="gs-rows"><div
    class="gs-row gs-segrow"><span class="gs-k">색상 모드</span>{@render seg(th2, [
            ["system", "시스템"],
            ["light", "화이트"],
            ["dark", "다크"],
          ], setTheme)}</div></div><div
  class="gs-sec"><span>알림</span></div><div
  class="gs-rows"><div
    class="gs-row"><div
      class="gx-col"><span
        class="gs-k">시작할 때 현재 위치 알림</span><span
        class="gs-sm">기록을 세울 수 있거나 처음 와 보는 곳이면 알려요. 위치 권한이 이미 허용된 경우에만, 3시간에 한 번</span></div><button
      type="button"
      class={"gs-sw" + (hereOn() ? " on" : "")}
      role="switch"
      aria-checked={hereOn()}
      aria-label="시작할 때 현재 위치 알림"
      onclick={() => {
              hereSet(!hereOn());
              fh2((x) => x + 1);
            }}><span
        class="gs-sw-k"
        aria-hidden="true"></span></button></div></div><div
  class="gs-sec"><span>지도</span></div><div
  class="gs-rows"><div
    class="gs-row gs-segrow"><div
      class="gx-col"><span
        class="gs-k">지도 히트맵 강도</span><span
        class="gs-sm">지도에서 사진이 모인 곳을 칠하는 색의 진하기</span></div>{@render seg(String(heat), [
            ["0", "낮음"],
            ["1", "보통"],
            ["2", "높음"],
          ], setHeat)}</div></div>{:else}<div
  class="gs-sec"><span>언어</span></div><div
  class="gs-rows"><div
    class="gs-row gs-col">{@render seg(lg, [
            ["system", "시스템"],
            ["ko", "한국어"],
            ["en", "English"],
            ["zh", "\u4E2D\u6587"],
            ["ja", "\u65E5\u672C\u8A9E"],
          ], (v) => sh.gxSetLang && sh.gxSetLang(v))}</div></div>{/if}

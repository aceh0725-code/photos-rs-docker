<script>
  import { untrack } from "svelte";
  import { text, styleStr, noFalse, attachRef } from "../lib/dom.js";
  import { mxCqYf, mxYfRef, mxCqDay } from "../lib/core/map-cq.js";
  import { setMxCqYf } from "../lib/core/map-cq.js";
  import { watch, _init } from "../lib/hooks.svelte.js";
  import MxCqCard from "../map/MxCqCard.svelte";
let { cq, tz, onGo, cols } = $props();
let yf = $state.raw(_init(mxCqYf));
const setYfS = (v) => { yf = typeof v === "function" ? v(yf) : v; };
const setYf = (y) => {
      setMxCqYf(y);
      setYfS(y);
    };


const tab = $derived(cq.tab || "c");

const yrs = $derived(Object.keys(cq.yc || {})
      .map(Number)
      .filter((y) => cq.yc[y] > 0)
      .sort((a, c) => c - a));

const yb = $derived(Math.min(30, Math.max(0, yf - 2e3)));

// 목록(L)은 묶음을 다 받은 뒤(st: "ready")에만 있다. 받는 중에는 빈 목록으로 본다 (0.60.28: 예전에는 여기서 오류가 났다).
const arr = $derived(!cq.L ? [] : yf ? cq.L[tab].filter((it) => (it.ym >> yb) & 1) : cq.L[tab]);

const yr = (t) =>
      t ? mxCqDay(t, tz, { year: "numeric" }) : "날짜 없음";

const groups = $derived(yf
    ? arr.length
      ? [{ y: yf + "년 방문", yy: yf, a: arr }]
      : []
    : []);

$effect.pre(() => {
  if (!yf) {
    const by = new Map(),
      none = [];
    for (const it of arr) {
      let any = false;
      for (const y of yrs)
        if ((it.ym >> Math.min(30, Math.max(0, y - 2e3))) & 1) {
          any = true;
          let l = by.get(y);
          if (!l) by.set(y, (l = []));
          l.push(it);
        }
      if (!any) none.push(it);
    }
    for (const y of yrs)
      if (by.has(y)) groups.push({ y: String(y), yy: y, a: by.get(y) });
    if (none.length) groups.push({ y: "날짜 없음", a: none });
  }
});
</script>


{#if cq.st !== "ready"}<div
  class="mx-cql"><p
    class="mx-cq-hint">불러오는 중…</p></div>{:else}<div
  class="mx-cql">{#if tab === "c" &&
      cq.L.w}<p
    class="mx-cq-sum">{"전 세계 "}<b>{`${cq.L.w.total}개국 중 ${cq.L.w.n}개국`}</b>{#if cq.L.w.o > 0}{` \xB7 그 밖의 지역 ${cq.L.w.o}곳`}{/if}</p>{/if}{#if yrs.length > 0}<div
    class="mx-cq-yf"
    {@attach attachRef(mxYfRef)}
    role="group"
    aria-label="방문한 해">{#each [0, ...yrs] as y (y)}<button
      type="button"
      class={y === yf ? "on" : ""}
      title={noFalse(y
                ? `${y}년 위치 사진 ${Number(cq.yc[y]).toLocaleString("ko-KR")}장`
                : "")}
      onclick={() => setYf(y)}>{#if y}{String(y)}{:else}전체{/if}</button>{/each}</div>{/if}{#if cq.fetch}<p
    class="mx-cq-hint">{`도시 경계 받는 중 ${cq.fetch.done}/${cq.fetch.total}…`}</p>{/if}{#if !cq.fetch &&
      cq.bad &&
      cq.bad.length > 0}<p
    class="mx-cq-hint">{`${cq.bad.slice(0, 2).join("\xB7")}${cq.bad.length > 2 ? " 등" : ""} 도시 경계는 아직 없어요. 나라 단위로는 모두 표시돼요`}</p>{/if}{#if !arr.length}<p
    class="mx-cq-hint">{#if tab === "c"}GPS 가 있는 사진이 아직 없어요{:else}도시 경계가 있는 나라(한국, 받아 둔 나라)에서 찍은 사진이 아직 없어요{/if}</p>{/if}{#each groups as g (g.y)}<section
    class="mx-cq-g"><h3>{text(g.y)}<small>{` ${g.a.length}곳`}</small></h3><div
      class={"mx-cq-grid mx-cq-n" + cols + (tab === "c" ? " mx-cq-w" : "")}
      style={styleStr({ gridTemplateColumns: `repeat(${cols},minmax(0,1fr))` })}>{#each g.a as it (it.key)}<MxCqCard {it} gy={g.y} yy={g.yy || 0} lvd={cq.lvd} {tz} on={!!cq.sel &&
                cq.sel.id === it.id &&
                cq.sel.kr === it.kr &&
                (cq.sel.yy || 0) === (g.yy || 0)} wide={tab === "c"} {onGo} />{/each}</div></section>{/each}</div>{/if}

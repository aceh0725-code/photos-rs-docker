<script>
  import { untrack } from "svelte";
  import { text, styleStr, noFalse, attachRef } from "../lib/dom.js";
  import { mxCqYf, mxYfRef, mxCqDay } from "../lib/core/map-cq.js";
  import { setMxCqYf } from "../lib/core/map-cq.js";
  import { watch, _init } from "../lib/hooks.svelte.js";
  import MxCqCard from "../map/MxCqCard.svelte";
let { cq, tz, onGo, cols, rows = false, fpC = null, onFpC } = $props();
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

// 발자취 화면(rows, 앱과 같게): 나라 목록 → 나라를 누르면 그 나라의 도시 목록. 사진 많은 순
const fpAll = $derived(!rows || !cq.L ? [] : fpC ? cq.L.k.filter((it) => it.iso === fpC.iso) : cq.L.c);
const fpArr = $derived((yf ? fpAll.filter((it) => (it.ym >> yb) & 1) : fpAll).slice().sort((a, b) => b.n - a.n));
const pin = "M12 21s-7-6.2-7-11a7 7 0 1 1 14 0c0 4.8-7 11-7 11zM12 7.5a2.5 2.5 0 1 0 0 5 2.5 2.5 0 1 0 0-5z";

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


{#snippet fpRow(d, name, sub, go)}<button type="button" class="mx-fpr" onclick={go}><svg viewBox="0 0 24 24" width="24" height="24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path {d} /></svg><span><b>{text(name)}</b>{#if sub}<small>{sub}</small>{/if}</span></button>{/snippet}
{#if cq.st !== "ready"}<div
  class="mx-cql"><p
    class="mx-cq-hint">{rows ? "사진 위치를 세는 중이에요" : "불러오는 중…"}</p></div>{:else if rows}<div
  class="mx-cql mx-fp">{#if yrs.length > 1}<div class="mx-fpy" role="group" aria-label="방문한 해">{#each [0, ...yrs] as y (y)}<button type="button" class={y === yf ? "on" : ""} onclick={() => setYf(y)}>{y ? y + "년" : "전체"}</button>{/each}</div>{/if}{#if fpC}{@render fpRow("M12 3a9 9 0 1 0 0 18 9 9 0 0 0 0-18zM3 12h18M12 3c2.5 2.6 3.8 5.6 3.8 9s-1.3 6.4-3.8 9c-2.5-2.6-3.8-5.6-3.8-9S9.5 5.6 12 3z", `${fpC.name} 사진 모두 보기`, "", () => onGo({ ...fpC.it, yy: yf }))}{#if !fpAll.length}<p class="mx-cq-hint">{cq.fetch ? "도시 경계를 받는 중이에요. 잠시 뒤 다시 확인해 주세요" : "이 나라의 도시 경계는 아직 없어요"}</p>{/if}{:else if cq.L.w}<p class="mx-fps">{`${cq.L.w.all}개국 중 ${fpArr.length}개국`}</p>{/if}{#if fpAll.length && !fpArr.length}<p class="mx-cq-hint">위치가 있는 사진이 없어요</p>{/if}{#each fpArr as it (it.key)}{@render fpRow(pin, it.name, yf ? `${yf}년에 방문` : `${Number(it.n).toLocaleString("ko-KR")}장 · ${Number(it.cells).toLocaleString("ko-KR")}곳`, () => (fpC ? onGo({ ...it, yy: yf }) : onFpC({ iso: it.iso, name: it.name, it })))}{/each}</div>{:else}<div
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

<style>
  .mx-fpr { display: flex; align-items: center; gap: 20px; width: 100%; min-height: 64px; padding: 8px 4px 8px 8px; border: 0; background: none; color: var(--bx-t1); font: inherit; text-align: left; cursor: pointer; }
  .mx-fpr svg { flex: none; color: var(--bx-t2); }
  .mx-fpr span { display: flex; flex-direction: column; min-width: 0; }
  .mx-fpr b { font-size: 16px; font-weight: 400; }
  .mx-fpr small { font-size: 13px; color: var(--bx-t2); }
  .mx-fps { margin: 0; padding: 8px 12px; color: var(--bx-t2); font-size: 14px; }
  .mx-fpy { display: flex; gap: 8px; overflow-x: auto; padding: 4px 4px 8px; scrollbar-width: none; }
  .mx-fpy button { flex: none; height: 32px; padding: 0 14px; border: 1px solid var(--bx-line, rgba(127,127,127,.35)); border-radius: 8px; background: none; color: var(--bx-t1); font: inherit; font-size: 14px; cursor: pointer; }
  .mx-fpy button.on { background: #e2e0fa; border-color: transparent; }
  @media (prefers-color-scheme: dark) { :global(:root:not([data-theme="light"])) .mx-fpy button.on { background: #2b2950; } }
  :global(:root[data-theme="dark"]) .mx-fpy button.on { background: #2b2950; }
</style>

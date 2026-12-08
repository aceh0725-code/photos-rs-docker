<script>
  // 지도 시간 범위 (앱 MapScreen 의 TimeRange 와 같게): 사진이 있는 첫 달부터 마지막 달까지 두 손잡이로 고르고, 손을 떼면 onWin
  import { mxTimeRange, mxSc } from "../lib/core/map-data.js";
  import { watch } from "../lib/hooks.svelte.js";
  let { tz, onWin } = $props();
  let months = $state.raw(null),
    failed = $state(false),
    a = $state(0),
    b = $state(0);
  watch(() => [], () => {
    let dead = false, tm = 0, tries = 0;
    const go = () =>
      mxTimeRange(mxSc)
        .then((d) => {
          if (dead) return;
          if (d && d.pending && ++tries <= 24) return void (tm = setTimeout(go, 1500));
          const m = ((d && d.months) || []).map((x) => x[0]).sort();
          months = m;
          a = 0;
          b = Math.max(0, m.length - 1);
        })
        .catch(() => { if (!dead) failed = true; });
    go();
    return () => { dead = true; clearTimeout(tm); };
  });
  const ym = (k) => `${+k.slice(0, 4)}년 ${+k.slice(5, 7)}월`;
  // 그 달 1일 0시(서버 시간대)의 UTC 시각
  function at(k, plus) {
    const y = +k.slice(0, 4), m = +k.slice(5, 7) - 1 + plus,
      u = Date.UTC(y, m, 1);
    try {
      const p = new Intl.DateTimeFormat("en-US", { timeZone: tz, hourCycle: "h23", year: "numeric", month: "2-digit", day: "2-digit", hour: "2-digit", minute: "2-digit" }).formatToParts(new Date(u)),
        g = (t) => +p.find((x) => x.type === t).value;
      return new Date(u - (Date.UTC(g("year"), g("month") - 1, g("day"), g("hour"), g("minute")) - u)).toISOString();
    } catch {
      return new Date(u).toISOString();
    }
  }
  const pick = () => onWin({ f: at(months[a], 0), t: at(months[b], 1) }, true);
  const fill = $derived(months && months.length > 1 ? { l: (a / (months.length - 1)) * 100, r: (b / (months.length - 1)) * 100 } : null);
</script>

<div class="mx-rg">{#if !months || months.length < 2}<p>{failed ? "기간을 불러오지 못했어요" : !months ? "불러오는 중…" : "기간을 나눌 만큼 사진이 없어요"}</p>{:else}<p>{`${ym(months[a])} ~ ${ym(months[b])}`}</p><div class="mx-rg-s" style={`--l:${fill.l}%;--r:${fill.r}%`}><i></i><input type="range" min="0" max={months.length - 1} step="1" value={a} aria-label="시작 달" oninput={(e) => { a = Math.min(+e.currentTarget.value, b); e.currentTarget.value = String(a); }} onchange={pick} /><input type="range" min="0" max={months.length - 1} step="1" value={b} aria-label="끝 달" oninput={(e) => { b = Math.max(+e.currentTarget.value, a); e.currentTarget.value = String(b); }} onchange={pick} /></div>{/if}</div>

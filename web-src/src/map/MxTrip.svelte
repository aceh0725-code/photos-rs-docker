<script>
  import { mxNum } from "../lib/core/map-core.js";
  import { tripDates, tripPlace, tripDay } from "../lib/core/trips.js";
// 0.88.12 (앱 0.21.23 TripPlan.kt TripPicker 와 같게): 여행 경로 모드의 아래 고르기. 위 줄은 고른 여행의 [전체] [1일차 3.2]…, 아래 줄은 여행 카드
let { trips, names, sel, day, onTrip, onDay } = $props();
const t = $derived(sel >= 0 ? trips[sel] : null);
</script>

<div class="mx-trp">
  {#if t}<div class="mx-trp-row mx-trp-days"><button type="button" class={"mx-trp-chip" + (day < 0 ? " on" : "")} onclick={() => onDay(-1)}>전체</button>{#each t.days as d (d)}<button type="button" class={"mx-trp-chip" + (day === d ? " on" : "")} onclick={() => onDay(d)}><b>{`${d - t.d0 + 1}일차`}</b><span>{tripDay(d)}</span></button>{/each}</div>{/if}
  <div class="mx-trp-row">{#each trips as x, i (x.d0)}<button type="button" class={"mx-trp-card" + (i === sel ? " on" : "")} onclick={() => onTrip(i)}><b>{tripPlace(x, names)}</b><span>{tripDates(x)}</span><span>{`사진 ${mxNum(x.photos)}장 · ${x.d1 - x.d0}일`}</span></button>{/each}</div>
</div>

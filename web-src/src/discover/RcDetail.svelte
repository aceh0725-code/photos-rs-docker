<script>
  import { sh } from "../lib/core/shared.js";
  import { untrack } from "svelte";
  import { text, styleStr, attachRef } from "../lib/dom.js";
  import { axApi, gxGridScrubLabel } from "../lib/core/albums.js";
  import { rcScope } from "../lib/core/discover.js";
  import { gxUnhideNow } from "../lib/core/session.js";
  import { closeOnBack, watch } from "../lib/hooks.svelte.js";
  import jp from "../viewer/Viewer.svelte";
  import GxGrid from "../ui/GxGrid.svelte";
  import GxScrub from "../ui/GxScrub.svelte";
  import HeroBlock from "../ui/HeroBlock.svelte";
  import { viewerReturn } from "../lib/viewer-return.js";
let { card, from, scope, tz, onClose } = $props();
watch(() => [], () => {
    const r = document.querySelector(".rc-detail");
    r && sh.GxMod.heroIn(r, from);
  });
let items = $state.raw([]);
const setItems = (v) => { items = typeof v === "function" ? v(items) : v; };
let next = $state.raw(void 0);
const setNext = (v) => { next = typeof v === "function" ? v(next) : v; };
let total = $state.raw(null);
const setTotal = (v) => { total = typeof v === "function" ? v(total) : v; };
let err = $state.raw(null);
const setErr = (v) => { err = typeof v === "function" ? v(err) : v; };
let lead = $state.raw(0);
const setLead = (v) => { lead = typeof v === "function" ? v(lead) : v; };
let width = $state.raw(0);
const setWidth = (v) => { width = typeof v === "function" ? v(width) : v; };
let view = $state.raw(null);
const setView = (v) => { view = typeof v === "function" ? v(view) : v; };
const sc2 = { current: null };
const itemsR = { current: [] };
$effect.pre(() => { itemsR.current = items; });
const heroBox = { current: null };
const loading = { current: false };
const api = { current: null };
const nx = { current: void 0 };
const detR = { current: null };
watch(() => [], () => viewerReturn(() => detR.current));
const clR = { current: 0 };
const exit = () => {
    if (clR.current) return;
    clR.current = 1;
    // 닫는 움직임이 시작될 때 뒤 화면을 먼저 제자리(머리글 아래)로: 닫힌 뒤 머리글만큼 내려오지 않게
    gxUnhideNow();
    sh.GxMod.heroOut(detR.current, from, onClose);
  };
closeOnBack(() => (true), () => (exit)());
closeOnBack(() => (view != null), () => (() => setView(null))());
watch(() => [], () => {
    detR.current && (detR.current.__from = from || null);
  });
watch(() => [], () => {
    document.documentElement.classList.add("gx-hidden");
    return () => gxUnhideNow();
  });
watch(() => [], () => {
    const el = sc2.current;
    if (!el) return;
    const ro2 = new ResizeObserver(() => setWidth(el.clientWidth));
    ro2.observe(el);
    setWidth(el.clientWidth);
    const hb = heroBox.current;
    let ro22;
    if (hb) {
      ro22 = new ResizeObserver(() => setLead(hb.offsetHeight));
      ro22.observe(hb);
      setLead(hb.offsetHeight);
    }
    return () => {
      ro2.disconnect();
      ro22 && ro22.disconnect();
    };
  });
function more(first) {
    if (loading.current) return;
    if (!first && !nx.current) return;
    loading.current = true;
    const q = ["scope=" + encodeURIComponent(rcScope(scope)), "limit=90"];
    if (!first && nx.current)
      q.push("cursor=" + encodeURIComponent(nx.current));
    axApi(`/api/discover/records/${card.kind}/photos?` + q.join("&"))
      .then((r) => {
        loading.current = false;
        setItems((l) => (first ? r.items : l.concat(r.items)));
        setNext(r.next_cursor || null);
        if (r.total != null) setTotal(r.total);
        setErr(null);
      })
      .catch((e) => {
        loading.current = false;
        setErr(
          e && e.status === 404
            ? "이 기록은 지금 다시 계산되고 있어요. 잠시 뒤에 열어 주세요"
            : "사진을 불러오지 못했어요",
        );
        setNext(null);
      });
  }
watch(() => [], () => {
    more(true);
  });


const open = (it, ix, e) => {
    const im = e && e.currentTarget && e.currentTarget.querySelector("img");
    sh.gxFrom =
      e && e.currentTarget
        ? {
            id: it.id,
            r: e.currentTarget.getBoundingClientRect(),
            s:
              im && im.complete && im.naturalWidth
                ? im.currentSrc || im.src
                : null,
            nw: im ? im.naturalWidth : 0,
            nh: im ? im.naturalHeight : 0,
          }
        : null;
    setView(ix);
  };

$effect.pre(() => {
  nx.current = next;
});
const C_jp = jp;
</script>


<div
  {@attach attachRef(detR)}
  class="rc-detail"
  role="dialog"
  aria-label={card.title}><div
    {@attach attachRef(sc2)}
    class="rc-scroll"
    data-fx-body="1"><HeroBlock boxRef={heroBox} cover={card.cover} kicker={card.title} title={card.headline} sub={card.sub} geo={card.geo} {from} />{#if width > 0 && items.length}<GxGrid {items} {tz} {width} scrollRef={sc2} apiRef={api} onOpen={open} onMore={() => more(false)} flat={true} {lead} />{/if}{#if !items.length && next === void 0}<div
      class="rc-skel"
      aria-busy="true">{#each Array.from({ length: 12 }) as _, i (i)}<i></i>{/each}</div>{/if}{#if err}<p
      class="ax-note"
      role="alert"
      style={styleStr({ padding: "12px 16px" })}>{text(err)}</p>{/if}<div
      class="h-[env(safe-area-inset-bottom)]"
      style={styleStr({ height: 72 })}></div></div><GxScrub scRef={sc2} labelAt={gxGridScrubLabel(sc2, itemsR, tz)} /><button
    type="button"
    class="rc-back"
    aria-label="기록으로"
    onclick={exit}><svg
      viewBox="0 0 24 24"
      width="22"
      height="22"
      fill="none"
      stroke="currentColor"
      stroke-width="2.2"
      stroke-linecap="round"
      stroke-linejoin="round"
      aria-hidden="true"><path
        d="M19 12H5M12 19l-7-7 7-7"></path></svg></button>{#if view != null && items[view]}<C_jp {items} index={view} timeZone={tz} onIndexChange={setView} onClose={() => setView(null)} />{/if}</div>

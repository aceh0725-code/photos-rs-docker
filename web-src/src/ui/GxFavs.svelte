<script>
  import { sh } from "../lib/core/shared.js";
  import { untrack } from "svelte";
  import { text, styleStr, noFalse, attachRef } from "../lib/dom.js";
  import { axApi, gxGridScrubLabel } from "../lib/core/albums.js";
  import { gxFavS } from "../lib/core/backstack.js";
  import { gxUnhideNow } from "../lib/core/session.js";
  import { closeOnBack, watch, gxUseFav } from "../lib/hooks.svelte.js";
  import jp from "../viewer/Viewer.svelte";
  import GxGrid from "../ui/GxGrid.svelte";
  import { viewerReturn } from "../lib/viewer-return.js";
  import GxScrub from "../ui/GxScrub.svelte";
  import EmptyArt from "../ui/EmptyArt.svelte";
let { tz, onClose, inline, src, title, empty, topPad = 0, items0, busy0 = false, onMore0, days = false } = $props();
// 0.62.8: 검색의 지역·태그·촬영기기 결과처럼 이미 받아 둔 목록도 이 공통 격자로 그린다 (items0)
const own = $derived(items0 !== undefined);
const _favT = gxUseFav();
// 0.59.0: 즐겨찾기·최근추가는 위쪽 제목 줄을 없앴다 (태그 안의 목록은 "#태그" 제목을 남긴다)
const noHead = $derived(!!inline && !(title && String(title).startsWith("#")));
let items = $state.raw([]);
const setItems = (v) => { items = typeof v === "function" ? v(items) : v; };
let next = $state.raw(void 0);
const setNext = (v) => { next = typeof v === "function" ? v(next) : v; };
let total = $state.raw(null);
const setTotal = (v) => { total = typeof v === "function" ? v(total) : v; };
let err = $state.raw(null);
const setErr = (v) => { err = typeof v === "function" ? v(err) : v; };
let width = $state.raw(0);
const setWidth = (v) => { width = typeof v === "function" ? v(width) : v; };
let view = $state.raw(null);
const setView = (v) => { view = typeof v === "function" ? v(view) : v; };
const sc2 = { current: null };
watch(() => [], () => viewerReturn(() => sc2.current));
const itemsR = { current: [] };
$effect.pre(() => { itemsR.current = items; });
const loading = { current: false };
const api = { current: null };
const nx = { current: void 0 };
closeOnBack(() => (!inline), () => (onClose)());
watch(() => [], () => {
    if (inline) return;
    document.documentElement.classList.add("gx-hidden");
    return () => gxUnhideNow();
  });
watch(() => [], () => {
    const el = sc2.current;
    if (!el) return;
    const ro2 = new ResizeObserver(() => setWidth(el.clientWidth));
    ro2.observe(el);
    setWidth(el.clientWidth);
    return () => ro2.disconnect();
  });
function more(first) {
    if (loading.current) return;
    if (!first && !nx.current) return;
    loading.current = true;
    const q = ["limit=90"];
    if (!first && nx.current)
      q.push("cursor=" + encodeURIComponent(nx.current));
    axApi((src || "/api/favorites?") + q.join("&"))
      .then((r) => {
        loading.current = false;
        setItems((l) => (first ? r.items : l.concat(r.items)));
        setNext(r.next_cursor || null);
        if (r.total != null) setTotal(r.total);
        setErr(null);
      })
      .catch(() => {
        loading.current = false;
        setErr(
          "사진을 불러오지 못했어요",
        );
        setNext(null);
      });
  }
watch(() => [], () => {
    if (own) return;
    more(true);
  });
$effect.pre(() => {
  if (items0 === undefined) return;
  const l = items0, b = busy0;
  untrack(() => { setItems(l); setNext(b ? void 0 : null); });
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

const closeView = () => {
    setView(null);
    setItems((l) => {
      const k = src ? l : l.filter((x) => gxFavS.ids.has(x.id));
      setTotal((n) => (n == null ? n : Math.max(0, n - (l.length - k.length))));
      return k.length === l.length ? l : k;
    });
  };

$effect.pre(() => {
  nx.current = next;
});
const C_jp = jp;
</script>


<div
  class={inline ? "fv-in" : "rc-detail fv-detail"}
  role={noFalse(inline ? void 0 : "dialog")}
  aria-label={title || "즐겨찾기"}><div
    {@attach attachRef(sc2)}
    class="rc-scroll"
    data-fx-body="1">{#if !noHead}<div
      class="fv-head"><b>{text(title || "즐겨찾기")}</b><span>{#if total != null}{`${(total || 0).toLocaleString("ko-KR")}장`}{/if}</span></div>{/if}{#if noHead}<div style:height="{6 + topPad}px" aria-hidden="true"></div>{/if}{#if width > 0 && items.length}<GxGrid {items} {tz} {width} scrollRef={sc2} apiRef={api} onOpen={open} onMore={() => (own ? onMore0 && onMore0() : more(false))} flat={!days} lead={noHead ? 6 + topPad : 64} />{/if}{#if !items.length && next === null && !err}<EmptyArt kind={src ? (title === "최근 추가" ? "new" : "tag") : "fav"} text={src ? (title === "최근 추가" ? "최근 추가된 사진이 없어요" : "이 태그가 붙은 사진이 없어요") : "즐겨찾기한 사진이 없어요"} />{/if}{#if !items.length && next === void 0}<div
      class="rc-skel"
      aria-busy="true">{#each Array.from({ length: 12 }) as _, i (i)}<i></i>{/each}</div>{/if}{#if err}<p
      class="ax-note"
      role="alert"
      style={styleStr({ padding: "12px 16px" })}>{text(err)} <button type="button" class="fx-btn" onclick={() => { setErr(null); more(true); }}>다시 시도</button></p>{/if}<div
      style={styleStr({ height: 72 })}></div></div><GxScrub scRef={sc2} labelAt={gxGridScrubLabel(sc2, itemsR, tz)} />{#if inline}{:else}<button
    type="button"
    class="rc-back"
    aria-label="뒤로"
    onclick={onClose}><svg
      viewBox="0 0 24 24"
      width="22"
      height="22"
      fill="none"
      stroke="currentColor"
      stroke-width="2.2"
      stroke-linecap="round"
      stroke-linejoin="round"
      aria-hidden="true"><path
        d="M19 12H5M12 19l-7-7 7-7"></path></svg></button>{/if}{#if view != null && items[view]}<C_jp {items} index={view} timeZone={tz} onIndexChange={setView} onClose={closeView} />{/if}</div>

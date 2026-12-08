<script>
  import SkelRows from "../ui/SkelRows.svelte";
  import { sh } from "../lib/core/shared.js";
  import { untrack } from "svelte";
  import { bar } from "../lib/bar.svelte.js";
  import { text, styleStr, attachRef } from "../lib/dom.js";
  import { axApi, axMem } from "../lib/core/albums.js";
  import { rcMem, rcLoad, rcSave, rcScope, rcPlan, dsumNow, dsumFetch } from "../lib/core/discover.js";
  import { gxLoadGeo, gxRegion } from "../lib/core/geo.js";
  import AxAlbum from "../albums/AxAlbum.svelte";
  import { watch, closeOnBack } from "../lib/hooks.svelte.js";
  import gxIp from "../ui/Thumb.svelte";
  import RcPlace from "../discover/RcPlace.svelte";
  import RcTv from "../discover/RcTv.svelte";
  import RcDetail from "../discover/RcDetail.svelte";
  import RcSkeleton from "../discover/RcSkeleton.svelte";
  import GxTags from "../ui/GxTags.svelte";
  import GxFavs from "../ui/GxFavs.svelte";
  import Icon from "../ui/Icon.svelte";
  import EmptyArt from "../ui/EmptyArt.svelte";
let { tz, toast, top, scope } = $props();
const sk = $derived(rcScope(scope));
let data = $state.raw((() =>
    rcMem.cards && rcMem.key === sk ? { cards: rcMem.cards } : rcLoad(sk))());
const setData = (v) => { data = typeof v === "function" ? v(data) : v; };
let seed = $state.raw((() => {
      const s = Math.random();
      rcMem.seed = s;
      return s;
    })());
const setSeed = (v) => { seed = typeof v === "function" ? v(seed) : v; };
let fx = $state.raw("");
const setFx = (v) => { fx = typeof v === "function" ? v(fx) : v; };
let busy = $state.raw(false);
const setBusy = (v) => { busy = typeof v === "function" ? v(busy) : v; };
let det = $state.raw(null);
const setDet = (v) => { det = typeof v === "function" ? v(det) : v; };
// 0.62.0 (사용자 요청): 발견은 한 화면. 위에 즐겨찾기·최근추가 타일, 아래로 태그(가로), 기록(가로). 각 "모두 보기"는 전체 화면.
let sub = $state.raw("home");
let tagSel = $state.raw(null);
const setSub = (v) => { sub = typeof v === "function" ? v(sub) : v; if (sub !== "tag") tagSel = null; };
let err = $state.raw(null);
let retry = $state(0);
const setErr = (v) => { err = typeof v === "function" ? v(err) : v; };
const ioR = { current: null };
const rootR = { current: null };
watch(() => [sk, fx, retry], () => {
    let dead = false;
    if (!(rcMem.cards && rcMem.key === sk)) {
      const c = rcLoad(sk);
      if (c) setData(c);
      else setData(null);
    }
    axApi(
      "/api/discover/records?scope=" +
        encodeURIComponent(sk) +
        (fx ? "&fx=" + fx : ""),
    )
      .then((r) => {
        if (dead) return;
        rcMem.cards = r.cards;
        rcMem.key = sk;
        rcMem.at = Date.now();
        rcSave(sk, r);
        setData(r);
        setErr(null);
        setBusy(false);
      })
      .catch(() => {
        if (!dead) {
          setBusy(false);
          setErr(
            "기록을 불러오지 못했어요",
          );
        }
      });
    return () => {
      dead = true;
    };
  });
watch(() => [], () => () => {
      ioR.current && ioR.current.disconnect();
    });
const plan = $derived.by(() => (data && data.cards ? rcPlan(data.cards, seed) : []));


// 이 탭에 두 번째 들어올 때부터는 칸 등장 움직임 없이 바로 보인다 (탭 전환이 번쩍이지 않게)
const rcSeen = !!sh.rcSeen;
sh.rcSeen = true;

const reg = (el) => {
    if (!el) return;
    if (!ioR.current) {
      ioR.current = new IntersectionObserver(
        (es) =>
          es.forEach((e) => {
            if (e.isIntersecting) {
              e.target.classList.add("rc-in");
              ioR.current.unobserve(e.target);
            }
          }),
        { root: rootR.current, threshold: 0.12 },
      );
    }
    if (!el.classList.contains("rc-in")) ioR.current.observe(el);
  };

const openCard = (c, e) => {
    const el = e.currentTarget,
      r = el.getBoundingClientRect(),
      im = el.querySelector("img"),
      cs = im ? getComputedStyle(im) : null;
    const root = rootR.current.parentElement.getBoundingClientRect();
    setDet({
      c,
      from: {
        top: r.top,
        left: r.left,
        right: r.right,
        bottom: r.bottom,
        width: r.width,
        height: r.height,
        src:
          im && im.complete && im.naturalWidth ? im.currentSrc || im.src : null,
        objectPosition: cs ? cs.objectPosition : "50% 50%",
        el,
      },
    });
  };
const C_gxIp = gxIp;
closeOnBack(() => sub !== "home", () => setSub("home"));
// 홈 타일용 요약: 즐겨찾기·최근추가의 대표 사진과 장수, 태그 목록, 0.82.0 종류별·연도별·장소 모음.
// 0.63.0: 지난번 요약을 기억해 두었다가 들어오자마자 보여 주고 뒤에서 새로 고친다. 태그 이름은 먼저 보이고 대표 사진은 오는 대로 채운다.
// 0.82.0: 받기는 lib/core/discover.js 로 옮겼다 (첫 목록이 뜬 뒤 쉬는 시간에 미리 받는 dxWarm 과 같이 쓴다).
let sum = $state.raw(untrack(() => dsumNow(sk)));
watch(() => [sub], () => {
    if (sub !== "home") return;
    return dsumFetch(sk, (v) => (sum = v));
  });
const nf = (n) => Number(n || 0).toLocaleString("ko-KR");
// 0.82.0 앨범 모음: 앨범 탭이 받아 둔 목록을 쓰고, 없으면 한 번 받는다
let albs = $state.raw(axMem.list ? axMem.list.albums : null);
if (!axMem.list) axApi("/api/albums").then((r) => { axMem.list = axMem.list || r; albs = r.albums || []; }, () => (albs = []));
// 장소 이름은 기기에 받아 둔 지명 자료로 (기록 카드와 같은 방식)
let geoN = $state(0);
watch(() => [sum.home && sum.home.places && sum.home.places.length], () => {
    if (sum.home && sum.home.places && sum.home.places.length) gxLoadGeo(() => geoN++);
  });
const placeName = (p) => (geoN, gxRegion(p.lat, p.lon)) || "이름 모를 곳";
const KN = {
  video: ["동영상", "M8 5v14l11-7z"],
  live: ["모션·라이브 포토", "M12 9.6a2.4 2.4 0 1 0 0 4.8 2.4 2.4 0 0 0 0-4.8zM12 5.8a6.2 6.2 0 1 0 0 12.4 6.2 6.2 0 0 0 0-12.4zM12 2.4a9.6 9.6 0 1 0 0 19.2"],
  pano: ["360°", "M3 12a9 4 0 1 0 18 0 9 4 0 1 0-18 0M12 3v18"],
  raw: ["RAW", "M4 6h16v12H4zM8 10h2a1 1 0 0 1 0 2H8v2M8 10v4"],
};
// 모음 하나를 눌렀을 때 보여 줄 사진 목록 (sub === "list")
let lst = $state.raw(null);
const q = $derived("scope=" + encodeURIComponent(sk));
const openList = (title, src) => { lst = { title, src }; setSub("list"); };
let albSel = $state.raw(null);
</script>


{#snippet body()}{#if !data}{#if err}<div
  class="fx-msg"><p>{text(err)}</p></div>{:else}<RcSkeleton />{/if}{:else if !plan.length}<EmptyArt kind="rec" text="아직 모아 보여 줄 기록이 없어요" sub="사진이 쌓이고 위치·날씨 정보가 채워지면 기록이 하나씩 생겨요" />{:else}{#key seed}<div
  class="rc-grid">{#each plan as { c, v, ani, d }, i (c.kind)}<button
    type="button"
    {@attach attachRef(reg)}
    class={"rc-tile rc-v-" + v + " " + ani}
    style={styleStr({ "--rc-d": (d + (i % 3) * 40) * 2 + "ms" })}
    onclick={(e) => openCard(c, e)}>{#if c.cover}<C_gxIp item={c.cover} size={480} hi={i < 6} />{#if v === "h"}<img
      class="rc-hmid"
      src={`/api/assets/${c.cover.id}/mid`}
      alt=""
      aria-hidden="true"
      decoding="async"
      draggable="false"
      onload={(e) => e.currentTarget.classList.add("on")} />{/if}{:else}<i
      class="rc-ph"></i>{/if}{#if c.cover && (c.cover.type === "video" || c.cover.motion)}<RcTv cover={c.cover} />{/if}<span
      class="rc-sh"
      aria-hidden="true"></span><span
      class="rc-tx"><span
        class="rc-t">{text(c.title)}</span><b
        class="rc-v">{text(c.headline)}</b><span
        class="rc-s">{text(c.sub)}</span>{#if c.geo}<RcPlace geo={c.geo} />{/if}</span></button>{/each}</div>{/key}{/if}{/snippet}
{#snippet recTile(c, i)}<button
  type="button"
  class="dx-rt"
  aria-label={`${c.title} ${c.headline}`}
  onclick={(e) => openCard(c, e)}>{#if c.cover}<C_gxIp item={c.cover} size={480} hi={i < 3} />{:else}<i class="rc-ph"></i>{/if}<span
    class="dx-rt-sh"
    aria-hidden="true"></span><span
    class="dx-rt-tx"><span class="dx-rt-t">{text(c.title)}</span><b>{text(c.headline)}</b></span></button>{/snippet}
{#snippet home()}<div
  {@attach attachRef(rootR)}
  class="fx-body dx-home"
  data-fx-body="1"><div
    class="dx-hs dx-top">{@render colTile("즐겨찾기", sum.fav ? nf(sum.fav.total) + "장" : "", sum.fav && sum.fav.cover, "M12 20s-7-4.4-7-10a4 4 0 0 1 7-2.6A4 4 0 0 1 19 10c0 5.6-7 10-7 10z", () => setSub("fav"), "", 0)}{@render colTile("최근추가", sum.rec ? nf(sum.rec.total) + "장" : "", sum.rec && sum.rec.cover, "M12 3l1.8 5.2L19 10l-5.2 1.8L12 17l-1.8-5.2L5 10l5.2-1.8L12 3z", () => setSub("new"), "", 1)}</div>{#if sum.tags && sum.tags.length}<div
    class="dx-sec"><span>태그</span><button
      type="button"
      onclick={() => setSub("tag")}>모두 보기</button></div><div
    class="dx-pills">{#each sum.tags as t (t.name)}<button
      type="button"
      class="bx-chip"
      onclick={() => (tagSel = t.name, setSub("tag"))}>{text("#" + t.name)}<small>{text(nf(t.count))}</small></button>{/each}</div>{/if}<div
    class="dx-sec"><span>특별한 순간들</span><button
      type="button"
      onclick={() => setSub("tiles")}>모두 보기</button></div>{#if !data}{#if err}<div class="fx-state" role="alert"><p>{text(err)}</p><button type="button" class="fx-btn" onclick={() => { setErr(null); retry++; }}>다시 시도</button></div>{:else}<SkelRows kind="card" n={4} />{/if}{:else if !plan.length}<p class="dx-none">아직 모아 보여 줄 기록이 없어요</p>{:else}<div
    class="dx-hs dx-hs-rec">{#each plan as { c }, i (c.kind)}{@render recTile(c, i)}{/each}</div>{/if}{#if sum.home && sum.home.kinds && sum.home.kinds.length}<div
    class="dx-sec"><span>종류별</span></div><div
    class="dx-hs">{#each sum.home.kinds as x (x.k)}{#if KN[x.k]}{@render colTile(KN[x.k][0], nf(x.n) + "장", x.cover, KN[x.k][1], () => openList(KN[x.k][0], `/api/discover/items?k=${x.k}&${q}&`), "dx-sm", 9)}{/if}{/each}</div>{/if}{#if sum.home && sum.home.places && sum.home.places.length}<div
    class="dx-sec"><span>장소</span></div><div
    class="dx-hs">{#each sum.home.places as x, i (x.south + "," + x.west)}{@render colTile(placeName(x), nf(x.n) + "장", x.cover, "M12 2a7 7 0 0 0-7 7c0 5 7 13 7 13s7-8 7-13a7 7 0 0 0-7-7z", () => openList(placeName(x), `/api/map/photos?west=${x.west}&south=${x.south}&east=${x.east}&north=${x.north}&${q}&`), "dx-sm", 9)}{/each}</div>{/if}{#if sum.home && sum.home.years && sum.home.years.length}<div
    class="dx-sec"><span>연도별</span></div><div
    class="dx-hs">{#each sum.home.years as x (x.y)}{@render colTile(x.y + "년", nf(x.n) + "장", x.cover, "M4 6h16v14H4zM4 10h16M8 3v4M16 3v4", () => openList(x.y + "년", `/api/discover/items?k=y${x.y}&${q}&`), "dx-sm", 9)}{/each}</div>{/if}{#if albs && albs.length}<div
    class="dx-sec"><span>앨범</span></div><div
    class="dx-hs">{#each albs.slice(0, 12) as a (a.id)}{@render colTile(a.name, a.count != null ? nf(a.count) + "장" : "", a.cover, "M4 4h16v16H4zM4 15l4-4 4 4 3-3 5 5", () => { albSel = a.id; setSub("album"); }, "dx-sm", 9)}{/each}</div>{/if}<div
    class="fx-pad"></div></div>{/snippet}
{#snippet colTile(t, s, cover, d, go, cls, i)}<button
  type="button"
  class={"dx-rt dx-ct " + cls}
  aria-label={s ? `${t} ${s}` : t}
  onclick={go}>{#if cover}<C_gxIp item={cover} size={480} hi={i < 3} />{:else}<span class="dx-ct-ph"><Icon {d} size={34} /></span>{/if}<span
    class="dx-rt-sh"
    aria-hidden="true"></span><span
    class="dx-rt-tx"><b>{text(t)}</b>{#if s}<span class="dx-rt-t">{s}</span>{/if}</span></button>{/snippet}
<div
  class={"fx-root dx-root rc-root dx-flat" + (bar.hide ? " dx-bh" : "")}
  style={styleStr({ "--fx-top": top + "px" })}>{#if sub === "home"}{@render home()}{:else}{#if sub !== "tag" && sub !== "album"}<button
    type="button"
    class="dx-back"
    aria-label="뒤로"
    onclick={() => history.back()}><Icon d="M19 12H5M12 19l-7-7 7-7" size={22} /></button>{/if}{#if sub === "fav"}<div
    class="fv-wrap"><GxFavs inline={true} {tz} topPad={top} /></div>{:else if sub === "tag"}<GxTags {tz} {top} sel0={tagSel} />{:else if sub === "new"}<div
    class="fv-wrap">{#key "new"}<GxFavs inline={true} {tz} topPad={top} src="/api/recent?" title="최근 추가" empty="아직 추가된 사진이 없어요." />{/key}</div>{:else if sub === "list" && lst}<div
    class="fv-wrap">{#key lst.src}<GxFavs inline={true} {tz} topPad={top} src={lst.src} title={lst.title} />{/key}</div>{:else if sub === "album" && albSel != null}{#key albSel}<AxAlbum id={albSel} {tz} {toast} {top} onBack={() => history.back()} />{/key}{:else}<div
    {@attach attachRef(rootR)}
    class="fx-body rc-body{rcSeen ? ' rc-seen' : ''}"
    data-fx-body="1">{@render body()}<div
      class="fx-pad"></div></div>{/if}{/if}{#if det}<RcDetail card={det.c} from={det.from} scope={sk} {tz} onClose={() => setDet(null)} />{/if}</div>

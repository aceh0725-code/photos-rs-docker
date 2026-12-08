<script>
  import { noted } from "../lib/core/safe.js";
  import { sh } from "../lib/core/shared.js";
  import { pillSet, bar } from "../lib/bar.svelte.js";
  import { untrack } from "svelte";
  import { text, styleStr, noFalse, attachRef } from "../lib/dom.js";
  import { apiFetch } from "../lib/core/net.js";
  import { gxLoadGeo, gxRegion } from "../lib/core/geo.js";
  import { MX, MX_EMPTY, mxConfig, mxVisible, mxInView, mxNum } from "../lib/core/map-core.js";
  import { mxSc, mxSetScope, mxQ, mxScope, mxSave } from "../lib/core/map-data.js";
  import { mxDark, mxPal, mxStyleOnline, mxStyleOffline } from "../lib/core/map-style.js";
  import { mxHeatInt, mxHeatAll, mxInstall, mxHeatLv, setMxHeatLv, MX_HEAT_NAME } from "../lib/core/map-heat.js";
  import { mxCellsGeo } from "../lib/core/map-country.js";
  import { mxCqColsOf, mxNoop, MX_NONE } from "../lib/core/map-cq.js";
  import { mxPoint, mxPinEl } from "../lib/core/map-sheet.js";
  import { closeOnBack, watch } from "../lib/hooks.svelte.js";
  import jp from "../viewer/Viewer.svelte";
  import GxGrid from "../ui/GxGrid.svelte";
  import MxCqList from "../map/MxCqList.svelte";
  import MxMapCanvas from "../map/MxMapCanvas.svelte";
  import MxTime from "../map/MxTime.svelte";
  import MxRange from "../map/MxRange.svelte";
  import MxCqBar from "../map/MxCqBar.svelte";
  import MxCqTabs from "../map/MxCqTabs.svelte";
  import { useCluster } from "./explorer/cluster.svelte.js";
  import { useTimeWindow } from "./explorer/time.svelte.js";
  import { useFeeds } from "./explorer/feeds.svelte.js";
  import { useWorld } from "./explorer/world.svelte.js";
  import { useSheetDrag } from "./explorer/sheet-drag.svelte.js";
  import { useMapActions } from "./explorer/actions.svelte.js";
  import { useClusterPinch } from "./explorer/cluster-pinch.svelte.js";
let { tz, toast, top, acct, onBack, scope } = $props();
const mem = $derived(mxScope(acct));
mxSetScope(scope);
const rootR = { current: null };
const sheetR = { current: null };
const bodyR = { current: null };
const gapi = { current: null };
const mapR = { current: null };
const ctl = { current: null };
if (!ctl.current)
    ctl.current = {
      map: null,
      P: null,
      cfg: null,
      feeds: null,
      inset: 0,
      cells: [],
      cellBox: null,
      cellLv: -1,
      data: {},
      sheet: { cur: 0, api: null },
      base: "online",
      baseFails: 0,
      baseOk: false,
      baseT: 0,
      fitted: false,
      moveT0: 0,
      frames: null,
    };
const C = ctl.current;
let lib = $state.raw("loading");
const setLib = (v) => { lib = typeof v === "function" ? v(lib) : v; };
let base = $state.raw("online");
const setBase = (v) => { base = typeof v === "function" ? v(base) : v; };
let list = $state.raw((() =>
      mem.list || {
        key: "",
        items: [],
        hasMore: false,
        cursor: null,
        pending: true,
        error: null,
      })());
const setListS = (v) => { list = typeof v === "function" ? v(list) : v; };
let approx = $state.raw(null);
const setApprox = (v) => { approx = typeof v === "function" ? v(approx) : v; };
let region = $state.raw("");
const setRegion = (v) => { region = typeof v === "function" ? v(region) : v; };
let sel = $state.raw(null);
const setSel = (v) => { sel = typeof v === "function" ? v(sel) : v; };
let loc = $state.raw(null);
const setLoc = (v) => { loc = typeof v === "function" ? v(loc) : v; };
let viewer = $state.raw(null);
const setViewer = (v) => { viewer = typeof v === "function" ? v(viewer) : v; };
// 지도 자리·선택은 지난번 그대로 두되, 바텀시트는 늘 접은 상태(0)로 시작한다 (0.55.6)
let sheet = $state.raw(0);
const setSheet = (v) => { sheet = typeof v === "function" ? v(sheet) : v; };
let desk = $state.raw((() => window.innerWidth >= MX.desktopMin)());
const setDesk = (v) => { desk = typeof v === "function" ? v(desk) : v; };
let split = $state.raw((() => {
    try {
      const v = +localStorage.getItem("gx.map.split");
      if (v >= MX.splitMin && v <= MX.splitMax) return v;
    } catch { /* 의도: 저장소를 쓸 수 없는 환경(사생활 보호 모드 등)이면 건너뜀 */ }
    return MX.split;
  })());
const setSplit = (v) => { split = typeof v === "function" ? v(split) : v; };
let moving = $state.raw(false);
const setMoving = (v) => { moving = typeof v === "function" ? v(moving) : v; };
let cq = $state.raw(null);
const setCq = (v) => { cq = typeof v === "function" ? v(cq) : v; };
let tmOn = $state.raw(false);
const setTmOn = (v) => { tmOn = typeof v === "function" ? v(tmOn) : v; };
let empty = $state.raw(false);
const setEmpty = (v) => { empty = typeof v === "function" ? v(empty) : v; };
let online = $state.raw((() => navigator.onLine !== false)());
const setOnline = (v) => { online = typeof v === "function" ? v(online) : v; };
let width = $state.raw(0);
const setWidth = (v) => { width = typeof v === "function" ? v(width) : v; };
const viewerR = { current: viewer };
const locR = { current: loc };
const listR = { current: list };
const deskR = { current: desk };
const sheetS = { current: sheet };
const setList = (f) => {
    setListS((c) => {
      const n = typeof f === "function" ? f(c) : f;
      mem.list = n;
      return n;
    });
  };
const scR = { current: scope };
watch(() => [scope], () => {
    if (scR.current === scope) return;
    scR.current = scope;
    mem.cellsData = null;
    mem.list = null;
    C.world = null;
    C.cellBox = null;
    C.cellLv = -1;
    C.tw = null;
    C.data.twOn = false;
    C.data.hOp = 0.86;
    C.tcP = null;
    C.cqTok = (C.cqTok || 0) + 1;
    cqVis(false);
    setCq(null);
    setTmOn(false);
    setLoc(null);
    setSel(null);
    const F = C.feeds;
    if (!F) return;
    F.cells.reset();
    F.photos.reset();
    setList((c) => (c.pending ? c : { ...c, pending: true }));
    F.cells.end();
    F.photos.end();
  });
function view() {
    return C.map
      ? deskR.current
        ? mxVisible(C.map, 0, 0)
        : mxVisible(C.map, C.pad ?? C.inset, MX.ext)
      : null;
  }
function updApprox(v) {
    v = v || view();
    if (!v) return;
    let n = 0;
    for (const c of C.cells) if (mxInView(c[0], c[1], v)) n += c[2];
    setApprox((o) => (o === n ? o : n));
  }
  // 나눈 모듈(explorer/*.svelte.js)이 이 컴포넌트의 상태를 읽고 쓰는 통로. 값을 복사하지 않고 그때그때 읽는다.
  const ctx = {
    get toast() { return toast; },
    get bodyR() { return bodyR; },
    get C() { return C; },
    get setLoc() { return setLoc; },
    get cq() { return cq; },
    get setCq() { return setCq; },
    get tmOn() { return tmOn; },
    get setTmOn() { return setTmOn; },
    get deskR() { return deskR; },
    get setTimeWin() { return setTimeWin; },
    get mem() { return mem; },
    get sheetR() { return sheetR; },
    get setList() { return setList; },
    get view() { return view; },
    get updApprox() { return updApprox; },
    get fitMain() { return fitMain; },
    get setRegion() { return setRegion; },
    get locR() { return locR; },
    get listR() { return listR; },
    get twKey() { return twKey; },
    get twQ() { return twQ; },
    get setBase() { return setBase; },
    get setEmpty() { return setEmpty; },
    get top() { return top; },
    get rootR() { return rootR; },
    get setSheet() { return setSheet; },
    get desk() { return desk; },
    get sheetS() { return sheetS; },
    get onEnd() { return onEnd; },
    get setSplit() { return setSplit; },
    get onPick() { return desk ? null : cqPickCard; },
  };
  const { cqVis, cqToggle, cqPick, cqBack, cqFly } = useCluster(ctx);
  // 폰의 나라 보기 (앱 RegionCard): 칠한 곳을 누르면 고르기만 하고, 사진은 카드의 "사진 보기"로 연다
  function cqPickCard(it) {
    setCq((o) => (o && o.st === "ready" ? { ...o, sel: { name: it.name, n: it.n, id: it.id, kr: it.kr, yy: 0 }, view: false } : o));
  }

  const { twKey, twQ, setTimeWin } = useTimeWindow(ctx);

  const { makeFeeds, onMove, onEnd } = useFeeds(ctx);

  const { ready, loadWorld, fitMain, toOffline } = useWorld(ctx);

watch(() => [], () => () => {
      C.dead = true;
      clearTimeout(C.baseT);
      C.feeds && (C.feeds.cells.stop(), C.feeds.photos.stop());
      mem.more.abort();
      if (C.map) {
        try {
          mem.view = {
            c: [C.map.getCenter().lng, C.map.getCenter().lat],
            z: C.map.getZoom(),
          };
        } catch { /* 의도: 지도·WebGL 객체가 이미 정리된 뒤에 불려도 무시 */ }
      }
      mxSave();
      sh.mxMap === C.map && (sh.mxMap = null);
      C.map = null;
    });
watch(() => [], () => {
    const on = () => setOnline(true),
      off = () => setOnline(false);
    addEventListener("online", on);
    addEventListener("offline", off);
    return () => {
      removeEventListener("online", on);
      removeEventListener("offline", off);
    };
  });
watch(() => [], () => {
    gxLoadGeo(() => {
      const v = view();
      v && v.z >= 5 && setRegion(gxRegion(v.cy, v.cx) || "");
    });
  });
watch(() => [], () => {
    const rt = rootR.current;
    if (!rt) return;
    const ro2 = new ResizeObserver(() => {
      const d = rt.clientWidth >= MX.desktopMin;
      setDesk((o) => (o === d ? o : d));
      const bw = bodyR.current ? bodyR.current.clientWidth : 0;
      setWidth((o) => (Math.abs(o - bw) < 1 ? o : bw));
    });
    ro2.observe(rt);
    bodyR.current && ro2.observe(bodyR.current);
    return () => ro2.disconnect();
  });
watch(() => [desk, split], () => {
    const m = C.map;
    if (!m) return;
    C.pad = desk ? 0 : C.inset;
    requestAnimationFrame(() => {
      try {
        m.resize();
        m.setPadding(
          { top: desk ? 0 : MX.ext, left: 0, right: 0, bottom: C.pad },
          { mxPad: true },
        );
      } catch { /* 의도: 지도·WebGL 객체가 이미 정리된 뒤에 불려도 무시 */ }
      onEnd();
    });
  });
  useSheetDrag(ctx);

function goSheet(n) {
    C.sheet.api && C.sheet.api.animTo(n, 0);
  }
watch(() => [loc], () => {
    if (!C.feeds) return;
    C.feeds.photos.reset();
    C.feeds.photos.fire(true);
    bodyR.current && (bodyR.current.scrollTop = 0);
    if (loc) {
      setList((c) => ({ ...c, pending: true }));
    }
  });
watch(() => [sel], () => {
    const geo = MX_EMPTY;
    C.data.sel = geo;
    const s = C.map && C.map.getSource("mx-sel");
    s && s.setData(geo);
  });
const pick = (it) =>
    it && setSel({ id: it.id, lat: it.latitude, lon: it.longitude });
const moreBusy = { current: false };
const more = () => {
    const l = listR.current;
    if (
      !l.hasMore ||
      !l.cursor ||
      moreBusy.current ||
      l.pending ||
      l.items.length >= MX.photosCap
    )
      return;
    moreBusy.current = true;
    const key = l.key,
      { p } = mem.more.run({ ...l.q, limit: MX.photosMore, cursor: l.cursor });
    p.then((d) => {
      setList((c) => {
        if (c.key !== key) return c;
        const ids = new Set(c.items.map((x) => x.id)),
          add = (d.items || []).filter((x) => !ids.has(x.id));
        return {
          ...c,
          items: c.items.concat(add),
          hasMore: !!d.has_more,
          cursor: d.next_cursor || null,
        };
      });
    })
      .catch((e) => noted("지도 사진 이어 받기", e))
      .finally(() => {
        moreBusy.current = false;
      });
  };
watch(() => [], () => {
    const pr = sh.gxReveal,
      pc2 = sh.gxCellRect,
      pg = sh.gxGoMap;
    sh.gxReveal = (ix) => {
      const v = viewerR.current,
        id = v && v.items[ix] && v.items[ix].id,
        k = id ? listR.current.items.findIndex((x) => x.id === id) : -1;
      k >= 0 && gapi.current && gapi.current.reveal(k);
    };
    sh.gxCellRect = (id) => {
      const e =
        rootR.current &&
        rootR.current.querySelector(`.mx-panel [data-gxid="${id}"]`);
      return e ? e.getBoundingClientRect() : null;
    };
    sh.gxGoMap = (lat, lon) => {
      setViewer(null);
      !deskR.current && sheetS.current === 2 && goSheet(1);
      C.data.sel = MX_EMPTY;
      const m = C.map;
      if (m) {
        m.getSource("mx-sel") && m.getSource("mx-sel").setData(C.data.sel);
        m.flyTo({
          center: [lon, lat],
          zoom: Math.max(15, m.getZoom()),
          duration: 700,
        });
      }
    };
    return () => {
      sh.gxReveal = pr;
      sh.gxCellRect = pc2;
      sh.gxGoMap = pg;
    };
  });
closeOnBack(() => (viewer != null), () => (() => setViewer(null))());
closeOnBack(() => (!desk && sheet === 2), () => (() => goSheet(1))());
// 참·거짓 값으로 묶는다: cq 객체가 바뀔 때마다 층을 다시 쌓으면 "나라 보기" 층이 사진 보기 위로 올라와 뒤로 가기가 목록 대신 나라 보기를 닫았다
const cqOn = $derived(!!cq),
  cqViewOn = $derived(!!cq && cq.st === "ready" && !!cq.view);
closeOnBack(() => cqViewOn, () => (() => cqBack())());
closeOnBack(() => cqOn, () => (() => {
    C.cqTok = (C.cqTok || 0) + 1;
    C.cqPv && (C.cqPv.on = false);
    cqVis(false);
    setCq(null);
    setLoc(null);
  })());
closeOnBack(() => (tmOn), () => (() => {
    setTmOn(false);
    setTimeWin(null, true);
  })());
function placeAttr() {
    const el = C.attr && C.attr._container,
      rt = rootR.current;
    if (!el || !rt || !C.map) return;
    if (deskR.current) {
      const host = C.map
        .getContainer()
        .querySelector(".maplibregl-ctrl-top-left");
      if (host && el.parentNode !== host) host.appendChild(el);
      el.classList.remove("mx-attr");
      el.style.transform = "";
      el.style.bottom = "";
    } else {
      if (el.parentNode !== rt) rt.appendChild(el);
      el.classList.add("mx-attr");
      el.style.transform = "";
      el.style.bottom = (C.attrB ?? 126) + "px";
    }
  }
watch(() => [desk], () => {
    placeAttr();
  });
  const { zoomBy, locate, retryList, onSplitDown } = useMapActions(ctx);

let sbl = $state.raw(null);
const setSbl = (v) => { sbl = typeof v === "function" ? v(sbl) : v; };
const pillR = { current: null };
const sbT = { current: 0 };
function onBodyScroll() {
    if (cq) return;
    const el = bodyR.current,
      api = gapi.current,
      pill = pillR.current;
    if (!el || !api || !api.indexAt || !pill) return;
    const room = el.scrollHeight - el.clientHeight;
    if (room < 40) return;
    const ix = api.indexAt(el.scrollTop + 4),
      it = ix >= 0 ? listR.current.items[ix] : null,
      t = it && (it.taken_at || it.effective_time);
    if (!t) return;
    let lab = "";
    try {
      lab = new Intl.DateTimeFormat("ko-KR", {
        timeZone: tz,
        year: "numeric",
        month: "long",
      }).format(new Date(t));
    } catch { /* 의도: 브라우저가 그 기능을 지원하지 않거나 허용하지 않으면 건너뜀 */ }
    const fr = Math.min(1, Math.max(0, el.scrollTop / room));
    pill.style.transform = `translate3d(0,${el.offsetTop + 8 + (el.clientHeight - 16 - 36) * fr}px,0)`;
    lab && setSbl(lab);
    clearTimeout(sbT.current);
    sbT.current = setTimeout(() => setSbl(null), 1100);
  }
watch(() => [], () => () => clearTimeout(sbT.current));
  const { cqR } = useClusterPinch(ctx);

const cqSelId = $derived(cq && cq.view && cq.sel
      ? (cq.sel.kr ? "k" : "c") + cq.sel.id + (cq.sel.yy ? "@" + cq.sel.yy : "")
      : "");
watch(() => [cqSelId, cq && cq.st], () => {
    const m = C.map;
    if (!m) return;
    const iso =
      cq && cq.view && cq.sel ? (C.cqSelR && C.cqSelR.iso) || cq.sel.id : null;
    for (const id of ["mx-cq-k-f", "mx-cq-k-l"]) {
      try {
        m.getLayer(id) && m.setFilter(id, null);
      } catch { /* 의도: 지도·WebGL 객체가 이미 정리된 뒤에 불려도 무시 */ }
    }
  });
const cqHiId = $derived(cq && cq.sel && (cq.view || !desk) ? (cq.sel.kr ? "k" : "c") + cq.sel.id : "");
watch(() => [cqHiId, cq && cq.st], () => {
    const m = C.map;
    if (!m) return;
    const on = cqHiId ? cq.sel : null,
      none = ["==", ["get", "id"], ""];
    for (const [k, kr] of [
      ["hc", false],
      ["hk", true],
    ])
      for (const t of ["f", "l"]) {
        try {
          m.getLayer("mx-cq-" + k + "-" + t) &&
            m.setFilter(
              "mx-cq-" + k + "-" + t,
              on && !!on.kr === kr ? ["==", ["get", "id"], on.id] : none,
            );
        } catch { /* 의도: 지도·WebGL 객체가 이미 정리된 뒤에 불려도 무시 */ }
      }
    let raf = 0;
    const t0 = performance.now(),
      pp2 = (id, p, v) => {
        try {
          m.getLayer(id) && m.setPaintProperty(id, p, v);
        } catch { /* 의도: 지도·WebGL 객체가 이미 정리된 뒤에 불려도 무시 */ }
      };
    const tick = (n) => {
      const k = Math.min(1, (n - t0) / 1900),
        w = Math.sin(k * Math.PI * 3.5) * (1 - k);
      for (const q of ["hc", "hk"]) {
        pp2("mx-cq-" + q + "-l", "line-width", 3 + 3.2 * Math.max(0, w));
        pp2("mx-cq-" + q + "-f", "fill-opacity", 0.42 + 0.3 * Math.max(0, w));
      }
      if (k < 1) raf = requestAnimationFrame(tick);
    };
    if (
      on &&
      !(
        window.matchMedia &&
        matchMedia("(prefers-reduced-motion: reduce)").matches
      )
    )
      raf = requestAnimationFrame(tick);
    return () => cancelAnimationFrame(raf);
  });
const pvItems = $derived(cqSelId && cq.pv && cq.pv.id === cqSelId ? cq.pv.items : MX_NONE);
const vis = $derived(cqSelId ? pvItems : list.items);
const visR = { current: vis };

const exact = $derived(!list.hasMore && !list.pending && !loc ? list.items.length : null);
const count0 = $derived(loc
    ? list.items.length && !list.hasMore
      ? list.items.length
      : loc.n
    : exact != null
      ? exact
      : approx);
const settled = $derived(!moving && !list.pending);
const lastN = { current: null };

const __g1 = $derived.by(() => {
  let count = count0;
  let isExact = exact != null || !!loc;
  if (settled) {
    if (count0 != null) lastN.current = { n: count0, ex: isExact };
  } else if ((count0 == null || count0 === 0) && lastN.current) {
    count = lastN.current.n;
    isExact = lastN.current.ex;
  }
  return { count, isExact };
});
const count = $derived(__g1.count);
const isExact = $derived(__g1.isExact);

const title = $derived(empty
    ? "위치가 있는 사진이 없어요"
    : count == null
      ? "사진"
      : `${loc ? "이 위치 " : ""}사진 ${isExact ? "" : "약 "}${mxNum(count)}장`);

const capped = $derived(cqSelId
    ? false
    : list.items.length >= MX.photosCap && list.hasMore);

const pv = $derived(cqSelId && cq.pv && cq.pv.id === cqSelId ? cq.pv : null);

$effect.pre(() => {
  viewerR.current = viewer;
});

$effect.pre(() => {
  locR.current = loc;
});

$effect.pre(() => {
  listR.current = list;
});

$effect.pre(() => {
  deskR.current = desk;
});

$effect.pre(() => {
  sheetS.current = sheet;
});

$effect.pre(() => {
  ready.current = async ({ g, el, set, error }) => {
    if (error) {
      setLib("error");
      return;
    }
    const cfg = (C.cfg = await mxConfig());
    if (C.dead) return;
    const dark = mxDark(),
      P = (C.P = mxPal(dark));
    const useOnline = !!(cfg.tiles && cfg.glyphs);
    C.base = useOnline ? "online" : "offline";
    setBase(C.base);
    const sv = mem.view,
      tg =
        sh.gxMapTarget && Date.now() - sh.gxMapTarget.t < 1e4
          ? sh.gxMapTarget
          : null;
    sh.gxMapTarget = null;
    const map = new g.Map({
      container: el,
      style: useOnline ? mxStyleOnline(cfg, P) : mxStyleOffline(P),
      center: tg ? [tg.lon, tg.lat] : sv ? sv.c : [127.5, 36.2],
      zoom: tg ? 15 : sv ? sv.z : 5.5,
      maxZoom: MX.maxZoom,
      minZoom: 0,
      dragRotate: false,
      pitchWithRotate: false,
      touchPitch: false,
      keyboard: true,
      attributionControl: false,
      localIdeographFontFamily:
        '"Noto Sans KR","Apple SD Gothic Neo","Malgun Gothic",sans-serif',
      fadeDuration: 120,
      maxTileCacheSize: 120,
      refreshExpiredTiles: false,
      trackResize: true,
    });
    if (C.dead) {
      map.remove();
      return;
    }
    set(map);
    C.map = map;
    sh.mxMap = map;
    map.touchZoomRotate.disableRotation();
    const attr = new g.AttributionControl({ compact: true });
    map.addControl(attr, "top-left");
    C.attr = attr;
    placeAttr();
    C.fitted = !!(tg || sv);
    if (tg) {
      C.data.sel = mxPoint(tg.lat, tg.lon);
      try {
        new g.Marker({ element: mxPinEl(C.P.sel), anchor: "bottom" })
          .setLngLat([tg.lon, tg.lat])
          .addTo(map);
      } catch { /* 의도: 지도·WebGL 객체가 이미 정리된 뒤에 불려도 무시 */ }
    }
    if (!deskR.current) {
      C.pad = C.inset;
      map.setPadding(
        { top: MX.ext, left: 0, right: 0, bottom: C.inset },
        { mxPad: true },
      );
    }
    C.feeds = makeFeeds();
    if (
      mem.cellsData &&
      (mem.cellsData.sc === void 0 || mem.cellsData.sc === mxSc)
    ) {
      C.stale = !!mem.cellsData.persisted;
      C.cells = mem.cellsData.cells;
      C.cellLv = mem.cellsData.lv;
      C.cellBox = mem.cellsData.bx;
      C.cellTk = "";
      C.data.cells = mxCellsGeo(C.cells);
      let hx = 1;
      for (const c of C.cells) c[2] > hx && (hx = c[2]);
      C.data.hmax = hx;
    }
    map.on("style.load", () => {
      mxInstall(map, C.P, C.data);
    });
    map.on("load", () => {
      setLib("ready");
      onEnd();
      if (!C.fitted) fitMain(false);
    });
    map.on("click", cqPick);
    map.on("movestart", (e) => {
      if (e.mxPad) return;
      C.moveT0 = performance.now();
      C.moving = true;
      setMoving(true);
    });
    map.on("move", (e) => {
      if (e.mxPad) return;
      onMove();
    });
    map.on("moveend", (e) => {
      if (e.mxPad) return;
      C.moving = false;
      setMoving(false);
      onEnd();
    });
    map.on("error", (e) => {
      if (C.base !== "online" || C.baseOk) return;
      if (
        e &&
        (e.sourceId === "omt" ||
          /tiles|fonts|glyph|planet/i.test(
            String((e.error && e.error.message) || ""),
          ))
      ) {
        C.baseFails++;
        if (C.baseFails >= MX.baseFailLimit) toOffline();
      }
    });
    map.on("sourcedata", (e) => {
      if (e.sourceId === "omt" && e.tile) C.baseOk = true;
    });
    C.baseT = setTimeout(() => {
      if (C.base === "online" && !C.baseOk) toOffline();
    }, MX.baseTimeout);
    loadWorld();
  };
});

$effect.pre(() => {
  cqR.current = cq;
});

$effect.pre(() => {
  visR.current = vis;
});
const C_jp = jp;
// 0.56.0 (사용자 요청): 예전 더보기(⋮) 버튼은 지도 모양 아이콘으로 오른쪽 위 알약에, 업로드 왼쪽으로
// 0.61.0 (사용자 요청): 시간 슬라이더·나의 발자취는 지도 메뉴에서 꺼내 위쪽 알약의 펼쳐지는 이름표 버튼으로. 둘은 함께 켜지지 않는다.
function timeToggle() {
  if (tmOn) {
    setTmOn(false);
    setTimeWin(null, true);
    return;
  }
  cq && ((C.cqTok = (C.cqTok || 0) + 1), cqVis(false), setCq(null));
  setTmOn(true);
}
// 0.87.6 (앱과 같게): 지도를 보는 방법은 머리글 아래 칩 줄에서 고른다 — 시간 · 나라 보기 · 발자취 · 히트맵 강도 (예전: 내 위치 위의 ⋮)
const vmCur = $derived(tmOn ? "time" : cq ? "country" : "base");
function setView(m) {
  if (m === vmCur) return;
  if (m === "base") {
    tmOn && timeToggle();
    cq && cqToggle();
  } else if (m === "time") {
    timeToggle();
  } else {
    tmOn && timeToggle();
    !cq && cqToggle();
  }
}
// 0.87.7 (앱과 같게): 발자취 칩은 따로 화면(← 발자취)으로 연다. 지도·칩을 가리고 나라 목록을 화면 가득. 닫으면 예전 보기로
// 나라를 누르면 앱처럼 그 나라의 도시 목록(fpC)으로 들어간다
let fp = $state(false),
  fpC = $state.raw(null),
  fpOwn = false;
function openFp() {
  fpOwn = !cq;
  setView("country");
  fp = true;
}
function closeFp() {
  fp = false;
  fpC = null;
  fpOwn && cq && setView("base");
  fpOwn = false;
}
// 폰(앱과 같게): 바텀시트 없이 지도만. 사진 목록은 아래 단추("지도 범위의 사진 N장")나 나라 카드의 "사진 보기"로 여는 따로 화면
let pgOpen = $state(false);
const pg = $derived(!desk && ((pgOpen && !cq) || fp || cqViewOn));
const pgOn = $derived(!desk && pgOpen && !cq);
closeOnBack(() => pgOn, () => (pgOpen = false));
const cqCard = $derived(!desk && cq && !pg ? (cq.sel && cq.L ? cq.L[cq.sel.kr ? "k" : "c"].find((x) => x.id === cq.sel.id) || cq.sel : null) : null);
$effect(() => {
  if (!fp && !pg) return;
  // 고른 곳의 사진을 볼 때는 앱처럼 머리에 그곳 이름(해를 골랐으면 "· N년")
  const sel = cqViewOn && cq.sel;
  bar.title = sel ? sel.name + (sel.yy ? ` · ${sel.yy}년` : "") : fp ? (fpC ? fpC.name + " 발자취" : "발자취") : loc ? "이곳의 사진" : "지도 범위의 사진";
  bar.back = sel ? cqBack : fp ? (fpC ? () => (fpC = null) : closeFp) : () => (pgOpen = false);
  return () => {
    bar.title = null;
    bar.back = null;
  };
});
const fpOn = $derived(fp && !(cq && cq.view)),
  fpCOn = $derived(fpOn && !!fpC);
closeOnBack(() => fpOn, closeFp);
closeOnBack(() => fpCOn, () => (fpC = null));
$effect(() => pillSet(mxPill));
let heat = $state.raw(mxHeatLv);
function nextHeat() {
  const v = (heat + 1) % 3;
  setMxHeatLv(v);
  heat = v;
  try { localStorage.setItem("mx.heat", String(v)); } catch { /* 저장 못 해도 지도는 그대로 */ }
  try { C.map && mxHeatAll(C.map, "heatmap-intensity", mxHeatInt()); } catch { /* 지도가 정리된 뒤면 무시 */ }
}
</script>
{#snippet ico(d, s = 20)}<svg
  viewBox="0 0 24 24"
  width={noFalse(s)}
  height={noFalse(s)}
  fill="none"
  stroke="currentColor"
  stroke-width="1.9"
  stroke-linecap="round"
  stroke-linejoin="round"
  aria-hidden="true"><path
    d={noFalse(d)}></path></svg>{/snippet}
{#snippet grid()}{#if vis.length && width > 0}<GxGrid items={vis} {tz} {width} scrollRef={bodyR} apiRef={gapi} onMore={cqSelId ? mxNoop : more} onOpen={(it, ix, e) => {
              const im = e.currentTarget.querySelector("img");
              sh.gxFrom = {
                id: it.id,
                r: e.currentTarget.getBoundingClientRect(),
                s:
                  im && im.complete && im.naturalWidth
                    ? im.currentSrc || im.src
                    : null,
                nw: im ? im.naturalWidth : 0,
                nh: im ? im.naturalHeight : 0,
              };
              pick(it);
              setViewer({ items: visR.current, index: ix });
            }} />{/if}{/snippet}
{#snippet bodyMsg()}{#if cqSelId}{#if !vis.length}<div
  class="mx-msg"><p>{#if !pv || pv.busy}사진을 불러오는 중이에요…{:else if pv.fail}사진을 불러오지 못했어요. 잠시 뒤 다시 눌러 주세요{:else}이 지역의 사진을 찾지 못했어요{/if}</p></div>{/if}{:else if list.error === "fail"}<div
  class="mx-msg"><p>{#if online}사진 목록을 불러오지 못했어요{:else}오프라인이에요. 연결되면 다시 불러와요{/if}</p><button
    type="button"
    class="mx-btn"
    onclick={retryList}>다시 시도</button></div>{:else if list.error === "auth"}<div
  class="mx-msg"><p>로그인이 만료되었어요. 다시 로그인해 주세요</p></div>{:else if !vis.length &&
    !(list.hasMore && list.items.length) &&
    !list.pending &&
    !moving &&
    lib === "ready"}<div
  class="mx-msg"><p>{#if empty}GPS 정보가 있는 사진만 지도에 나와요. 다른 사진은 타임라인에서 볼 수 있어요{:else}이 범위에는 위치가 있는 사진이 없어요{/if}</p></div>{/if}{/snippet}

{#snippet chips()}<div class="mx-chips" role="toolbar" aria-label="지도 보기">{#if !cq}<button type="button" class={"mx-pc" + (tmOn ? " on" : "")} aria-pressed={tmOn} onclick={() => setView(tmOn ? "base" : "time")}>{tmOn ? "전체 기간" : "시간"}</button>{/if}<button type="button" class={"mx-pc" + (cq ? " on" : "")} aria-pressed={!!cq} onclick={() => setView(cq ? "base" : "country")}>나라 보기</button><button type="button" class="mx-pc" onclick={openFp}>발자취</button><button type="button" class="mx-pc" onclick={nextHeat}>{"히트맵 강도: " + MX_HEAT_NAME[heat]}</button></div>{/snippet}
{#snippet panel()}<section
  {@attach attachRef(sheetR)}
  class={"mx-panel" + (desk ? " mx-side" : " mx-sheet mx-s" + sheet)}
  aria-label={cq
        ? "나의 발자취 목록"
        : "지도 범위의 사진"}><div
    class={"mx-head" + (list.pending ? " mx-pend" : "")}>{#if cq}<div
      class="mx-ht"><h2>나의 발자취</h2><p>{#if cq.st === "ready"}{`가 본 나라 ${cq.nC}곳 \xB7 가 본 도시 ${cq.nK}곳`}{:else}불러오는 중…{/if}</p></div>{:else}<div
      class="mx-ht"><h2>{text(title)}</h2><p>{text(region || "\xA0")}</p></div>{/if}{#if cq}<button
      type="button"
      class="mx-chip"
      onclick={cqToggle}
      aria-label="나의 발자취 닫기">닫기{@render ico("M18 6L6 18M6 6l12 12", 14)}</button>{/if}{#if !cq &&
        loc}<button
      type="button"
      class="mx-chip"
      onclick={() => setLoc(null)}
      aria-label="위치 선택 해제">이 위치만{@render ico("M18 6L6 18M6 6l12 12", 14)}</button>{/if}<i
      class="mx-bar"
      aria-hidden="true"></i></div>{#if cq &&
      cq.st === "ready" &&
      !cq.view &&
      !fp}<MxCqTabs {cq} onTab={(t) => setCq((o) => (o ? { ...o, tab: t } : o))} />{/if}{#if cq && cq.view && cq.sel && !fp && desk}<MxCqBar {cq} onBack={cqBack} />{/if}<div
    {@attach attachRef(pillR)}
    class={"mx-sbp" + (sbl ? " mx-sbp-on" : "")}
    aria-hidden="true"><span
      class="mx-sbp-t">{text(sbl || "")}</span><i></i></div><div
    {@attach attachRef(bodyR)}
    class={"mx-body" + (!desk && sheet !== 2 ? " mx-lock" : "")}
    onscroll={onBodyScroll}>{#if cq && !cq.view}<MxCqList {cq} {tz} onGo={cqFly} cols={mxCqColsOf(cq)} rows={fp} fpC={fpC} onFpC={(c) => (fpC = c)} />{:else}{@render grid()}{/if}{#if cq && !cq.view}{:else}{@render bodyMsg()}{/if}{#if pv &&
        vis.length > 0 &&
        (pv.busy || vis.length >= 3e3)}<p
      class="mx-cap">{#if vis.length >= 3e3}여기까지 3,000장이에요{:else}{`${Number(vis.length).toLocaleString("ko-KR")}장 \xB7 더 불러오는 중…`}{/if}</p>{/if}{#if (!cq || cq.view) &&
        capped}<p
      class="mx-cap">{`여기까지 ${mxNum(MX.photosCap)}장이에요. 지도를 확대하면 더 좁은 범위의 사진을 볼 수 있어요`}</p>{/if}</div></section>{/snippet}
{#snippet status()}{#if lib === "error"}<div
  class="mx-status mx-err"
  role="alert"><p>지도를 불러오지 못했어요</p><button
    type="button"
    class="mx-btn"
    onclick={() => location.reload()}>새로고침</button></div>{:else if lib === "loading"}<div
  class="mx-status"
  role="status"><i
    class="mx-spin"></i><p>지도를 준비하는 중</p></div>{/if}{/snippet}
{#snippet mob()}{#if tmOn}<MxRange {tz} onWin={setTimeWin} />{/if}<button
    type="button"
    class="mx-fab mx-gps2"
    aria-label="내 위치"
    onclick={locate}>{@render ico("M12 8a4 4 0 1 0 0 8 4 4 0 0 0 0-8zM12 2v3M12 19v3M2 12h3M19 12h3", 22)}</button>{#if cq}<div
    class="mx-rc">{#if cq.st !== "ready"}<p>사진 위치를 세는 중이에요</p>{:else if !cqCard}<b>{`${cq.L.w.all}개국 중 ${cq.L.c.length}개국`}</b><p>칠해진 곳을 누르면 그곳의 사진을 볼 수 있어요</p><div
        class="pt-pills"><button type="button" class="pt-pill" onclick={openFp}>목록</button></div>{:else}<b>{text(cqCard.name)}</b><p>{`${mxNum(cqCard.n)}장${cqCard.cells != null ? ` · ${mxNum(cqCard.cells)}곳` : ""}`}</p><div
        class="pt-pills"><button type="button" class="pt-pill on" onclick={() => cqFly({ name: cqCard.name, n: cqCard.n, id: cqCard.id, kr: !!cqCard.kr, yy: 0 })}>사진 보기</button>{#if !cqCard.kr}<button
          type="button"
          class="pt-pill"
          onclick={() => { const it = cqCard; openFp(); fpC = { iso: it.iso || it.id, name: it.name, it }; }}>도시별</button>{/if}</div>{/if}</div>{:else if !pg && count > 0}<button
    type="button"
    class="mx-xfab"
    onclick={() => (pgOpen = true)}>{@render ico("M4 5h16v14H4zM4 15l4.5-4.5 4 4L15 12l5 5M15.5 8.5h.01", 22)}<span>{`${loc ? "이곳의 사진" : "지도 범위의 사진"} ${mxNum(count)}장`}</span></button>{/if}{/snippet}
{#snippet mxPill()}{#if tmOn && desk}<MxTime {tz} pill={true} onWin={setTimeWin} onClose={timeToggle} />{/if}{/snippet}
<div
  {@attach attachRef(rootR)}
  class={"mx-root" +
        (desk ? " mx-desk" : " mx-mob") +
        (moving ? " mx-moving" : "") +
        (tmOn ? " mx-timeon" : "") +
        (fp || pg ? " mx-fpon" : "")}
  style={styleStr({ "--mx-top": top + "px", "--mx-split": split * 100 + "%" })}><div
    {@attach attachRef(mapR)}
    class="mx-map"><MxMapCanvas onReady={ready} />{@render chips()}{#if !desk}{@render mob()}{/if}<div
      class="mx-tools"><div
        class="mx-tools-r">{#if desk}<div
          class="mx-zoom"><button
            type="button"
            aria-label="확대"
            onclick={() => zoomBy(1)}>{@render ico("M12 5v14M5 12h14")}</button><button
            type="button"
            aria-label="축소"
            onclick={() => zoomBy(-1)}>{@render ico("M5 12h14")}</button></div>{/if}{#if desk}<button
          type="button"
          class="mx-fab"
          aria-label="내 위치"
          onclick={locate}>{@render ico("M12 8a4 4 0 1 0 0 8 4 4 0 0 0 0-8zM12 2v3M12 19v3M2 12h3M19 12h3", 22)}</button>{/if}</div></div>{#if base === "offline" &&
        lib === "ready"}<div
      class="mx-note"
      role="status">{#if C.cfg && C.cfg.tiles}지도 바탕을 불러오지 못해 간단한 지도로 보여요{:else}간단한 지도로 보여요 (외부 지도 꺼짐){/if}</div>{/if}{#if !online}<div
      class="mx-note mx-note2"
      role="status">오프라인 · 이미 불러온 내용만 보여요</div>{/if}{@render status()}</div>{#if desk}<div
    class="mx-split"
    role="separator"
    aria-orientation="vertical"
    aria-label="지도와 사진 목록 너비 조절"
    onpointerdown={onSplitDown}></div>{/if}{@render panel()}{#if viewer && viewer.items[viewer.index]}<C_jp items={viewer.items} index={viewer.index} timeZone={tz} onIndexChange={(i) => {
            setViewer((v) => (v ? { ...v, index: i } : v));
            pick(viewer.items[i]);
          }} onClose={() => setViewer(null)} />{/if}</div>

<style>
  /* 0.61.0: 위쪽 알약이 넓어졌으므로(시간·나의 발자취 단추) 알림이 알약 밑으로 들어가지 않게 왼쪽에 붙인다.
     시간 슬라이더가 알약 안에 펼쳐지면 알림을 그 아래로 내린다. */
  :global(.mx-mob .mx-note) {
    left: 12px;
    transform: none;
    max-width: calc(100% - var(--gx-pillw, 100px) - 34px);
  }
  :global(.mx-mob.mx-timeon .mx-note) {
    top: calc(env(safe-area-inset-top) + 150px);
    max-width: calc(100% - 24px);
  }
  :global(.mx-mob.mx-timeon .mx-note2) {
    top: calc(env(safe-area-inset-top) + 186px);
  }
</style>

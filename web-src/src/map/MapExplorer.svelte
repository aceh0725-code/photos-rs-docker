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
  import { mxInstall, MX_HEAT } from "../lib/core/map-heat.js";
  import { mxPinsOf, mxPinsInstall, mxPlacePins, mxPinsStop, mxPinCover, mxPlaceStops } from "../lib/core/map-pins.js";
  import { mxCellsGeo, mxCqLoad, mxCqHit } from "../lib/core/map-country.js";
  import { planTrips, tripSpan, tripPlace } from "../lib/core/trips.js";
  import { mxCqColsOf, mxNoop, MX_NONE } from "../lib/core/map-cq.js";
  import { mxPoint, mxPinEl } from "../lib/core/map-sheet.js";
  import { closeOnBack, watch } from "../lib/hooks.svelte.js";
  import jp from "../viewer/Viewer.svelte";
  import GxGrid from "../ui/GxGrid.svelte";
  import MxCqList from "../map/MxCqList.svelte";
  import MxMapCanvas from "../map/MxMapCanvas.svelte";
  import MxTime from "../map/MxTime.svelte";
  import MxTrip from "../map/MxTrip.svelte";
  import MxFilterPick from "../map/MxFilterPick.svelte";
  import MxPlaceSearch from "../map/MxPlaceSearch.svelte";
  import Icon from "../ui/Icon.svelte";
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
// 0.88.2 (앱과 같게): 나라 보기("country")·도시 보기("city") 가운데 어느 것인지. 둘 다 cq 를 켠다
let cqMode = $state.raw("country");
let vmOpen = $state(false);
// 0.88.5 (앱과 같게): 태그·앨범별 보기. 고른 것(fl: { q, k, label })의 사진만 히트맵·목록에 (지도 API 의 tag=/album=)
let fl = $state.raw(null),
  fpick = $state(false);
function flSet(f) {
  fl = f;
  C.fl = f;
  f ? flFit(f) : (C.flFitK = null);
  setLoc(null);
  const F = C.feeds;
  if (!F) return;
  F.cells.reset();
  F.photos.reset();
  setList((c) => (c.pending ? c : { ...c, pending: true }));
  F.cells.end();
  F.photos.end();
}
// 0.88.9 (앱 0.21.21 과 같게): 태그·앨범을 고르면 그 사진이 한눈에 다 보이게 옮긴다. 지난번 맞춘 것과 같으면 건너뛴다
function flFit(f) {
  if (C.flFitK === f.k) return;
  C.flFitK = f.k;
  const qs = new URLSearchParams({ west: -180, south: -89, east: 180, north: 89, zoom: 6, limit: 4000, ...f.q });
  mxSc !== "all" && qs.set("scope", mxSc);
  fetch("/api/map/clusters?" + qs, { credentials: "same-origin" })
    .then((r) => (r.ok ? r.json() : Promise.reject(r)))
    .then((d) => {
      const m = C.map, cs = d.cells || [], h = (d.cell_deg || 0) / 2;
      if (!m || C.fl !== f) return;
      if (!cs.length) return void toast("위치가 있는 사진이 없어요");
      let s = 85, n = -85, w = 180, e = -180;
      for (const c of cs) {
        s = Math.min(s, c[0] - h); n = Math.max(n, c[0] + h);
        w = Math.min(w, c[1] - h); e = Math.max(e, c[1] + h);
      }
      m.fitBounds([[Math.max(-180, w), Math.max(-85, s)], [Math.min(180, e), Math.min(85, n)]],
        { padding: { left: 40, right: 40, top: 84, bottom: 140 }, maxZoom: 15, duration: 450 });
    }, (e) => noted("태그·앨범 맞추기", e));
}
// 0.88.4 (앱과 같게): 사진 보기. 히트맵 대신 사진 핀
let phOn = $state.raw(false);
const phQ = () => (mxSc !== "all" ? "&scope=" + encodeURIComponent(mxSc) : "");
function phRun() {
  const m = C.map, v = phOn && m && view();
  if (!v) return;
  const accent = getComputedStyle(document.documentElement).getPropertyValue("--bx-blue").trim() || "#4b4fd9";
  // 0.88.7 (앱과 같게): 화면보다 30% 넓게(사방 15%) 놓아, 조금 옮겨도 가장자리 핀이 새로 생기지 않게
  const mx = (v.e - v.w) * 0.15, my = (v.n - v.s) * 0.15, v2 = { w: v.w - mx, e: v.e + mx, s: v.s - my, n: v.n + my };
  mxPlacePins(m, mxPinsOf(C.cells.filter((c) => mxInView(c[0], c[1], v2)), m.getZoom(), mxSc), accent, phQ());
}
function phLayers() {
  const m = C.map;
  if (!m) return;
  try {
    mxPinsInstall(m, phOn || trOn);
    for (const [, id] of MX_HEAT) m.getLayer(id) && m.setLayoutProperty(id, "visibility", phOn || trOn ? "none" : "visible");
  } catch { /* 의도: 스타일을 읽는 중이면 style.load 에서 다시 */ }
  trOn && trDraw();
}
// 0.88.9 (앱 0.21.22 Trip.kt 와 같게): 여행 경로. 시간 막대에서 고른 기간(손을 뗄 때)의 위치 있는 사진을 시간 순서로 늘어놓고,
// 머문 곳(중심에서 300m 안, 직전 사진에서 3시간 안)으로 묶어 직선으로 잇는다. 실제 지나간 길이 아니라 사진 찍은 곳끼리의 선
// 0.88.12 (앱 0.21.23 TripPlan.kt): 시간 막대 대신 해외여행 고르기. 사진이 가장 많은 나라를 집으로 보고, 집 밖 날들을 한 여행으로 묶어
// 카드로 놓는다(lib/core/trips.js). 카드를 누르면 그 여행 전체, 칩의 날을 누르면 그날 하루의 경로를 같은 방식으로 그린다
let trOn = $state.raw(false),
  trNote = $state.raw(null),
  trTrips = $state.raw(null),
  trNames = $state.raw({}),
  trSel = $state.raw(-1),
  trDay = $state.raw(-1),
  trCount = $state.raw(0); // 지금 그린 경로의 사진 수 (머문 곳들의 사진 합계)
let trip = null,
  trHome = null, // 고른 여행의 집 나라 집합 (그 안의 사진은 경로에서 뺀다, 앱 0.21.27)
  trWin = null,
  trFit = "",
  trTok = 0;
const TR_FIND = "여행을 찾는 중이에요",
  TR_NONE = "해외에서 머문 여행을 찾지 못했어요",
  TR_HINT = "아래에서 여행을 골라 보세요",
  TR_FAIL = "경로를 불러오지 못했어요 · 눌러서 다시 시도";
function trMeters(a, b, c, d) {
  const r = Math.PI / 180, h = Math.sin(((c - a) * r) / 2) ** 2 + Math.cos(a * r) * Math.cos(c * r) * Math.sin(((d - b) * r) / 2) ** 2;
  return 2 * 6371000 * Math.asin(Math.sqrt(h));
}
const trIsoOf = new WeakMap();
async function trFind() {
  const my = ++trTok;
  trTrips = null;
  trSel = -1;
  trDay = -1;
  trNote = TR_FIND;
  try {
    const [T, G2] = await Promise.all([tcLoad(), mxCqLoad()]);
    if (my !== trTok) return;
    if (!T) throw new Error("trip cells");
    // 칸 중심 → 나라(나라 보기와 같은 판정). 쓰는 칸만, 8ms 씩 끊어서
    let iso = trIsoOf.get(T);
    if (!iso) trIsoOf.set(T, (iso = new Map()));
    const used = [...new Set(T.cell)];
    for (let i = 0; i < used.length; ) {
      const t0 = performance.now();
      for (; i < used.length && performance.now() - t0 < 8; i++) {
        const c = used[i];
        if (iso.has(c)) continue;
        const k = mxCqHit(G2, T.cells[c][0], T.cells[c][1]);
        iso.set(c, k >= 0 ? G2.c[k].f.properties.id : null);
      }
      if (i < used.length) {
        await new Promise((r) => setTimeout(r));
        if (my !== trTok) return;
      }
    }
    const names = {};
    for (const r of G2.c) names[r.f.properties.id] = r.f.properties.n;
    trNames = names;
    trTrips = planTrips(T, (c) => iso.get(c) ?? null, Math.floor(Date.now() / 864e5) + 1);
    trNote = trTrips.length ? TR_HINT : TR_NONE;
  } catch (e) {
    if (my !== trTok) return;
    noted("해외여행 찾기", e);
    trNote = TR_FAIL;
  }
}
// 아래 단추 (앱 0.21.25): "{나라} 여행 [N일차 ]사진 N장". 누르면 그 여행(또는 고른 날)의 기간 전체 사진을 연다(세계 범위 + 기간)
const trPlace = $derived(trTrips && trSel >= 0 && trTrips[trSel] ? tripPlace(trTrips[trSel], trNames) : "");
const trDayNo = $derived(trTrips && trSel >= 0 && trDay >= 0 && trTrips[trSel] ? trDay - trTrips[trSel].d0 + 1 : 0);
function trOpenPhotos() {
  if (!trWin) return;
  // 열 격자: 그 경로의 머문 곳을 모두 담은 경계(머문 곳 박스의 합집합에 사방 0.01도)와 기간으로 건 사진 (앱 0.21.27)
  const sb = ((trip && trip.stops) || []).map((x) => x.box);
  if (!sb.length) return;
  const m = 0.01, box = { west: Math.min(...sb.map((b) => b.west)) - m, south: Math.min(...sb.map((b) => b.south)) - m, east: Math.max(...sb.map((b) => b.east)) + m, north: Math.max(...sb.map((b) => b.north)) + m };
  setLoc({ n: trCount, trip: trPlace + " 여행" + (trDayNo ? ` ${trDayNo}일차` : "") + " 사진", box: { ...box, t_from: trWin.f, t_to: trWin.t } });
  pgOpen = true;
}
function trPick(i) {
  const t = trTrips && trTrips[i];
  if (!t) return;
  trSel = i;
  trDay = -1;
  trHome = t.home;
  loc && loc.trip && setLoc(null);
  trLoad(tripSpan(t.d0, t.d1));
}
function trPickDay(d) {
  const t = trTrips && trTrips[trSel];
  if (!t) return;
  trDay = d;
  trHome = t.home;
  loc && loc.trip && setLoc(null);
  trLoad(d < 0 ? tripSpan(t.d0, t.d1) : tripSpan(d, d + 1));
}
async function trLoad(w) {
  const my = ++trTok;
  trWin = w;
  trip = null;
  trCount = 0;
  trDraw();
  trNote = "경로를 그리는 중이에요";
  try {
    const pts = [];
    let cursor = null, pages = 0, cut = false;
    do {
      const qs = new URLSearchParams({ west: -180, south: -89, east: 180, north: 89, limit: 300, t_from: w.f, t_to: w.t });
      mxSc !== "all" && qs.set("scope", mxSc);
      cursor && qs.set("cursor", cursor);
      const r = await fetch("/api/map/photos?" + qs, { credentials: "same-origin" });
      if (!r.ok) throw new Error("trip " + r.status);
      const j = await r.json();
      if (my !== trTok) return;
      for (const it of j.items || []) {
        const ms = Date.parse(it.taken_at || "");
        it.latitude != null && it.longitude != null && !isNaN(ms) && pts.push({ it, lat: it.latitude, lon: it.longitude, ms });
      }
      cursor = j.has_more && j.next_cursor ? j.next_cursor : null;
      if (cursor && ++pages >= 10) (cut = true), (cursor = null);
    } while (cursor);
    // 집 나라에서 출발한 구간은 그리지 않는다: 집 나라 안의 사진(출발 공항 등)은 머문 곳을 만들기 전에 뺀다 (앱 0.21.27)
    let keep = pts;
    if (trHome && trHome.length) {
      const G2 = await mxCqLoad();
      if (my !== trTok) return;
      const home = new Set(trHome), memo = new Map();
      keep = [];
      for (let i = 0; i < pts.length; ) {
        const t0 = performance.now();
        for (; i < pts.length && performance.now() - t0 < 8; i++) {
          const p = pts[i], k = p.lat.toFixed(2) + "," + p.lon.toFixed(2);
          let c = memo.get(k);
          if (c === undefined) memo.set(k, (c = (h => (h >= 0 ? G2.c[h].f.properties.id : null))(mxCqHit(G2, p.lat, p.lon))));
          home.has(c) || keep.push(p);
        }
        if (i < pts.length) {
          await new Promise((r) => setTimeout(r));
          if (my !== trTok) return;
        }
      }
    }
    pts.length = 0;
    pts.push(...keep);
    pts.sort((a, b) => a.ms - b.ms);
    const stops = [];
    let cur = [];
    const close = () => {
      if (!cur.length) return;
      const m = 0.0005;
      stops.push({
        lat: cur.reduce((s, p) => s + p.lat, 0) / cur.length,
        lon: cur.reduce((s, p) => s + p.lon, 0) / cur.length,
        items: cur.map((p) => p.it),
        t0: cur[0].ms,
        t1: cur[cur.length - 1].ms,
        box: { west: Math.min(...cur.map((p) => p.lon)) - m, south: Math.min(...cur.map((p) => p.lat)) - m, east: Math.max(...cur.map((p) => p.lon)) + m, north: Math.max(...cur.map((p) => p.lat)) + m },
      });
      cur = [];
    };
    for (const p of pts) {
      if (cur.length) {
        const la = cur.reduce((s, q) => s + q.lat, 0) / cur.length, lo = cur.reduce((s, q) => s + q.lon, 0) / cur.length;
        if (trMeters(la, lo, p.lat, p.lon) > 300 || p.ms - cur[cur.length - 1].ms > 3 * 36e5) close();
      }
      cur.push(p);
    }
    close();
    trip = { stops, cut };
    trCount = stops.reduce((a, x) => a + x.items.length, 0);
    trNote = !stops.length ? "이 기간에는 위치가 있는 사진이 없어요" : cut ? "사진이 많아 최근 3,000장까지만 이었어요" : null;
    trDraw();
  } catch (e) {
    if (my !== trTok) return;
    noted("여행 경로", e);
    trNote = TR_FAIL;
  }
}
function trDraw() {
  const m = C.map, st = (trOn && trip && trip.stops) || [], feats = [];
  for (let i = 1; i < st.length; i++) {
    const a = st[i - 1], b = st[i];
    feats.push({ type: "Feature", geometry: { type: "LineString", coordinates: [[a.lon, a.lat], [b.lon, b.lat]] }, properties: { gap: b.t0 - a.t1 > 6 * 36e5 ? 1 : 0, t: (i - 0.5) / (st.length - 1) } });
  }
  C.data.trip = { type: "FeatureCollection", features: feats };
  if (!m) return;
  try {
    m.getSource("mx-trip") && m.getSource("mx-trip").setData(C.data.trip);
  } catch { /* 의도: 스타일을 읽는 중이면 style.load 에서 다시 */ }
  if (!st.length) return void (m.getSource("mx-pins") && (mxPinsStop(), mxPinsInstall(m, trOn)));
  const k = trWin.f + "|" + trWin.t;
  if (trFit !== k) {
    trFit = k;
    // 0.88.12 (앱 0.21.25): 여행은 넓게 보인다. 머문 곳을 모두 담고 둘레(위·아래·좌·우)에 각각 폭의 60% 를 더 둔다(폭이 0.02도 미만이면 0.02도 기준).
    // 확대는 10 을 넘기지 않고, 한 곳뿐이면 9
    if (st.length === 1) m.easeTo({ center: [st[0].lon, st[0].lat], zoom: 9, duration: 450 });
    else {
      let s = 90, n = -90, w = 180, e = -180;
      for (const p of st) (s = Math.min(s, p.lat)), (n = Math.max(n, p.lat)), (w = Math.min(w, p.lon)), (e = Math.max(e, p.lon));
      const sa = Math.max(n - s, 0.02) * 0.6, so = Math.max(e - w, 0.02) * 0.6;
      m.fitBounds([[Math.max(-180, w - so), Math.max(-85, s - sa)], [Math.min(180, e + so), Math.min(85, n + sa)]], { padding: { left: 48, top: 84, right: 80, bottom: desk ? 200 : 270 }, maxZoom: 10, duration: 450 });
    }
  }
  const accent = getComputedStyle(document.documentElement).getPropertyValue("--bx-blue").trim() || "#4b4fd9";
  mxPlaceStops(m, st, accent);
}
function trSet(on) {
  trOn = on;
  trTok++;
  trip = null;
  trWin = null;
  trFit = "";
  trTrips = null;
  trSel = -1;
  trDay = -1;
  trCount = 0;
  trHome = null;
  trNote = on ? TR_FIND : null;
  on && trFind();
  if (on || (loc && loc.trip)) setLoc(null);
  on || mxPinsStop();
  phLayers();
  on || trDraw();
}
function phSet(on) {
  phOn = on;
  on ? setLoc(null) : mxPinsStop();
  phLayers();
  on && phRun();
}
// 핀: 한 장이면 크게 보기, 여럿이면 확대, 충분히 확대했으면 그 칸의 사진 목록 ("이곳의 사진")
function pinPick(e) {
  const m = C.map;
  if (trOn && m && m.getLayer("mx-pins")) {
    // 머문 곳 핀: 한 장이면 크게 보기, 여럿이면 그곳에서 그동안 찍은 사진
    const f = m.queryRenderedFeatures(e.point, { layers: ["mx-pins"] })[0], s = f && trip && trip.stops[f.properties.si];
    if (!s) return;
    if (s.items.length === 1) return void setViewer({ items: [s.items[0]], index: 0 });
    setLoc({ lat: s.lat, lon: s.lon, n: s.items.length, stay: true, box: { ...s.box, t_from: new Date(s.t0).toISOString(), t_to: new Date(s.t1 + 1000).toISOString() } });
    if (!desk) pgOpen = true;
    return;
  }
  if (!phOn || !m || !m.getLayer("mx-pins")) return;
  const f = m.queryRenderedFeatures(e.point, { layers: ["mx-pins"] })[0];
  if (!f) return;
  const P = f.properties, [lon, lat] = f.geometry.coordinates, it = mxPinCover(P.key), z = m.getZoom();
  if (P.n === 1 && it) setViewer({ items: [it], index: 0 });
  else if (z < 15.5) m.easeTo({ center: [lon, lat], zoom: Math.min(17, z + 2.5), duration: 350 });
  else {
    setLoc({ lat, lon, n: P.n, box: { west: P.w, south: P.s, east: P.e, north: P.nn } });
    if (!desk) pgOpen = true;
  }
}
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
    C.data.hOp = 0.8;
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
    get cqMode() { return cqMode; },
    get onCells() { return phRun; },
  };
  const { cqVis, cqToggle, cqPick, cqBack, cqFly, cqLayers, cityFetch, cqFit } = useCluster(ctx);
  // 폰의 나라·도시 보기 (앱과 같게): 칠한 곳을 누르면 그곳을 강조하고, 아래 단추가 "그곳 사진 N장"이 된다
  function cqPickCard(it) {
    setCq((o) => (o && o.st === "ready" ? { ...o, sel: { name: it.name, n: it.n, id: it.id, kr: it.kr, yy: 0 }, view: false } : o));
    // 0.88.7 (앱 0.21.19 와 같게): 고른 곳이 다 보이게 옮긴다. 날짜변경선을 걸친 나라(경계 상자 폭 180도 넘음)는 사진 칸 범위 ±0.5도로
    const G2 = C.cqG, m = C.map,
      r = G2 && m && (it.kr ? G2.sub : G2.c).find((x) => x.f.properties.id === it.id);
    if (!r) return;
    let [w, s, e, n] = r.bb;
    const cl = r.cl || [];
    if (e - w > 180 && cl.length) {
      w = 180; e = -180; s = 90; n = -90;
      for (const c of cl) {
        s = Math.min(s, c[0]); n = Math.max(n, c[0]); w = Math.min(w, c[1]); e = Math.max(e, c[1]);
      }
      w -= 0.5; s -= 0.5; e += 0.5; n += 0.5;
    }
    try {
      m.fitBounds([[w, s], [e, n]], { padding: 64, duration: 450 });
    } catch { /* 의도: 지도·WebGL 객체가 이미 정리된 뒤에 불려도 무시 */ }
  }

  const { twKey, twQ, setTimeWin, tcLoad } = useTimeWindow(ctx);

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
      : `${loc && !loc.trip ? "이 위치 " : ""}사진 ${isExact ? "" : "약 "}${mxNum(count)}장`);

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
      phLayers();
      cqLayers();
    });
    map.on("load", () => {
      setLib("ready");
      onEnd();
      if (!C.fitted) fitMain(false);
    });
    map.on("click", cqPick);
    map.on("click", pinPick);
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
      phRun();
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
// 0.88.2 (앱과 같게): 보기는 오른쪽 아래 보기 단추의 메뉴에서 고른다 (위쪽 칩 줄은 없앴다)
const VM = [["base", "기본 보기"], ["time", "시간 보기"], ["country", "나라 보기"], ["city", "도시 보기"], ["photo", "사진 보기"], ["filter", "태그·앨범별 보기"], ["trip", "여행 경로"]];
const vmCur = $derived(fl ? "filter" : phOn ? "photo" : trOn ? "trip" : tmOn ? "time" : cq ? cqMode : "base");
function setView(m) {
  vmOpen = false;
  // 태그·앨범별 보기는 고르기 창부터 (고르면 flPick 이 보기를 바꾼다)
  if (m === "filter") return void (fpick = true);
  if (m === vmCur) return;
  fl && flSet(null);
  phOn && phSet(false);
  trOn && trSet(false);
  if (m === "trip") {
    tmOn && timeToggle();
    cq && cqToggle();
    trSet(true);
  } else if (m === "photo") {
    tmOn && timeToggle();
    cq && cqToggle();
    phSet(true);
  } else if (m === "base") {
    tmOn && timeToggle();
    cq && cqToggle();
  } else if (m === "time") {
    timeToggle();
  } else {
    tmOn && timeToggle();
    cqMode = m;
    if (!cq) cqToggle();
    else {
      // 나라 ↔ 도시: 고른 곳을 풀고 칠하는 층만 바꾼다
      setCq((o) => (o ? { ...o, sel: null, view: false, note: null } : o));
      cqLayers();
      !desk && cq.st === "ready" && cqFit(C.cqTok);
      m === "city" && cq.st === "ready" && cityFetch(C.cqTok);
    }
  }
}
// 0.87.7 (앱과 같게): 발자취 칩은 따로 화면(← 발자취)으로 연다. 지도·칩을 가리고 나라 목록을 화면 가득. 닫으면 예전 보기로
// 나라를 누르면 앱처럼 그 나라의 도시 목록(fpC)으로 들어간다
let fp = $state(false),
  fpC = $state.raw(null),
  fpOwn = false;
function closeFp() {
  fp = false;
  fpC = null;
  fpOwn && cq && setView("base");
  fpOwn = false;
}
// 폰(앱과 같게): 바텀시트 없이 지도만. 사진 목록은 아래 단추("지도 범위의 사진 N장")나 나라 카드의 "사진 보기"로 여는 따로 화면
let pgOpen = $state(false);
const pg = $derived(!desk && ((pgOpen && !cqViewOn) || fp || cqViewOn));
const pgOn = $derived(!desk && pgOpen && !cqViewOn);
closeOnBack(() => pgOn, () => (pgOpen = false));
// 여행 사진 격자를 닫으면 그 범위도 푼다 (폰)
$effect(() => {
  if (!desk && !pgOpen && untrack(() => loc && loc.trip)) setLoc(null);
});
// 뒤로 가기(앱과 같게): 고른 곳이 있으면 먼저 풀고, 한 번 더 누르면 기본 보기로
const cqSelOn = $derived(!desk && !!cq && !!cq.sel && !cq.view);
closeOnBack(() => cqSelOn, () => setCq((o) => (o ? { ...o, sel: null } : o)));
closeOnBack(() => !!fl, () => setView("base"));
closeOnBack(() => fpick, () => (fpick = false));
// 0.88.9 (앱 0.21.22 와 같게): 장소 찾기. 고른 곳에 빨간 점을 찍고, 경계가 0.002도보다 넓으면 그 범위에 맞춘다
let placing = $state(false);
closeOnBack(() => placing, () => (placing = false));
function placePick(p) {
  placing = false;
  const m = C.map;
  if (!m) return;
  C.data.sel = mxPoint(p.lat, p.lon);
  m.getSource("mx-sel") && m.getSource("mx-sel").setData(C.data.sel);
  const b = p.box;
  if (b && (b[1] - b[0] > 0.002 || b[3] - b[2] > 0.002))
    m.fitBounds([[b[2], Math.max(-85, b[0])], [b[3], Math.min(85, b[1])]], { padding: { left: 40, top: 84, right: 80, bottom: 140 }, maxZoom: 17, duration: 600 });
  else m.easeTo({ center: [p.lon, p.lat], zoom: 16, duration: 600 });
}
// 0.88.7 (앱 0.21.19 와 같게): 태그·앨범별 보기의 아래 단추·목록 제목은 "태그 X의 사진" / "앨범 X의 사진" (태그에 # 없음)
const flKind = $derived(fl ? (fl.q.tag != null ? "태그" : "앨범") : ""),
  flName = $derived(fl ? (fl.q.tag != null ? fl.q.tag : fl.label) : "");
function flPick(f) {
  fpick = false;
  if (!fl) {
    phOn && phSet(false);
    trOn && trSet(false);
    tmOn && timeToggle();
    cq && cqToggle();
  }
  flSet(f);
}
$effect(() => {
  if (!fp && !pg) return;
  // 고른 곳의 사진을 볼 때는 앱처럼 머리에 그곳 이름(해를 골랐으면 "· N년")
  const sel = cqViewOn && cq.sel;
  bar.title = sel ? sel.name + (sel.yy ? ` · ${sel.yy}년` : "") : fp ? (fpC ? fpC.name + " 발자취" : "발자취") : loc ? (loc.trip || (loc.stay ? "머문 곳의 사진" : "이곳의 사진")) : fl ? `${flKind} ${flName}의 사진` : "지도 범위의 사진";
  bar.back = sel ? cqBack : fp ? (fpC ? () => (fpC = null) : closeFp) : () => ((pgOpen = false), loc && loc.trip && setLoc(null));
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

{#snippet vbtn()}<div class="mx-vwrap"><button
    type="button"
    class="mx-fab mx-vb"
    aria-label="보기"
    aria-haspopup="menu"
    aria-expanded={vmOpen}
    onclick={() => (vmOpen = !vmOpen)}>{@render ico("M12 3l9 5-9 5-9-5 9-5zM3 13l9 5 9-5", 22)}</button>{#if vmOpen}<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions --><div
      class="mx-vback"
      onclick={() => (vmOpen = false)}></div><div class="mx-vmenu" role="menu">{#each VM as [k, l] (k)}<button
          type="button"
          role="menuitemradio"
          aria-checked={vmCur === k}
          onclick={() => setView(k)}><span>{l}</span>{#if vmCur === k}{@render ico("M5 12l5 5L20 7", 20)}{/if}</button>{/each}</div>{/if}</div>{#if fpick}<MxFilterPick cur={fl} onPick={flPick} onClose={() => (fpick = false)} />{/if}{#if placing}<MxPlaceSearch onPick={placePick} onClose={() => (placing = false)} />{/if}{/snippet}
{#snippet flPill()}{#if fl}<div class="mx-flp"><button type="button" class="mx-flp-n" onclick={() => (fpick = true)}>{#if fl.q.tag != null}{@render ico("M3 12V4a1 1 0 0 1 1-1h8l9 9-9 9-9-9zM7.5 7.5h.01", 20)}{:else}<Icon k="album" size={20} />{/if}<span>{flName}</span>{@render ico("M6 9l6 6 6-6", 20)}</button><i></i><button
      type="button" class="mx-flp-x" aria-label="태그·앨범별 보기 끄기" onclick={() => setView("base")}>{@render ico("M6 6l12 12M18 6L6 18", 22)}</button></div>{/if}{/snippet}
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
      aria-label="위치 선택 해제">{loc.trip ? "여행 사진만" : "이 위치만"}{@render ico("M18 6L6 18M6 6l12 12", 14)}</button>{/if}<i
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
    onscroll={onBodyScroll}>{#if cq && !cq.view && (desk || fp)}<MxCqList {cq} {tz} onGo={cqFly} cols={mxCqColsOf(cq)} rows={fp} fpC={fpC} onFpC={(c) => (fpC = c)} />{:else}{@render grid()}{/if}{#if cq && !cq.view && (desk || fp)}{:else}{@render bodyMsg()}{/if}{#if pv &&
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
{#snippet mob()}{#if tmOn}<MxTime {tz} scrub={true} loadTc={tcLoad} onWin={setTimeWin} />{:else if trOn && trTrips && trTrips.length}<MxTrip trips={trTrips} names={trNames} sel={trSel} day={trDay} onTrip={trPick} onDay={trPickDay} />{/if}<div
    class="mx-fabs"><button
      type="button"
      class="mx-fab mx-gps2"
      aria-label="장소 찾기"
      onclick={() => (placing = true)}>{@render ico("M11 18a7 7 0 1 1 0-14 7 7 0 0 1 0 14zM21 21l-5-5", 22)}</button>{@render vbtn()}<button
      type="button"
      class="mx-fab mx-gps2"
      aria-label="내 위치"
      onclick={locate}>{@render ico("M12 8a4 4 0 1 0 0 8 4 4 0 0 0 0-8zM12 2v3M12 19v3M2 12h3M19 12h3", 22)}</button></div>{#if cq && cq.st !== "ready"}<p
    class="mx-cqn"
    role="status">사진 위치를 세는 중이에요</p>{:else if cq && cqMode === "city" && cq.note}<p
    class="mx-cqn"
    role="status">{cq.note}</p>{:else if trOn && trNote}<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_noninteractive_element_interactions --><p
    class="mx-cqn"
    role="status"
    onclick={() => trNote === TR_FAIL && (trTrips ? trWin && trLoad(trWin) : trFind())}>{trNote}</p>{/if}{@render flPill()}{#if cq && cq.st === "ready" && cq.sel && !pg}<button
    type="button"
    class="mx-xfab"
    onclick={() => cqFly({ name: cq.sel.name, n: cq.sel.n, id: cq.sel.id, kr: !!cq.sel.kr, yy: 0 })}>{@render ico("M4 5h16v14H4zM4 15l4.5-4.5 4 4L15 12l5 5M15.5 8.5h.01", 22)}<span>{`${cq.sel.name} 사진 ${mxNum(cq.sel.n)}장`}</span></button>{:else if trOn}{#if !pg && trSel >= 0 && trCount > 0}<button
    type="button"
    class="mx-xfab"
    onclick={trOpenPhotos}>{@render ico("M4 5h16v14H4zM4 15l4.5-4.5 4 4L15 12l5 5M15.5 8.5h.01", 22)}<span class="mx-fbt mx-fbt-t"><b>{trPlace}</b><span>{trDayNo ? ` 여행 ${trDayNo}일차 사진 ${mxNum(trCount)}장` : ` 여행 사진 ${mxNum(trCount)}장`}</span></span></button>{/if}{:else if !pg && count > 0 && !(cq && cq.st !== "ready")}<button
    type="button"
    class="mx-xfab"
    onclick={() => (pgOpen = true)}>{@render ico("M4 5h16v14H4zM4 15l4.5-4.5 4 4L15 12l5 5M15.5 8.5h.01", 22)}{#if fl && !loc}<span class="mx-fbt"><span>{flKind + " "}</span><b>{flName}</b><span>의 사진 {mxNum(count)}장</span></span>{:else}<span>{`${loc ? (loc.stay ? "머문 곳의 사진" : "이곳의 사진") : "지도 범위의 사진"} ${mxNum(count)}장`}</span>{/if}</button>{/if}{/snippet}
{#snippet mxPill()}{#if tmOn && desk}<MxTime {tz} pill={true} loadTc={tcLoad} onWin={setTimeWin} onClose={timeToggle} />{:else if trOn && desk}{#if trNote}<p class="mx-cqn" role="status">{trNote}</p>{/if}{/if}{/snippet}
<div
  {@attach attachRef(rootR)}
  class={"mx-root" +
        (desk ? " mx-desk" : " mx-mob") +
        (moving ? " mx-moving" : "") +
        (tmOn ? " mx-timeon" : "") +
        (fp || pg ? " mx-fpon" : "")}
  style={styleStr({ "--mx-top": top + "px", "--mx-split": split * 100 + "%" })}><div
    {@attach attachRef(mapR)}
    class="mx-map"><MxMapCanvas onReady={ready} />{#if !desk}{@render mob()}{:else}{@render flPill()}{#if trOn && trTrips && trTrips.length}<MxTrip trips={trTrips} names={trNames} sel={trSel} day={trDay} onTrip={trPick} onDay={trPickDay} />{/if}{/if}<div
      class="mx-tools"><div
        class="mx-tools-r">{#if desk}<div
          class="mx-zoom"><button
            type="button"
            aria-label="확대"
            onclick={() => zoomBy(1)}>{@render ico("M12 5v14M5 12h14")}</button><button
            type="button"
            aria-label="축소"
            onclick={() => zoomBy(-1)}>{@render ico("M5 12h14")}</button></div>{/if}{#if desk}{@render vbtn()}<button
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

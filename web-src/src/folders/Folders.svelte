<script>
  import EmptyArt from "../ui/EmptyArt.svelte";
  import { noted } from "../lib/core/safe.js";
  import { sh } from "../lib/core/shared.js";
  import { untrack } from "svelte";
  import { pillSet, bar } from "../lib/bar.svelte.js";
  import { viewerReturn } from "../lib/viewer-return.js";
  import { text, styleStr, noFalse, fnOrNull, attachRef } from "../lib/dom.js";
  import { apiFetch } from "../lib/core/net.js";
  import { gxScrubIndex, gxScrubMonth } from "../lib/core/scrub.js";
  import { fxMem, FX_PREFS, fxPrefsLoad, fxPrefsSave, fxBytes, fxN, fxDate, fxCount, fxReg, FX_FSORT, FX_SORT, FX_KIND, FX_ICON, fxPlace, fxKey, fxAutoG, fxAutoC, fxUrl, fxMake, fxPut, fxRestore, fxStatIds, fxFetchStats } from "../lib/core/folders.js";
  import { closeOnBack, watch, _init, fxUseBack, pinchColumns } from "../lib/hooks.svelte.js";
  import GxIp from "../ui/Thumb.svelte";
  import jp from "../viewer/Viewer.svelte";
  import GxScrub from "../ui/GxScrub.svelte";
  import GxCard from "../ui/GxCard.svelte";
let { tz, toast, top, scope, acct } = $props();
fxRestore(acct);
if (fxMem.stackScope !== void 0 && fxMem.stackScope !== (scope || "all")) {
    fxMem.stack = [];
    fxMem.q = "";
  }
fxMem.stackScope = scope || "all";
let stack = $state.raw(fxMem.stack);
const setStack = (v) => { stack = typeof v === "function" ? v(stack) : v; };
let prefs = $state.raw(_init(fxPrefsLoad));
const setPrefsS = (v) => { prefs = typeof v === "function" ? v(prefs) : v; };
let d = $state.raw(null);
const setD = (v) => { d = typeof v === "function" ? v(d) : v; };
let err = $state.raw(null);
const setErr = (v) => { err = typeof v === "function" ? v(err) : v; };
let busy = $state.raw(false);
const setBusy = (v) => { busy = typeof v === "function" ? v(busy) : v; };
let more = $state.raw(false);
const setMore = (v) => { more = typeof v === "function" ? v(more) : v; };
let sheet = $state.raw(null);
const setSheet = (v) => { sheet = typeof v === "function" ? v(sheet) : v; };
let q = $state.raw(fxMem.q);
const setQ = (v) => { q = typeof v === "function" ? v(q) : v; };
let qs = $state.raw("folder");
const setQs = (v) => { qs = typeof v === "function" ? v(qs) : v; };
let sr = $state.raw(null);
const setSr = (v) => { sr = typeof v === "function" ? v(sr) : v; };
let viewer = $state.raw(null);
const setViewer = (v) => { viewer = typeof v === "function" ? v(viewer) : v; };
let live = $state.raw(null);
const setLive = (v) => { live = typeof v === "function" ? v(live) : v; };
let width = $state.raw(0);
const setWidth = (v) => { width = typeof v === "function" ? v(width) : v; };
const viewerR = { current: null };
const bodyR = { current: null };
const rootR = { current: null };
const reqN = { current: 0 };
const stackR = { current: stack };
const retryT = { current: 0 };
const cur = $derived(stack.length ? stack[stack.length - 1] : null);
const back = fxUseBack({ stack, setStack });
closeOnBack(() => (viewer != null), () => (() => setViewer(null))());
const setPrefs = (p) => {
    fxPrefsSave(p);
    setPrefsS(p);
  };
const pkey = $derived(fxKey(scope, prefs));
function saveScroll() {
    const el = bodyR.current;
    if (el) fxMem.scroll.set(cur == null ? "root" : cur, el.scrollTop);
  }
function enter(id, name) {
    name && fxMem.names.set(id, name);
    saveScroll();
    back.push();
    setStack((s) => [...s, id]);
    setQ("");
    setSr(null);
  }
function goCrumb(id) {
    saveScroll();
    const k = stack.indexOf(id);
    if (k >= 0) {
      back.up(stack.length - 1 - k);
      setStack((s) => s.slice(0, k + 1));
    } else if (id !== cur) {
      back.push();
      setStack((s) => [...s, id]);
    }
    setQ("");
    setSr(null);
  }
function goRoot() {
    saveScroll();
    back.up(stack.length);
    setStack([]);
    setQ("");
    setSr(null);
  }
function goUp() {
    if (stack.length) {
      saveScroll();
      back.up(1);
      setStack((s) => s.slice(0, -1));
    }
  }
let _s36 = $state.raw(0);
const setSv = (v) => { _s36 = typeof v === "function" ? v(_s36) : v; };
// 0.82.1: 개수가 도착하면 _s36 이 바뀐다. 아래 세 함수가 이 값을 읽어야 폴더 칸이 다시 그려진다
// (읽는 곳이 없어서 "개수 확인 중…"이 다른 동작을 할 때까지 남아 있었다)
const statRec = (id) => (_s36, fxMem.stats.get(id));
const statOf = (id) => {
    const r = (_s36, fxMem.stats.get(id));
    return r && r.v && Date.now() - r.at < 216e5 ? r.v : null;
  };
const isHidden = (id) => {
    const r = (_s36, fxMem.stats.get(id));
    if (!r) return false;
    if (r.hidden) return Date.now() - r.at < 12e4;
    const v = r.v;
    return !!(v && v.complete && !v.total.files && !v.child_folders);
  };
const fetchStats = (ids, tries) =>
    fxFetchStats(ids, tries, () => setSv((n) => n + 1));
const wantStats = (nd) => fetchStats(fxStatIds(nd), 0);
function sortTiles(list) {
    const k = prefs.fsort,
      rev = prefs.forder === "desc" ? -1 : 1;
    const val = (f) => {
      if (k === "name") return f.name;
      if (k === "mtime") return f.modified_at || null;
      const st = statOf(f.id);
      if (!st) return null;
      const [w, m] = k.split("_");
      return (w === "direct" ? st.direct : st.total)[
        m === "size" ? "size" : "files"
      ];
    };
    return list
      .map((f) => [f, val(f)])
      .sort((x, y) => {
        if (x[1] == null || y[1] == null)
          return x[1] == null ? (y[1] == null ? 0 : 1) : -1;
        const c =
          typeof x[1] === "string"
            ? x[1].localeCompare(y[1], "ko", {
                sensitivity: "base",
                numeric: true,
              })
            : x[1] - y[1];
        return c * rev || x[0].name.localeCompare(y[0].name, "ko");
      })
      .map((x) => x[0]);
  }
const urlFor = (fid, cursor) => fxUrl(prefs, scope, fid, cursor);
function load(fid, tries) {
    const my = ++reqN.current,
      key = (fid == null ? "root" : fid) + "|" + pkey,
      hit = fxMem.cache.get(key);
    clearTimeout(retryT.current);
    if (hit && Date.now() - hit.at < 6e4) {
      setD(hit);
      setErr(null);
      setBusy(false);
      restoreScroll(fid);
      wantStats(hit);
      prefetchKids(hit);
      return;
    }
    if (hit) {
      setD(hit);
      setErr(null);
    } else if (!(d && d.fid === fid)) {
      setD(null);
    }
    setBusy(true);
    apiFetch(urlFor(fid))
      .then((r) => {
        if (my !== reqN.current) return;
        const nd = fxMake(fid, key, r);
        fxPut(nd);
        setD(nd);
        setErr(null);
        setBusy(false);
        restoreScroll(fid);
        wantStats(nd);
        prefetchKids(nd);
        if (!nd.complete && (tries || 0) < 6)
          retryT.current = setTimeout(
            () => my === reqN.current && load(fid, (tries || 0) + 1),
            1500,
          );
      })
      .catch((e) => {
        if (my !== reqN.current) return;
        setBusy(false);
        setErr(
          e && e.status === 401
            ? "auth"
            : e && e.status === 404
              ? "gone"
              : "net",
        );
      });
  }
const pfT = { current: 0 };
function prefetch(fid) {
    const key = fid + "|" + pkey,
      hit = fxMem.cache.get(key);
    if ((hit && Date.now() - hit.at < 6e4) || fxMem.pf.has(key))
      return Promise.resolve();
    fxMem.pf.add(key);
    return apiFetch(urlFor(fid))
      .then((r) => {
        const nd = fxMake(fid, key, r);
        fxPut(nd);
        fetchStats(fxStatIds(nd), 0);
      })
      .catch((e) => noted("폴더 목록 불러오기", e))
      .then(() => fxMem.pf.delete(key));
  }
function prefetchKids(nd) {
    clearTimeout(pfT.current);
    const ids = [];
    for (const f of nd.folders || []) ids.push(f.id);
    for (const sc2 of nd.sections || [])
      for (const f of sc2.folders) ids.push(f.id);
    const todo = ids.filter((i) => !isHidden(i)).slice(0, 4);
    if (!todo.length) return;
    const my = reqN.current;
    pfT.current = setTimeout(() => {
      const lane = async () => {
        while (todo.length && my === reqN.current) await prefetch(todo.shift());
      };
      lane();
    }, 1200);
  }
const pendScroll = { current: null };
function restoreScroll(fid) {
    pendScroll.current = fid == null ? "root" : fid;
  }
watch(() => [d], () => {
    const k = pendScroll.current,
      el = bodyR.current;
    if (k == null || !el || !d) return;
    if ((d.fid == null ? "root" : d.fid) !== k) return;
    pendScroll.current = null;
    el.scrollTop = fxMem.scroll.get(k) || 0;
  });
const scopeR = { current: scope || "all" };
watch(() => [scope], () => {
    const sc2 = scope || "all";
    if (scopeR.current === sc2) return;
    scopeR.current = sc2;
    fxMem.stackScope = sc2;
    if (stackR.current.length) {
      back.up(stackR.current.length);
      setStack([]);
    }
    setQ("");
    setSr(null);
  });
watch(() => [cur, pkey], () => {
    if (!q) load(cur, 0);
    return () => {
      clearTimeout(retryT.current);
      clearTimeout(pfT.current);
    };
  });
function loadMore() {
    if (more || !d || !d.next || cur == null) return;
    setMore(true);
    const fid = cur,
      base = d;
    apiFetch(urlFor(fid, d.next))
      .then((r) => {
        if (fid !== stackR.current[stackR.current.length - 1]) return;
        fxReg(r.files.items);
        const nd = {
          ...base,
          items: base.items.concat(r.files.items),
          next: r.files.next_cursor,
          at: base.at,
        };
        fxMem.cache.set(base.key, nd);
        setD(nd);
        setMore(false);
      })
      .catch(() => {
        setMore(false);
        toast &&
          toast(
            "목록을 더 불러오지 못했어요",
          );
      });
  }
const sentR = { current: null };
watch(() => [d, more, q], () => {
    const el = sentR.current,
      root = bodyR.current;
    if (!el || !root || !d || !d.next || q) return;
    const io2 = new IntersectionObserver(
      (es) => {
        if (es.some((x) => x.isIntersecting)) loadMore();
      },
      { root, rootMargin: "800px 0px" },
    );
    io2.observe(el);
    return () => io2.disconnect();
  });
watch(() => [q, qs, cur], () => {
    const t = q.trim();
    if (!t) {
      setSr(null);
      return;
    }
    const my = ++reqN.current;
    setSr((s) => ({ ...(s || {}), pending: true }));
    const tm = setTimeout(() => {
      const p = new URLSearchParams({
        q: t,
        scope: cur == null ? "all" : qs,
        limit: "60",
      });
      if (cur != null && qs !== "all") p.set("folder_id", cur);
      apiFetch("/api/folders/search?" + p)
        .then((r) => {
          if (my !== reqN.current) return;
          fxReg(r.files);
          setSr({
            folders: r.folders,
            files: r.files,
            pending: false,
            complete: r.complete !== false,
          });
        })
        .catch(
          () =>
            my === reqN.current &&
            setSr({ folders: [], files: [], pending: false, error: true }),
        );
    }, 300);
    return () => clearTimeout(tm);
  });
watch(() => [], () => {
    const el = rootR.current;
    if (!el) return;
    const ro2 = new ResizeObserver(() => setWidth(el.clientWidth));
    ro2.observe(el);
    setWidth(el.clientWidth);
    return () => ro2.disconnect();
  });
const W0 = $derived(width || 360);
const live0 = $derived(live);
const gcols = $derived(prefs.fg || fxAutoG(W0));
const ccols = $derived(prefs.fc ? Math.max(3, prefs.fc) : fxAutoC(W0));
const liveN = (lv, lo2, hi) =>
    Math.max(
      lo2,
      Math.min(hi, Math.ceil((lv.W + lv.gap) / (lv.w + lv.gap) - 1e-4)),
    );
const cols = $derived(live0 && live0.k === "f" ? liveN(live0, 3, 7) : gcols);
const cc2 = $derived(live0 && live0.k === "c" ? liveN(live0, 3, 7) : ccols);
const cellPx = $derived(live0 && live0.k === "f"
      ? live0.w
      : Math.floor((W0 - (cols - 1) * 2) / cols));
const gridSt = (k) => {
    if (prefs.view === "list") return void 0;
    if (live0 && live0.k === k) {
      const n = k === "f" ? cols : cc2;
      return {
        gridTemplateColumns: `repeat(${n}, ${live0.w}px)`,
        width: n * live0.w + (n - 1) * live0.gap,
      };
    }
    return k === "f"
      ? { "--fx-cols": gcols }
      : { gridTemplateColumns: `repeat(${ccols}, minmax(0, 1fr))` };
  };
const tsz = $derived(cellPx * Math.min(2, window.devicePixelRatio || 1) > 520
      ? 1080
      : cellPx * Math.min(2, window.devicePixelRatio || 1) > 200
        ? 480
        : 160);
const pzR = { current: {} };
const anchR = { current: null };
pinchColumns(bodyR, pzR, setLive, anchR, () => (live), () => (prefs));
watch(() => [], () => viewerReturn(() => rootR.current, (ix) => {
    const v = viewerR.current,
      id = v && v.items[ix] && v.items[ix].id,
      e = id && rootR.current && rootR.current.querySelector(`[data-gxid="${id}"]`);
    e && e.scrollIntoView({ block: "nearest" });
  }));
function openViewer(items, ix, e) {
    const im = e && e.currentTarget && e.currentTarget.querySelector("img");
    if (e && e.currentTarget)
      sh.gxFrom = {
        id: items[ix].id,
        r: e.currentTarget.getBoundingClientRect(),
        s:
          im && im.complete && im.naturalWidth ? im.currentSrc || im.src : null,
        nw: im ? im.naturalWidth : 0,
        nh: im ? im.naturalHeight : 0,
      };
    setViewer({ items, index: ix });
  }


const qOn = $derived(q.trim().length > 0);
const dR = { current: d };
const labelAt = () => {
    const el = bodyR.current,
      g = el && el.querySelector(".fx-files"),
      it = dR.current && dR.current.items;
    if (!g || !it || !it.length) return "";
    const ix = gxScrubIndex(g.children, el.getBoundingClientRect().top + 4);
    const f = it[Math.max(0, Math.min(ix, it.length - 1))];
    return gxScrubMonth(f && f.taken_at, tz);
  };
const fdR = { current: null };
watch(() => [cols, cc2], () => {
    const k = cols + "/" + cc2;
    if (fdR.current === null) {
      fdR.current = k;
      return;
    }
    if (fdR.current === k) return;
    fdR.current = k;
    try {
      if (matchMedia("(prefers-reduced-motion:reduce)").matches) return;
      bodyR.current &&
        bodyR.current
          .querySelectorAll(".fx-files,.fx-folders")
          .forEach((g) =>
            g.animate([{ opacity: 0.45 }, { opacity: 1 }], {
              duration: 220,
              easing: "ease-out",
            }),
          );
    } catch { /* 의도: 브라우저가 그 기능을 지원하지 않거나 허용하지 않으면 건너뜀 */ }
  });
const lastCr = { current: [] };


const crumbs = $derived(cur == null
      ? []
      : d && d.fid === cur
        ? d.crumbs
        : fxMem.names.has(cur)
          ? [
              ...lastCr.current.filter((c) => c.id !== cur),
              { id: cur, name: fxMem.names.get(cur) },
            ]
          : lastCr.current);

const filtered = $derived(prefs.kind !== "all" ||
    prefs.fsort !== "name" ||
    prefs.forder !== "asc" ||
    prefs.sort !== "name" ||
    prefs.order !== "asc");

$effect.pre(() => {
  stackR.current = stack;
});

$effect.pre(() => {
  viewerR.current = viewer;
});

$effect.pre(() => {
  fxMem.stack = stack;
});

$effect.pre(() => {
  fxMem.q = q;
});

$effect.pre(() => {
  pzR.current = { prefs, setPrefs, gcols, ccols };
});

$effect.pre(() => {
  dR.current = d;
});

$effect.pre(() => {
  if (d && d.fid === cur && d.crumbs.length) lastCr.current = d.crumbs;
});

const C_jp = jp;
// 0.56.0 (사용자 요청): 폴더의 위쪽 버튼(위치 교정·보기 방식·정렬)은 오른쪽 위 알약에, 업로드 왼쪽으로
$effect(() => {
  const a = pillSet(fxTools);
  return () => a();
});
let pathOpen = $state(false);
$effect(() => { cur; pathOpen = false; });
</script>
{#snippet ico(k, s = 20)}<svg
  viewBox="0 0 24 24"
  width={noFalse(s)}
  height={noFalse(s)}
  fill="none"
  stroke="currentColor"
  stroke-width="1.9"
  stroke-linecap="round"
  stroke-linejoin="round"
  aria-hidden="true"><path
    d={noFalse(FX_ICON[k])}></path></svg>{/snippet}
{#snippet folderTile(f0)}{@const st = statOf(f0.id)}{@const wait = !st}{@const f = st ? { ...f0, ...st } : f0}{@const direct = wait ? 0 : f.direct.files}{@const tot = wait ? 0 : f.total.files}{@const same = direct === tot}{@const extra = [
      fxBytes(f.total && f.total.size),
      prefs.fsort === "mtime" && f.modified_at
        ? fxDate(f.modified_at, tz)
        : null,
      f.complete ? null : "확인 중",
    ]
      .filter(Boolean)
      .join(" \xB7 ")}{#key f.id}<GxCard id={f.id} name={f.name} cover={!wait && f.cover ? f.cover : null} list={prefs.view === "list"} label={wait
        ? `폴더 ${f.name}`
        : `폴더 ${f.name}, 하위 포함 ${tot}개`} onClick={() => enter(f.id, f.name)} onPointerDown={() => prefetch(f.id)} lines={wait
        ? [{ t: "개수 확인 중…", all: 1 }]
        : [
            {
              t: [f.child_folders ? `폴더 ${f.child_folders}` : null, f.direct && f.direct.files ? fxCount(f.direct) : null].filter(Boolean).join(" • ") || "미디어 없음",
            },
            {
              t: !same ? `하위 포함 ${fxN(tot)}개` : null,
              all: 1,
            },
            { t: extra, all: 1 },
          ]}>{#snippet icon()}{@render ico("folder", 34)}{/snippet}</GxCard>{/key}{/snippet}
{#snippet fileCell(it, ix, items)}{#if prefs.view === "list"}{#key it.id}<button
  type="button"
  class="fx-fr"
  data-gxid={it.id}
  onclick={(e) => openViewer(items, ix, e)}
  aria-label={it.name}><span
    class="fx-th"><GxIp item={it} size={160} compact={true} /></span><span
    class="fx-meta"><b
      class="fx-name">{it.name}</b><span
      class="fx-sub">{[
                it.type === "video" ? "동영상" : "사진",
                fxBytes(it.size),
                it.captured
                  ? fxDate(it.taken_at, tz) + " 촬영"
                  : "촬영 시각 없음",
              ].join(" \xB7 ")}</span></span></button>{/key}{:else}{#key it.id}<button
  type="button"
  class="fx-cell"
  data-gxid={it.id}
  onclick={(e) => openViewer(items, ix, e)}
  aria-label={`${it.type === "video" ? "동영상" : "사진"} ${it.name}`}><GxIp item={it} size={tsz} compact={cellPx < 56} /></button>{/key}{/if}{/snippet}
{#snippet chip(on, label, fn2)}<button
  type="button"
  class={"fx-chip" + (on ? " fx-on" : "")}
  aria-pressed={on}
  onclick={fn2}>{label}</button>{/snippet}
{#snippet body()}{#if qOn}{@const s = sr || {}}<div
  class="fx-res">{#if cur != null}<div
    class="fx-seg"
    role="group"
    aria-label="검색 범위">{#each [
            ["folder", "현재 폴더"],
            ["subtree", "하위 포함"],
            ["all", "전체"],
          ] as [k, l]}{@render chip(qs === k, l, () => setQs(k))}{/each}</div>{/if}{#if s.pending &&
        !s.files}<p
    class="fx-msg"
    role="status">검색 중…</p>{/if}{#if s.error}<p
    class="fx-msg">검색하지 못했어요. 잠시 뒤 다시 시도해 주세요</p>{/if}{#if s.complete === false}<p
    class="fx-msg fx-note">폴더 권한을 아직 확인하는 중이라 결과가 일부일 수 있어요</p>{/if}{#if s.files &&
        !s.folders.length &&
        !s.files.length &&
        !s.pending}<EmptyArt kind="search" text={`'${q.trim()}'에 맞는 폴더나 파일이 없어요`} />{/if}{#if s.folders &&
        s.folders.length > 0}<h3
    class="fx-h">폴더</h3>{/if}{#if s.folders}{#each s.folders as f ("f" + f.id)}<button
    type="button"
    class="fx-sr"
    onclick={() => goCrumb(f.id)}><span
      class="fx-ficon">{@render ico("folder", 24)}</span><span
      class="fx-meta"><b
        class="fx-name">{f.name}</b><span
        class="fx-sub">{["폴더", ...f.path].join(" \xB7 ") +
                  ` \xB7 ${fxN(f.total.files)}개`}</span></span></button>{/each}{/if}{#if s.files &&
        s.files.length > 0}<h3
    class="fx-h">사진·동영상</h3>{/if}{#if s.files}{#each s.files as it, ix (it.id)}<div
    class="fx-sr"><button
      type="button"
      class="fx-srmain"
      onclick={(e) => openViewer(s.files, ix, e)}
      aria-label={it.name}><span
        class="fx-th"><GxIp item={it} size={160} compact={true} /></span><span
        class="fx-meta"><b
          class="fx-name">{it.name}</b><span
          class="fx-sub">{[
                    it.type === "video" ? "동영상" : "사진",
                    ...it.path,
                  ].join(" \xB7 ")}</span></span></button><button
      type="button"
      class="fx-go"
      aria-label="이 파일이 있는 폴더로 이동"
      onclick={() => goCrumb(it.folder_id)}>{@render ico("chev", 18)}</button></div>{/each}{/if}</div>{:else if err}<div
  class="fx-state"
  role="alert"><p>{#if err === "auth"}로그인이 만료되었어요. 다시 로그인해 주세요{:else if err === "gone"}이 폴더를 찾을 수 없어요. 삭제되었거나 볼 수 있는 권한이 없어요{:else}폴더를 불러오지 못했어요. 네트워크를 확인해 주세요{/if}</p>{#if err === "gone"}<button
    type="button"
    class="fx-btn"
    onclick={fnOrNull(stack.length > 1 ? goUp : goRoot)}>{#if stack.length > 1}상위 폴더로{:else}처음으로{/if}</button>{:else if err === "net"}<button
    type="button"
    class="fx-btn"
    onclick={() => load(cur, 0)}>다시 시도</button>{/if}</div>{:else if !d}<div
  class="fx-state fx-wait"
  role="status"
  aria-busy="true"><i
    class="mx-spin"></i><p>폴더를 불러오는 중</p></div>{:else}{@const showFolders = prefs.kind !== "photo" && prefs.kind !== "video"}{@const showFiles = prefs.kind !== "folder"}{@const f = d.folder}{@const cs = cur != null ? statOf(cur) : null}{@const list = (d.folders || []).filter((x) => !isHidden(x.id))}{@const secs = d.sections || []}{@const empty =
      cur == null
        ? !secs.some(
            (x) =>
              x.folders.some((y) => !isHidden(y.id)) ||
              (statOf(x.id) && statOf(x.id).direct.files),
          )
        : !list.length && !d.items.length}{@const fv = prefs.view === "list" ? " fx-listv" : ""}{#if !d.complete}<p
  class="fx-msg fx-note"
  role="status">폴더 권한을 확인하는 중이에요. 곧 목록이 채워져요</p>{/if}{#if cur == null &&
        showFolders}{#each secs as sec}{@const es = statOf(sec.id)}{@const own = es && es.direct.files > 0}{@const kids = sec.folders.filter((x) => !isHidden(x.id))}{#key sec.id}<section
  class="fx-sec">{#if secs.length > 1 || sec.kind}<h3
    class="fx-h fx-hp"><span class={"fx-hp-i fx-hp-" + (sec.place || sec.kind)}><svg viewBox="0 0 24 24" width="20" height="20" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d={fxPlace(sec).icon} /></svg></span><span class="fx-hp-t"><span>{sec.label}</span><small>{fxPlace(sec).sub}</small></span></h3>{/if}{#if kids.length || own}<div
    class={"fx-folders" + fv}
    style={styleStr(gridSt("c"))}>{@render tiles(sec.folders)}{#if own}{#key "own"}<button
      type="button"
      class={"fx-card" + (prefs.view === "list" ? " fx-row" : "")}
      onclick={() => enter(sec.id)}><span
        class="fx-cov"><span
          class="fx-ficon">{@render ico("folder", 34)}</span></span><span
        class="fx-meta"><b
          class="fx-name">이 위치의 사진·동영상</b><span
          class="fx-sub">{fxCount(es.direct)}</span></span></button>{/key}{/if}</div>{/if}{#if !kids.length &&
              !own &&
              d.complete &&
              sec.folders.every((x) => statOf(x.id) || isHidden(x.id))}<p
    class="fx-msg fx-quiet">볼 수 있는 폴더가 없어요</p>{/if}</section>{/key}{/each}{/if}{#if cur != null}{#key "sepf"}<div
  class="fx-seph fx-seph2 fx-seph-path"><nav
    class="fx-crumbs"
    aria-label="폴더 경로" {@attach attachRef((el) => { if (el) el.scrollLeft = el.scrollWidth; })}>{#if !(crumbs[0] && crumbs[0].entry)}<button
      type="button"
      class="fx-cr"
      onclick={goRoot}>폴더</button>{/if}{#each crumbs as c, i}{#if i > 0 || !c.entry}{#key "s" + c.id}<span
      aria-hidden="true"
      class="fx-sep">›</span>{/key}{/if}{#key "c" + c.id}<button
      type="button"
      class={"fx-cr" + (i === crumbs.length - 1 ? " fx-cur" : "")}
      aria-current={i === crumbs.length - 1 ? "page" : void 0}
      onclick={() => {
                    if (i === crumbs.length - 1) return;
                    if (c.entry) goRoot();
                    else goCrumb(c.id);
                  }}>{c.name}</button>{/key}{/each}</nav><button
    type="button"
    class="fx-ib fx-info"
    aria-label="폴더 정보"
    onclick={() => setSheet("info")}>{@render ico("info", 20)}</button></div>{/key}{/if}{#if cur != null &&
        showFolders &&
        list.length > 0}<div
  class={"fx-folders" + fv}
  style={styleStr(gridSt("c"))}>{@render tiles(list)}</div>{/if}{#if cur != null &&
        d.canRead &&
        showFolders &&
        list.length > 0}{#key "seph"}<div
  class={"fx-seph fx-seph2" + (list.length > 0 && showFolders ? " fx-seph-on" : "")}>{#if cs && showFiles}<span
    class="fx-sephn">{#if cs.direct.files}{fxCount(cs.direct) + (cs.direct.size ? " \xB7 " + fxBytes(cs.direct.size) : "")}{/if}</span>{/if}</div>{/key}{/if}{#if showFiles &&
        cur != null &&
        d.canRead &&
        d.complete &&
        !busy &&
        !d.items.length}{#key "fxe"}<div
  class={"fx-empty" + (list.length > 0 && showFolders ? "" : " fx-empty-full")}
  role="status"><i
    class="fx-empty-ic"
    aria-hidden="true"></i><p>{#if prefs.kind !== "all"}조건에 맞는 사진·동영상이 없어요{:else}이 폴더에는 사진·동영상이 없어요{/if}</p></div>{/key}{/if}{#if showFiles &&
        cur != null &&
        d.items.length > 0}<div
  class={prefs.view === "list" ? "fx-files fx-listv" : "fx-files fx-gridv"}
  style={styleStr(gridSt("f"))}>{#each d.items as it, ix}{@render fileCell(it, ix, d.items)}{/each}</div>{/if}{#if showFiles &&
        d.next}<div {@attach attachRef(sentR)}
  class="fx-more"
  role="status">{#if more}더 불러오는 중…{/if}</div>{/if}{#if cur != null &&
        !d.canRead &&
        d.complete &&
        !list.length &&
        d.folder}<EmptyArt kind="folder" text="이 폴더에는 볼 수 있는 항목이 없어요" />{/if}{#if !busy &&
        d.complete &&
        empty}{#if cur == null}<EmptyArt kind="folder" text="볼 수 있는 폴더가 없어요" sub="사진이 색인되는 중일 수 있어요" />{:else if prefs.kind !== "all" && !showFiles}<EmptyArt kind="search" text="조건에 맞는 항목이 없어요" />{/if}{/if}{/if}{/snippet}
{#snippet tiles(list)}{#each sortTiles(list.filter((f) => !isHidden(f.id))) as it, ix}{@render folderTile(it, ix)}{/each}{/snippet}


{#snippet sheetEl()}{#if sheet === "sort"}<div
  class="fx-sheet"
  role="dialog"
  aria-label="보기 · 정렬"><div
    class="fx-sh-h"><b>보기 · 정렬</b><button
      type="button"
      class="fx-ib"
      aria-label="닫기"
      onclick={() => setSheet(null)}>{@render ico("x", 20)}</button></div><p
    class="fx-lab">보기 방식</p><div
    class="fx-seg"
    style="--n:2">{@render chip(prefs.view === "grid", "격자", () => setPrefs({ ...prefs, view: "grid" }))}{@render chip(prefs.view === "list", "목록", () => setPrefs({ ...prefs, view: "list" }))}</div><p
    class="fx-lab">종류</p><div
    class="fx-seg"
    style="--n:4">{@render chip(prefs.kind === "all", "전체", () =>
              setPrefs({ ...prefs, kind: "all" }))}{#each FX_KIND.slice(1) as [k, l]}{@render chip(prefs.kind === k, l, () => setPrefs({ ...prefs, kind: k }))}{/each}</div><p
    class="fx-lab">폴더 정렬</p><div
    class="fx-seg fx-g3">{#each FX_FSORT as [k, l]}{@render chip(prefs.fsort === k, l, () =>
                setPrefs({ ...prefs, fsort: k }))}{/each}</div><div
    class="fx-seg"
    style="--n:2">{@render chip(prefs.forder === "asc", "오름차순", () =>
              setPrefs({ ...prefs, forder: "asc" }))}{@render chip(prefs.forder === "desc", "내림차순", () =>
              setPrefs({ ...prefs, forder: "desc" }))}</div><p
    class="fx-lab">파일 정렬</p><div
    class="fx-seg fx-g3">{#each FX_SORT as [k, l]}{@render chip(prefs.sort === k, l, () => setPrefs({ ...prefs, sort: k }))}{/each}</div><div
    class="fx-seg"
    style="--n:2">{@render chip(prefs.order === "asc", "오름차순", () =>
              setPrefs({ ...prefs, order: "asc" }))}{@render chip(prefs.order === "desc", "내림차순", () =>
              setPrefs({ ...prefs, order: "desc" }))}</div>{#if prefs.sort === "taken"}<p
    class="fx-sub fx-quiet">촬영 시각이 없는 파일은 항상 맨 뒤에 나와요</p>{/if}<button
    type="button"
    class="fx-btn"
    onclick={() => setPrefs({ ...FX_PREFS, view: prefs.view })}>초기화</button></div>{:else if sheet === "info" && d && d.folder}{@const f = {
              ...d.folder,
              ...(statOf(d.folder.id) || {
                direct: { photos: 0, videos: 0, files: 0, size: 0 },
                total: { photos: 0, videos: 0, files: 0, size: 0 },
                child_folders: 0,
              }),
            }}<div
  class="fx-sheet"
  role="dialog"
  aria-label="폴더 정보"><div
    class="fx-sh-h"><b>{f.name}</b><button
      type="button"
      class="fx-ib"
      aria-label="닫기"
      onclick={() => setSheet(null)}>{@render ico("x", 20)}</button></div><dl
    class="fx-dl"><dt>위치</dt><dd>{text((d.crumbs || []).map((c) => c.name).join(" \u203A ") ||
                    f.name)}</dd><dt>이 폴더 바로 아래</dt><dd>{`${fxCount(f.direct)} \xB7 ${fxBytes(f.direct.size)}`}</dd><dt>하위 폴더 포함</dt><dd>{`${fxCount(f.total)} \xB7 ${fxBytes(f.total.size)}`}</dd><dt>바로 아래 폴더</dt><dd>{f.child_folders + "개"}</dd><dt>폴더 수정 시각</dt><dd>{#if f.modified_at}{fxDate(f.modified_at, tz)}{:else}알 수 없음{/if}</dd><dt>색인 상태</dt><dd>{#if f.scan === "dirty"}변경을 반영하는 중{:else}최신{/if}</dd><dt>통계 갱신</dt><dd>{#if d.statsAt}{new Intl.DateTimeFormat("ko-KR", {
                        timeZone: tz,
                        hour: "numeric",
                        minute: "2-digit",
                        month: "numeric",
                        day: "numeric",
                      }).format(new Date(d.statsAt))}{:else}알 수 없음{/if}</dd></dl><p
    class="fx-sub fx-quiet">폴더 수정 시각은 폴더 자체가 바뀐 시각이고, 사진의 촬영 시각과는 달라요. 통계는 볼 수 있는 폴더의 사진·동영상만 세고 잠시 저장해 둔 값이에요.</p></div>{/if}{/snippet}

{#snippet fxTools()}<button
          type="button"
          class={"fx-ib" + (filtered || prefs.fsort !== "name" || prefs.sort !== "name" ? " fx-act" : "")}
          aria-label={filtered || prefs.fsort !== "name" || prefs.sort !== "name" ? "정렬 및 필터 (바꾼 상태)" : "정렬 및 필터"}
          onclick={() => setSheet(sheet === "sort" ? null : "sort")}>{@render ico("sort", 20)}</button>{/snippet}
<div
  {@attach attachRef(rootR)}
  class={"fx-root fx-flat fx-cc" + cc2 + (!qOn ? " fx-hascr" : "") + (bar.hide ? " fx-bh" : "")}
  style={styleStr({ "--fx-top": top + "px" })}><header
    class={"fx-head" + (busy || !d ? " fx-pend" : "")}><div
      class="fx-bar">{#if cur != null && !qOn}<button
        type="button"
        class="fx-ib"
        aria-label="상위 폴더"
        onclick={goUp}>{@render ico("up", 22)}</button>{/if}</div><i
      class="mx-bar"
      aria-hidden="true"></i></header><div
    {@attach attachRef(bodyR)}
    class="fx-body"
    data-fx-body="1"
    onscroll={() => {
          if (!qOn) saveScroll();
        }}>{@render body()}<div
      class="fx-pad"></div></div><GxScrub scRef={bodyR} {labelAt} />{#if sheet}<div
    class="fx-scrim"
    onclick={() => setSheet(null)}></div>{/if}{@render sheetEl()}{#if viewer && viewer.items[viewer.index]}<C_jp items={viewer.items} index={viewer.index} timeZone={tz} onIndexChange={(i) => setViewer((v) => (v ? { ...v, index: i } : v))} onClose={() => setViewer(null)} />{/if}</div>

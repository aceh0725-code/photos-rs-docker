<script>
  import EmptyArt from "../ui/EmptyArt.svelte";
  import { sh } from "../lib/core/shared.js";
  import Icon from "../ui/Icon.svelte";
  import { untrack } from "svelte";
  import { pillSet, bar } from "../lib/bar.svelte.js";
  import { styleStr, noFalse, attachRef } from "../lib/dom.js";
  import { fxPrefsLoad, fxPrefsSave, fxAutoG, fxAutoC } from "../lib/core/folders.js";
  import { axMem, axApi, axPersist, axReg, axUnreg, axErr, axScrubLabel } from "../lib/core/albums.js";
  import { closeOnBack, watch, _init, pinchColumns } from "../lib/hooks.svelte.js";
  import { snack } from "../lib/snack.js";
  import GxIp from "../ui/Thumb.svelte";
  import jp from "../viewer/Viewer.svelte";
  import GxScrub from "../ui/GxScrub.svelte";
  import AxAddPhotos from "../albums/AxAddPhotos.svelte";
  import AxMembers from "./AxMembers.svelte";
  import AxScopes from "./AxScopes.svelte";
  import AxSheet from "../albums/AxSheet.svelte";
  import { groupKey, groupLabel } from "../lib/core/media.js";
  import { viewerReturn } from "../lib/viewer-return.js";
let { id, tz, toast, top, onBack } = $props();
// 0.87.3 (앱과 같게): 위 막대는 "← 앨범 이름" + 사진 추가 · ⋮. 아래 탭바는 숨긴다(bar.title)
$effect(() => pillSet(alTools));
$effect(() => {
  bar.title = d ? d.name : "앨범";
  bar.back = onBack;
  return () => { bar.title = null; bar.back = null; };
});
// 선택 모드는 공통 모듈(long-press.js)이 맡는다. 앨범에서만 필요한 "앨범에서 빼기"를 ⋮ 메뉴에 끼워 넣는다
$effect(() => {
  if (!canEdit) return;
  sh.gxSelExtra = () => [{ label: "앨범에서 빼기", icon: "minus", f: (ids, clear) => removeSel(ids, clear) }, { label: "앨범 커버", icon: "album", f: (ids, clear) => setCover(ids, clear) }];
  return () => { if (sh.gxSelExtra) sh.gxSelExtra = null; };
});
const pre = $derived(axMem.det.get(id));
let d = $state.raw(pre ? pre.d : null);
const setD = (v) => { d = typeof v === "function" ? v(d) : v; };
let items = $state.raw(pre ? (axReg(pre.items, id), pre.items) : []);
const setItems = (v) => { items = typeof v === "function" ? v(items) : v; };
let next = $state.raw(pre ? pre.next : void 0);
const setNext = (v) => { next = typeof v === "function" ? v(next) : v; };
let total = $state.raw(pre ? pre.total : null);
const setTotal = (v) => { total = typeof v === "function" ? v(total) : v; };
let complete = $state.raw(true);
const setComplete = (v) => { complete = typeof v === "function" ? v(complete) : v; };
let err = $state.raw(null);
const setErr = (v) => { err = typeof v === "function" ? v(err) : v; };
let viewer = $state.raw(null);
const setViewer = (v) => { viewer = typeof v === "function" ? v(viewer) : v; };
let sheet = $state.raw(null);
const setSheet = (v) => { sheet = typeof v === "function" ? v(sheet) : v; };
let busy = $state.raw(false);
const setBusy = (v) => { busy = typeof v === "function" ? v(busy) : v; };
let log = $state.raw(null);
const setLog = (v) => { log = typeof v === "function" ? v(log) : v; };
let name = $state.raw("");
const setName = (v) => { name = typeof v === "function" ? v(name) : v; };
const itemsR = { current: [] };
const sentR = { current: null };
const bodyR = { current: null };
const loading = { current: false };
const retry = { current: 0 };
let prefs = $state.raw(_init(fxPrefsLoad));
const setPrefsS = (v) => { prefs = typeof v === "function" ? v(prefs) : v; };
let live = $state.raw(null);
const setLive = (v) => { live = typeof v === "function" ? v(live) : v; };
let width = $state.raw(0);
const setWidth = (v) => { width = typeof v === "function" ? v(width) : v; };
const setPrefs = (p) => {
    fxPrefsSave(p);
    setPrefsS(p);
  };
const pzR = { current: {} };
const anchR = { current: null };
watch(() => [], () => {
    const el = bodyR.current;
    if (!el) return;
    const ro2 = new ResizeObserver(() => setWidth(el.clientWidth));
    ro2.observe(el);
    setWidth(el.clientWidth);
    return () => ro2.disconnect();
  });
const W0 = $derived(width || 360);
const gcols = $derived(prefs.fg || fxAutoG(W0));
const cols = $derived(live
    ? Math.max(
        3,
        Math.min(
          7,
          Math.ceil((live.W + live.gap) / (live.w + live.gap) - 1e-4),
        ),
      )
    : gcols);
const cellPx = $derived(live ? live.w : Math.floor((W0 - (cols - 1) * 2) / cols));
const tsz = $derived(cellPx * Math.min(2, window.devicePixelRatio || 1) > 520
        ? 1080
        : cellPx * Math.min(2, window.devicePixelRatio || 1) > 200
          ? 480
          : 160);
pinchColumns(bodyR, pzR, setLive, anchR, () => (live), () => (prefs));
closeOnBack(() => (viewer != null), () => (() => setViewer(null))());
closeOnBack(() => sheet === "menu", () => setSheet(null));
const shared2 = $derived(!!(d && d.participants && d.participants.length > 1));
// 계정 이름에서 정한 뱃지 색 (같은 사람은 늘 같은 색)
const axHue = (a) => {
  let h = 0;
  for (const c of String(a)) h = (h * 31 + c.charCodeAt(0)) % 360;
  return `hsl(${h} 55% 45%)`;
};
const canEdit = $derived(d && (d.role === "owner" || d.role === "editor"));
const loadMeta = () =>
    axApi(`/api/albums/${id}`)
      .then((r) => {
        setD(r);
        const c = axMem.det.get(id);
        c && (c.d = r);
      })
      .catch((e) => setErr(axErr(e)));
function loadItems(first) {
    if (loading.current) return;
    loading.current = true;
    const cur = first ? null : next;
    axApi(
      `/api/albums/${id}/items?limit=120` +
        (cur ? "&cursor=" + encodeURIComponent(cur) : ""),
    )
      .then((r) => {
        axReg(r.items, id);
        setItems((l) => (first ? r.items : l.concat(r.items)));
        setNext(r.next_cursor);
        setComplete(r.complete);
        if (r.total != null) setTotal(r.total);
        if (first && r.complete) {
          const c = axMem.det.get(id);
          axMem.det.set(id, {
            d: c ? c.d : null,
            items: r.items,
            next: r.next_cursor,
            total: r.total,
            at: Date.now(),
          });
          axPersist();
        }
        if (!r.complete && retry.current < 6) {
          retry.current++;
          setTimeout(() => {
            loading.current = false;
            loadItems(true);
          }, 1500);
          return;
        }
        loading.current = false;
      })
      .catch((e) => {
        loading.current = false;
        setErr(axErr(e));
      });
  }
watch(() => [id], () => {
    loadMeta();
    loadItems(true);
    return () => axUnreg(itemsR.current);
  });
watch(() => [next, items.length], () => {
    const el = sentR.current,
      root = bodyR.current;
    if (!el || !root || !next) return;
    const io2 = new IntersectionObserver(
      (es) => {
        if (es.some((x) => x.isIntersecting)) loadItems(false);
      },
      { root, rootMargin: "800px 0px" },
    );
    io2.observe(el);
    return () => io2.disconnect();
  });
const refresh = () => {
    axUnreg(itemsR.current);
    retry.current = 0;
    loading.current = false;
    setItems([]);
    setNext(void 0);
    loadMeta();
    loadItems(true);
  };
const run = (p, okMsg, after) => {
    setBusy(true);
    p.then(() => {
      okMsg && toast(okMsg);
      after ? after() : refresh();
    })
      .catch((e) => toast(axErr(e)))
      .finally(() => setBusy(false));
  };
const setCover = (ids, clear) => {
    if (!ids || ids.length !== 1) return toast("대표로 쓸 사진 한 장만 골라 주세요");
    axApi(`/api/albums/${id}/cover`, "PUT", { asset_id: ids[0] })
      .then(() => {
        toast("앨범 커버를 바꿨어요");
        clear && clear();
        axMem.list = null;
        refresh();
      })
      .catch((e) => toast(axErr(e)));
  };

const removeSel = (ids, clear) => {
    if (!ids || !ids.length) return;
    // 0.88.9 (앱과 같게): 늘 한 번 확인한다 (원본은 그대로이고 다시 담을 수 있다)
    sh.GxFt.sure("앨범에서 빼기", `${ids.length.toLocaleString("ko-KR")}장을 이 앨범에서 빼요. 사진 파일은 지우지 않아요.`, "빼기", () => removeNow(ids, clear));
  };
const removeNow = (ids, clear) => {
    setBusy(true);
    axApi(`/api/albums/${id}/items/remove`, "POST", { asset_ids: ids })
      .then(() => {
        snack(`${ids.length.toLocaleString("ko-KR")}장을 앨범에서 뺐어요`, {
          onAction: () => axApi(`/api/albums/${id}/items`, "POST", { asset_ids: ids }).then(() => refresh()),
          doneMsg: "다시 담았어요",
        });
        clear && clear();
        refresh();
      })
      .catch((e) => toast(axErr(e)))
      .finally(() => setBusy(false));
  };
watch(() => [canEdit, items.length], () => {
    if (canEdit && items.length && !axMem.hint) {
      axMem.hint = true;
      toast(
        "사진을 길게 누르면 골라서 앨범에서 뺄 수 있어요",
      );
    }
  });

function openViewer(ix, e) {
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
    setViewer({ index: ix });
  }
watch(() => [], () => viewerReturn(() => bodyR.current, (ix) => {
    const it = itemsR.current[ix],
      e = it && bodyR.current && bodyR.current.querySelector(`[data-gxid="${it.id}"]`);
    e && e.scrollIntoView({ block: "nearest" });
  }));



// 0.87.3 (앱과 같게): 찍은 날짜별로 묶어 머리글(날짜 + ○)을 단다. ix 는 items 안의 자리
const groups = $derived.by(() => {
  const out = [];
  items.forEach((it, ix) => {
    const k = it.taken_at ? groupKey(it.taken_at, tz, "day") : "";
    let g = out[out.length - 1];
    if (!g || g.k !== k) out.push((g = { k, label: k ? groupLabel(k, "day") : "날짜 없음", cells: [] }));
    g.cells.push([it, ix]);
  });
  return out;
});
// 앱(Masonry.kt)·타임라인과 같은 가변 블록: 날짜 묶음마다 몇몇 사진을 2x2·2x3·3x2·3x3 큰 칸으로. 핀치 중에는 고른 칸
const place = $derived.by(() => {
  const m = new Map(), GE = sh.GxGE;
  if (live || !GE || !GE.generateLayout) return m;
  try {
    const cfg = GE.zoomLevelConfig(cols, cols, { width: W0, gap: 2, dpr: 1 });
    for (const g of groups) {
      const ph = GE.toPhotoEntities(g.cells.map((c) => c[0]), 0).photos;
      if (ph.length !== g.cells.length) continue;
      GE.generateLayout(ph, cfg, { width: W0 }).blocks.forEach((b) => {
        b.rowSpan * b.columnSpan > 1 && m.set(String(b.photoId), `${b.row + 1} / ${b.column + 1} / span ${b.rowSpan} / span ${b.columnSpan}`);
        m.has(String(b.photoId)) || m.set(String(b.photoId), `${b.row + 1} / ${b.column + 1}`);
      });
    }
  } catch (e) {
    console.warn("album grid", e);
    m.clear();
  }
  return m;
});

$effect.pre(() => {
  pzR.current = { prefs, setPrefs, gcols, ccols: prefs.fc || fxAutoC(W0) };
});

$effect.pre(() => {
  itemsR.current = items;
});
const C_jp = jp;
</script>
{#snippet cell(it, ix)}{@const click = (e) => {
      openViewer(ix, e);
    }}{#key it.id}<button
  type="button"
  class="fx-cell ax-cell"
  class:ax-big={place.get(String(it.id))?.includes("span")}
  style:grid-area={place.get(String(it.id))}
  data-gxid={it.id}
  aria-label={`${it.type === "video" ? "동영상" : "사진"} ${ix + 1}`}
  onclick={click}><GxIp item={it} size={place.get(String(it.id))?.includes("span") ? 480 : tsz} compact={cellPx < 56} />{#if shared2 && it.owner}<i
    class="ax-ob"
    style={`background:${axHue(it.owner)}`}
    title={it.owner}
    aria-hidden="true">{[...it.owner][0].toUpperCase()}</i>{/if}</button>{/key}{/snippet}
{#snippet body()}{#if err && !d}<div
  class="fx-state"
  role="alert"><p>{err}</p><button
    type="button"
    class="fx-btn"
    onclick={() => {
            setErr(null);
            retry.current = 0;
            loading.current = false;
            loadMeta();
            loadItems(true);
          }}>다시 시도</button><button
    type="button"
    class="fx-btn"
    onclick={onBack}>앨범 목록으로</button></div>{:else if next === void 0 && !items.length}<div
  class="fx-skel"
  aria-busy="true">{#each Array.from({ length: 9 }) as _, i (i)}<i></i>{/each}</div>{:else}{#if !complete}<p
  class="fx-msg fx-note"
  role="status">폴더 권한을 확인하는 중이에요. 곧 채워져요</p>{/if}{#if items.length > 0}{#each groups as g (g.k)}<div class="gx-sec ax-sec" data-k={g.k} data-ids={g.cells.map((c) => c[0].id).join(",")}><span class="gx-sec-t">{g.label}</span><button type="button" class="gx-sec-c" aria-label="이 날짜 사진 모두 선택"></button></div><div
  class="fx-files fx-gridv"
  style={styleStr(live
                    ? {
                        gridTemplateColumns: `repeat(${cols}, ${live.w}px)`,
                        width: cols * live.w + (cols - 1) * live.gap,
                      }
                    : { "--fx-cols": gcols, gridAutoRows: place.size ? `${cellPx}px` : undefined })}>{#each g.cells as [it, ix] (it.id)}{@render cell(it, ix)}{/each}</div>{/each}{:else if complete}<div class="ax-empty"><EmptyArt kind="photo" text={canEdit ? "이 앨범에 담긴 사진이 없어요" : "볼 수 있는 사진이 없어요"} sub={canEdit ? "" : "폴더 권한이 없는 사진은 보이지 않아요"} />{#if canEdit}<button type="button" class="ax-btn ax-pri" onclick={() => setSheet("addph")}>사진 추가</button>{/if}</div>{/if}{#if next}<div {@attach attachRef(sentR)}
  class="fx-more"
  role="status"></div>{/if}{/if}{/snippet}


{#snippet sheetEl()}{#if sheet === "menu"}<button type="button" class="pt-ddx" aria-label="닫기" onclick={() => setSheet(null)}></button><div
  class="pt-dd ax-dd" role="menu"><button
    type="button"
    role="menuitem"
    onclick={() => {
                const on = !(d && d.pinned);
                setSheet(null);
                axApi(`/api/albums/${id}/pin`, "PUT", { pinned: on })
                  .then(() => {
                    setD({ ...d, pinned: on });
                    axMem.list = null;
                    toast(on ? "앨범 목록 위에 고정했어요" : "고정을 풀었어요");
                  })
                  .catch((e) => toast(axErr(e)));
              }}>{d && d.pinned ? "고정 해제" : "목록 위에 고정"}</button>{#if d && d.role === "owner"}<button
    type="button"
    role="menuitem"
    onclick={() => {
                setSheet(null);
                sh.GxFt &&
                  sh.GxFt.linkAlbum &&
                  sh.GxFt.linkAlbum(id, d.name);
              }}>링크 공유</button>{/if}{#if canEdit}<button
    type="button"
    role="menuitem"
    onclick={() => {
                setName(d.name);
                setSheet("rename");
              }}>이름 바꾸기</button><button
    type="button"
    role="menuitem"
    onclick={() => {
                setSheet(null);
                axApi(`/api/albums/${id}/cover`, "PUT", { asset_id: null })
                  .then(() => {
                    setD({ ...d, cover: null });
                    axMem.list = null;
                    toast("커버를 자동으로 되돌렸어요");
                    refresh();
                  })
                  .catch((e) => toast(axErr(e)));
              }}>커버 자동으로</button><button
    type="button"
    role="menuitem"
    onclick={() => setSheet("members")}>멤버와 공유</button><button
    type="button"
    role="menuitem"
    onclick={() => setSheet("scopes")}>폴더 조건 (자동으로 채우기)</button>{/if}{#if d && d.role === "owner"}<button
    type="button"
    role="menuitem"
    onclick={() => {
                axApi(`/api/albums/${id}/audit`)
                  .then((r) => {
                    setLog(r.log);
                    setSheet("audit");
                  })
                  .catch((e) => toast(axErr(e)));
              }}>활동 기록</button>{/if}<button
    type="button"
    role="menuitem"
    onclick={() => {
                setSheet(null);
                toast("개발 중입니다");
              }}>슬라이드쇼</button>{#if d &&
          d.role !== "owner"}<button
    type="button"
    role="menuitem"
    onclick={() => {
                setSheet(null);
                if (confirm(`'${d.name}' 앨범에서 나가요.`))
                  run(
                    axApi(`/api/albums/${id}/members/me`, "DELETE"),
                    "앨범에서 나왔어요",
                    onBack,
                  );
              }}>앨범에서 나가기</button>{/if}{#if d &&
          d.role === "owner"}<button
    type="button"
    role="menuitem"
    onclick={() => {
                setSheet(null);
                if (confirm(`'${d.name}' 앨범을 삭제해요. 사진 파일은 지우지 않아요.`))
                  run(
                    axApi(`/api/albums/${id}`, "DELETE"),
                    "앨범을 삭제했어요",
                    onBack,
                  );
              }}>앨범 삭제</button>{/if}</div>{:else if sheet === "addph"}<AxAddPhotos aid={id} name={d ? d.name : ""} have={new Set(itemsR.current.map((x) => x.id))} {toast} onClose={() => setSheet(null)} onUndo={() => refresh()} onDone={() => {
        setSheet(null);
        refresh();
      }} />{:else if sheet === "rename"}<AxSheet title="이름 바꾸기" form={true} onClose={() => setSheet(null)}  ><input
  class="ax-in"
  value={name}
  maxlength="80"
  oninput={(e) => setName(e.target.value)}
  aria-label="앨범 이름" /><div
  class="ax-btns"><button
    type="button"
    class="ax-btn ax-pri"
    disabled={noFalse(busy || !name.trim())}
    onclick={() =>
              run(
                axApi(`/api/albums/${id}`, "PATCH", { name: name.trim() }),
                "이름을 바꿨어요",
                () => {
                  setSheet(null);
                  loadMeta();
                },
              )}>저장</button></div></AxSheet>{:else if sheet === "members" && d}<AxMembers {id} {d} {toast} onClose={() => setSheet(null)} reload={loadMeta} />{:else if sheet === "scopes" && d}<AxScopes {id} {d} {toast} onClose={() => setSheet(null)} reload={(all) => (all ? refresh() : loadMeta())} />{:else if sheet === "audit" && log}<AxSheet title="활동 기록" grab={true} onClose={() => setSheet(null)}  >{#if log.length}{#each log as l (l.id)}<div
  class="ax-lg"><span>{`${l.actor || "-"} · ${l.text || l.action}`}</span><small>{String(l.at || "").slice(0, 10)}</small></div>{/each}{:else}<p
    class="ax-note">기록이 없어요</p>{/if}</AxSheet>{/if}{/snippet}
{#snippet alTools()}{#if canEdit}<button
          type="button"
          class="gx-iconbtn"
          aria-label="사진 추가"
          title="사진 추가"
          onclick={() => setSheet("addph")}><Icon d="M21 12.5V19a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h6.5M3 17l5-5 4 4 3-3 6 6M18 2v6M15 5h6" size={22} /></button>{/if}<button
          type="button"
          class="gx-iconbtn"
          aria-label="더보기"
          title="더보기"
          onclick={() => setSheet("menu")}><Icon d="M12 5h.01M12 12h.01M12 19h.01" size={22} w={2.6} /></button>{/snippet}
<div
  class="fx-root ax-root ax-flat ax-pt"
  style={styleStr({ "--fx-top": top + "px" })}><div
    {@attach attachRef(bodyR)}
    class="fx-body"
    data-fx-body="1">{@render body()}<div
      class="fx-pad"></div></div><GxScrub scRef={bodyR} labelAt={axScrubLabel(bodyR, itemsR, tz)} /></div>{@render sheetEl()}{#if viewer && items[viewer.index]}<C_jp {items} index={viewer.index} timeZone={tz} onIndexChange={(i) => setViewer((v) => (v ? { ...v, index: i } : v))} onClose={() => setViewer(null)} />{/if}

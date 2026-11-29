<script>
  import EmptyArt from "../ui/EmptyArt.svelte";
  import { noted } from "../lib/core/safe.js";
  import { sh } from "../lib/core/shared.js";
  import Icon from "../ui/Icon.svelte";
  import { untrack } from "svelte";
  import { pillSet, bar } from "../lib/bar.svelte.js";
  import { text, styleStr, noFalse, attachRef } from "../lib/dom.js";
  import { fxPrefsLoad, fxPrefsSave, fxBytes, fxDate, fxAutoG, fxAutoC } from "../lib/core/folders.js";
  import { axMem, AX_ROLE, axApi, axPersist, axReg, axUnreg, axN, axErr, axScrubLabel } from "../lib/core/albums.js";
  import { closeOnBack, watch, _init, pinchColumns } from "../lib/hooks.svelte.js";
  import { snack } from "../lib/snack.js";
  import GxIp from "../ui/Thumb.svelte";
  import jp from "../viewer/Viewer.svelte";
  import GxScrub from "../ui/GxScrub.svelte";
  import AxAddPhotos from "../albums/AxAddPhotos.svelte";
  import AxScopeWizard from "../albums/AxScopeWizard.svelte";
  import AxSheet from "../albums/AxSheet.svelte";
  import HeroBlock from "../ui/HeroBlock.svelte";
  import { viewerReturn } from "../lib/viewer-return.js";
let { id, tz, toast, top, onBack } = $props();
// 0.57.2 (사용자 요청): 앨범 안의 제목 줄을 없앴다. 보기 방식·활동 기록·메뉴는 오른쪽 위 알약에, 뒤로 단추는 사진 헤더 왼쪽 위에
$effect(() => pillSet(alTools));
// 선택 모드는 공통 모듈(long-press.js)이 맡는다. 앨범에서만 필요한 "앨범에서 빼기"를 ⋮ 메뉴에 끼워 넣는다
$effect(() => {
  if (!canEdit) return;
  sh.gxSelExtra = () => [{ label: "앨범 커버로 설정", icon: "album", f: (ids, clear) => setCover(ids, clear) }, { label: "앨범에서 빼기", icon: "minus", danger: true, f: (ids, clear) => removeSel(ids, clear) }];
  return () => { if (sh.gxSelExtra) sh.gxSelExtra = null; };
});
const heroFrom = { current: null };
if (heroFrom.current == null) {
    const x = sh.axFrom;
    heroFrom.current = x && String(x.id) === String(id) ? x : false;
    sh.axFrom = null;
  }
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
let acct = $state.raw("");
const setAcct = (v) => { acct = typeof v === "function" ? v(acct) : v; };
let rl = $state.raw("viewer");
const setRl = (v) => { rl = typeof v === "function" ? v(rl) : v; };
let pvw = $state.raw(null);
const setPvw = (v) => { pvw = typeof v === "function" ? v(pvw) : v; };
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
let lk = $state.raw(null);
const setLk = (v) => { lk = typeof v === "function" ? v(lk) : v; };
let cand = $state.raw(null);
const setCand = (v) => { cand = typeof v === "function" ? v(cand) : v; };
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
const shared2 = $derived(!!(d && d.participants && d.participants.length > 1));
// 목록형의 촬영 시각: 2025.9.3 오후 2:05
const axWhen = (t, tz) => {
  try {
    return new Date(t).toLocaleString("ko-KR", { timeZone: tz || undefined, year: "numeric", month: "numeric", day: "numeric", hour: "numeric", minute: "2-digit" }).replace(/\.\s/g, ".").replace(/\.\s?(오[전후])/, ". $1");
  } catch {
    return String(t);
  }
};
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
    // 한 번에 여러 장이 빠지니 한 번 확인한다 (원본은 그대로이고 다시 담을 수 있다)
    if (ids.length > 1 && !confirm(`앨범에서 ${ids.length.toLocaleString("ko-KR")}장을 뺄까요? 원본 파일은 그대로예요.`)) return;
    setBusy(true);
    axApi(`/api/albums/${id}/items/remove`, "POST", { asset_ids: ids })
      .then(() => {
        snack(`앨범에서 ${ids.length}개를 뺐어요 · 원본은 그대로`, {
          onAction: () => axApi(`/api/albums/${id}/items`, "POST", { asset_ids: ids }).then(() => refresh()),
          doneMsg: "다시 담았어요",
        });
        clear && clear();
        refresh();
      })
      .catch((e) => toast(axErr(e)))
      .finally(() => setBusy(false));
  };
watch(() => [
    sheet,
    d && d.members && d.members.length,
    d && d.invitations && d.invitations.length,
  ], () => {
    if (sheet === "members" && d && (d.role === "owner" || d.role === "editor"))
      axApi(`/api/albums/${id}/members/candidates`)
        .then((r) => setCand(r.accounts))
        .catch(() => setCand([]));
  });
watch(() => [acct, sheet], () => {
    setLk(null);
    const a = acct.trim().toLowerCase();
    if (sheet !== "members" || !a || !/^[a-z0-9._@-]{1,64}$/.test(a)) return;
    const t = setTimeout(
      () =>
        axApi(
          `/api/albums/${id}/members/lookup?account=${encodeURIComponent(a)}`,
        )
          .then((r) => setLk({ a, s: r.state }))
          .catch((e) => noted("멤버 계정 조회", e)),
      400,
    );
    return () => clearTimeout(t);
  });
watch(() => [canEdit, items.length], () => {
    if (canEdit && items.length && !axMem.hint) {
      axMem.hint = true;
      toast(
        "사진을 길게 누르면 골라서 앨범에서 뺄 수 있어요",
      );
    }
  });
const lkMsg = $derived(lk && lk.a === acct.trim().toLowerCase()
      ? {
          known:
            "이 갤러리에 로그인한 적 있는 계정이에요",
          unknown:
            "아직 이 갤러리에 로그인한 적 없는 계정이라 추가할 수 없어요. 그 사람이 한 번 로그인한 뒤에 추가해 주세요",
          member:
            "이미 이 앨범의 멤버예요",
          pending:
            "이미 추가해 두었어요 (처음 로그인하면 들어와요)",
          self: "내 계정이에요",
        }[lk.s]
      : null);
const openPreview = (sid) =>
    axApi(`/api/albums/${id}/scopes/${sid}/preview`)
      .then((p) => setPvw(p))
      .catch((e) => toast(axErr(e)));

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


const scopeText = (s) =>
    `${s.include_subfolders ? "하위 포함 \xB7 " : ""}${s.media_types.map((t) => (t === "image" ? "사진" : "동영상")).join("\xB7")}${s.date_from || s.date_to ? " \xB7 기간 제한" : ""}${s.allow_motion ? " \xB7 모션 허용" : ""}${s.share_gps ? " \xB7 위치 공유" : ""}${s.camera ? " \xB7 카메라 " + s.camera : ""}${s.tag ? " \xB7 #" + s.tag : ""}`;


const lc2 = $derived(axMem.list &&
      (axMem.list.albums || []).find((a) => String(a.id) === String(id)));

// 사진을 모두 뺀 앨범은 (목록에 남은 옛 대표 사진이 아니라) 대표 사진 없음으로 본다
const cov = $derived(complete && !next && items.length === 0 ? null : (d && d.cover) || (lc2 && lc2.cover) || items[0] || null);

$effect.pre(() => {
  pzR.current = { prefs, setPrefs, gcols, ccols: prefs.fc || fxAutoC(W0) };
});

$effect.pre(() => {
  itemsR.current = items;
});
const C_jp = jp;
</script>
{#snippet cell(it, ix)}{@const list = prefs.view === "list"}{@const click = (e) => {
      openViewer(ix, e);
    }}{#if list}{#key it.id}<button
  type="button"
  class="fx-fr"
  data-gxid={it.id}
  aria-label={it.name ||
              `${it.type === "video" ? "동영상" : "사진"} ${ix + 1}`}
  onclick={click}><span
    class="fx-th"><GxIp item={it} size={160} compact={true} /></span><span
    class="fx-meta"><b
      class="fx-name">{text(it.name ||
                (it.type === "video" ? "동영상" : "사진"))}</b><span
      class="fx-sub">{[
                it.taken_at ? axWhen(it.taken_at, tz) : null,
                it.size ? fxBytes(it.size) : null,
                shared2 && it.owner ? it.owner : null,
              ]
                .filter(Boolean)
                .join(" \u2022 ")}</span></span></button>{/key}{:else}{#key it.id}<button
  type="button"
  class="fx-cell ax-cell"
  data-gxid={it.id}
  aria-label={`${it.type === "video" ? "동영상" : "사진"} ${ix + 1}`}
  onclick={click}><GxIp item={it} size={tsz} compact={cellPx < 56} />{#if shared2 && it.owner}<i
    class="ax-ob"
    style={`background:${axHue(it.owner)}`}
    title={it.owner}
    aria-hidden="true">{[...it.owner][0].toUpperCase()}</i>{/if}</button>{/key}{/if}{/snippet}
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
  role="status">폴더 권한을 확인하는 중이에요. 곧 채워져요</p>{/if}{#if items.length > 0}<div
  class={"fx-files " + (prefs.view === "list" ? "fx-listv" : "fx-gridv")}
  style={styleStr(prefs.view === "list"
                  ? void 0
                  : live
                    ? {
                        gridTemplateColumns: `repeat(${cols}, ${live.w}px)`,
                        width: cols * live.w + (cols - 1) * live.gap,
                      }
                    : { "--fx-cols": gcols })}>{#each items as it, ix}{@render cell(it, ix)}{/each}</div>{:else if complete}<div class="ax-empty"><EmptyArt kind="photo" text={canEdit ? "이 앨범에 담긴 사진이 없어요" : "볼 수 있는 사진이 없어요"} sub={canEdit ? "" : "폴더 권한이 없는 사진은 보이지 않아요"} />{#if canEdit}<button type="button" class="ax-btn ax-pri" onclick={() => setSheet("addph")}>사진 추가</button>{/if}</div>{/if}{#if next}<div {@attach attachRef(sentR)}
  class="fx-more"
  role="status"></div>{/if}{/if}{/snippet}


{#snippet sheetEl()}{#if sheet === "menu"}<AxSheet title={d ? d.name : "앨범"} onClose={() => setSheet(null)}  ><div
  class="ax-list">{#if canEdit}<button
    type="button"
    class="ax-row"
    onclick={() => setSheet("addph")}><Icon k="plus" size={20} /><span
      class="ax-grow">사진 추가</span></button>{/if}<button
    type="button"
    class="ax-row"
    onclick={() => {
                setPrefs({ ...prefs, view: prefs.view === "list" ? "grid" : "list" });
                setSheet(null);
              }}><Icon k={prefs.view === "list" ? "grid" : "list"} size={20} /><span
      class="ax-grow">{prefs.view === "list" ? "격자로 보기" : "목록으로 보기"}</span></button><button
    type="button"
    class="ax-row"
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
              }}><Icon k="album" size={20} /><span
      class="ax-grow">{d && d.pinned ? "고정 해제" : "목록 위에 고정"}</span></button>{#if canEdit && d && d.cover}<button
    type="button"
    class="ax-row"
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
              }}><Icon k="album" size={20} /><span
      class="ax-grow">커버 자동으로</span></button>{/if}{#if canEdit}<button
    type="button"
    class="ax-row"
    onclick={() => {
                setName(d.name);
                setSheet("rename");
              }}><span
      class="ax-grow">이름 바꾸기</span></button>{/if}<button
    type="button"
    class="ax-row"
    onclick={() => setSheet("members")}><Icon k="users" size={20} /><span
      class="ax-grow">{#if d && d.role === "viewer"}공유 정보{:else}멤버와 공유{/if}</span><small>{#if d}{AX_ROLE[d.role]}{/if}</small></button>{#if d && d.role === "owner"}<button
    type="button"
    class="ax-row"
    onclick={() => {
                axApi(`/api/albums/${id}/audit`)
                  .then((r) => {
                    setLog(r.log);
                    setSheet("audit");
                  })
                  .catch((e) => toast(axErr(e)));
              }}><Icon d="M18 8a6 6 0 0 0-12 0c0 7-3 9-3 9h18s-3-2-3-9M13.7 21a2 2 0 0 1-3.4 0" size={20} /><span
      class="ax-grow">활동 기록</span></button>{/if}{#if d &&
          d.role === "owner"}<button
    type="button"
    class="ax-row"
    onclick={() => {
                setSheet(null);
                sh.GxFt &&
                  sh.GxFt.linkAlbum &&
                  sh.GxFt.linkAlbum(id, d.name);
              }}><Icon k="link" size={20} /><span
      class="ax-grow">링크 공유</span></button>{/if}{#if canEdit}<button
    type="button"
    class="ax-row"
    onclick={() => setSheet("scopes")}><Icon k="folder" size={20} /><span
      class="ax-grow">폴더 조건 (자동으로 채우기)</span></button>{/if}{#if d &&
          d.role !== "owner"}<button
    type="button"
    class="ax-row ax-danger"
    onclick={() => {
                if (
                  confirm(
                    "이 앨범에서 나갈까요? 더는 볼 수 없어요.",
                  )
                )
                  run(
                    axApi(`/api/albums/${id}/members/me`, "DELETE"),
                    "앨범에서 나왔어요",
                    onBack,
                  );
              }}><span
      class="ax-grow">앨범에서 나가기</span></button>{/if}{#if d &&
          d.role === "owner"}<button
    type="button"
    class="ax-row ax-danger"
    onclick={() => {
                if (
                  confirm(
                    "앨범을 삭제할까요? 사진과 동영상 파일은 지워지지 않아요.",
                  )
                )
                  run(
                    axApi(`/api/albums/${id}`, "DELETE"),
                    "앨범을 삭제했어요",
                    onBack,
                  );
              }}><span
      class="ax-grow">앨범 삭제 (파일은 그대로)</span></button>{/if}</div></AxSheet>{:else if sheet === "addph"}<AxAddPhotos aid={id} name={d ? d.name : ""} have={new Set(itemsR.current.map((x) => x.id))} {toast} onClose={() => setSheet(null)} onUndo={() => refresh()} onDone={() => {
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
              )}>저장</button></div></AxSheet>{:else if sheet === "members" && d}<AxSheet title="멤버와 공유" form={true} onClose={() => setSheet(null)}  ><p
  class="ax-note">멤버는 앨범에 들어 있는 사진 중 자신이 폴더 권한으로 볼 수 있는 것만 봐요. 권한이 없는 사진은 보이지 않아요.</p><div
  class="ax-list">{#each d.members || [
            { account: d.owner, role: "owner", user_id: 0 },
            { account: "나", role: d.role, user_id: -1 },
          ] as m (m.user_id + m.account)}<div
    class="ax-row ax-static"><span
      class="ax-grow">{m.account}</span><small>{AX_ROLE[m.role]}</small>{#if d.role === "owner" &&
              m.role !== "owner"}<button
      type="button"
      class="ax-mini"
      disabled={noFalse(busy)}
      onclick={() =>
                    run(
                      axApi(`/api/albums/${id}/members/${m.user_id}`, "PATCH", {
                        role: m.role === "editor" ? "viewer" : "editor",
                      }),
                      null,
                      loadMeta,
                    )}>{#if m.role === "editor"}보기만으로{:else}편집 허용{/if}</button>{/if}{#if d.role === "owner" &&
              m.role !== "owner"}<button
      type="button"
      class="ax-mini ax-danger"
      disabled={noFalse(busy)}
      onclick={() =>
                    run(
                      axApi(`/api/albums/${id}/members/${m.user_id}`, "DELETE"),
                      "내보냈어요. 바로 볼 수 없어요",
                      loadMeta,
                    )}>내보내기</button>{/if}</div>{/each}</div>{#if (d.invitations || []).length > 0}<p
  class="ax-lab">추가 대기 (처음 로그인하면 자동으로 들어와요)</p>{/if}{#each d.invitations || [] as i ("i" + i.id)}<div
  class="ax-row ax-static"><span
    class="ax-grow">{i.account}</span><small>{AX_ROLE[i.role]}</small>{#if d.role === "owner"}<button
    type="button"
    class="ax-mini"
    onclick={() =>
                  run(
                    axApi(`/api/albums/${id}/invitations/${i.id}`, "DELETE"),
                    null,
                    loadMeta,
                  )}>취소</button>{/if}</div>{/each}{#if d.role === "owner" || d.role === "editor"}<div
  class="ax-inv"><p
    class="ax-lab">멤버 추가</p><input
    class="ax-in"
    value={acct}
    placeholder="DSM 계정 이름"
    autocapitalize="none"
    autocorrect="off"
    oninput={(e) => setAcct(e.target.value)}
    aria-label="추가할 계정" />{#if lkMsg}<p
    class="ax-note"
    role="status">{lkMsg}</p>{/if}{#if cand}<div
    class="ax-cands"><p
      class="ax-lab">이 갤러리에 로그인한 적 있는 계정 (눌러서 고르기)</p>{#if cand.length}<div
      class="ax-line"
      style={styleStr({ flexWrap: "wrap", gap: 6 })}>{#each cand
                      .filter(
                        (a) =>
                          !acct.trim() || a.includes(acct.trim().toLowerCase()),
                      ) as a (a)}<button
        type="button"
        class={"ax-mini" +
                              (acct.trim().toLowerCase() === a
                                ? " ax-pri"
                                : "")}
        onclick={() => setAcct(a)}>{a}</button>{/each}</div>{:else}<p
      class="ax-note">추가할 수 있는 다른 계정이 아직 없어요. 그 사람이 한 번 로그인하면 여기에 나타나요</p>{/if}</div>{/if}<div
    class="ax-btns"><select
      class="ax-in"
      value={rl}
      onchange={(e) => setRl(e.target.value)}
      aria-label="역할"><option
        value="viewer">보기만</option><option
        value="editor">편집자</option></select><button
      type="button"
      class="ax-btn ax-pri"
      disabled={noFalse(busy || !acct.trim() || (lk && lk.a === acct.trim().toLowerCase() && lk.s === "unknown"))}
      onclick={() =>
                  run(
                    axApi(`/api/albums/${id}/members`, "POST", {
                      account: acct.trim(),
                      role: rl,
                    }),
                    "멤버로 추가했어요",
                    () => {
                      setAcct("");
                      loadMeta();
                    },
                  )}>추가</button></div><p
    class="ax-note">DSM 에 실제로 있는 계정인지는 관리자 권한 없이는 확인할 수 없어, 이 갤러리에 로그인한 적이 있는지만 알려 드려요. 이 갤러리에 로그인한 적이 있는 계정만 추가할 수 있고, 추가하면 바로 멤버가 돼요. 개인 폴더의 사진은 소유자만 볼 수 있어 다른 멤버에게는 보이지 않아요.</p></div>{/if}</AxSheet>{:else if sheet === "scopes" && d}<AxSheet title="폴더 조건" onClose={() => setSheet(null)}  ><p
  class="ax-note">조건에 맞는 사진이 앨범에 자동으로 들어와요. 새 조건은 승인하기 전에는 아무에게도 보이지 않아요.</p><div
  class="ax-list">{#if (d.scopes || []).length === 0}<p
    class="ax-note">아직 조건이 없어요</p>{:else}{#each d.scopes as s (s.id)}<div
    class="ax-row ax-static ax-col"><div
      class="ax-line"><b
        class="ax-grow">{#if s.folder}{`폴더: ${s.folder}`}{:else}폴더 조건{/if}</b><small
        class={"ax-chip ax-" + s.status}>{#if s.status === "approved"}승인됨{:else}대기{/if}</small></div><small>{scopeText(s) +
                    (s.approved_count != null
                      ? ` \xB7 승인 당시 ${axN(s.approved_count)}개`
                      : "")}</small><div
      class="ax-line">{#if s.status === "pending" &&
                    d.role === "owner"}<button
        type="button"
        class="ax-mini"
        onclick={() => openPreview(s.id)}>미리보기·승인</button>{/if}{#if d.role === "owner" || s.status === "pending"}<button
        type="button"
        class="ax-mini ax-danger"
        disabled={noFalse(busy)}
        onclick={() =>
                          run(
                            axApi(
                              `/api/albums/${id}/scopes/${s.id}/revoke`,
                              "POST",
                            ),
                            s.status === "approved"
                              ? "철회했어요. 바로 보이지 않아요"
                              : "취소했어요",
                            () => {
                              loadMeta();
                              refresh();
                            },
                          )}>{#if s.status === "approved"}철회{:else}취소{/if}</button>{/if}</div></div>{/each}{/if}</div><button
  type="button"
  class="ax-btn ax-pri"
  onclick={() => setSheet("wizard")}>조건 추가</button></AxSheet>{:else if sheet === "wizard"}<AxScopeWizard aid={id} role={d.role} {toast} onClose={() => {
        setSheet("scopes");
        loadMeta();
      }} onDone={() => {
        setSheet("scopes");
        refresh();
      }} />{:else if sheet === "audit" && log}<AxSheet title="업데이트" onClose={() => setSheet(null)} full={true}  ><div
  class="ax-upd">{#if log.length}{#each log as l (l.id)}<div
    class="ax-upd-i"><span
      class="ax-upd-av">{(l.actor || "?").slice(0, 1).toUpperCase()}</span><div
      class="ax-upd-t"><div><b>{text(l.actor || "-")}</b>{"님이 "}{text(l.text || l.action)}</div><small>{fxDate(l.at, tz)}</small></div></div>{/each}{:else}<p
    class="ax-note">기록이 없어요</p>{/if}</div></AxSheet>{/if}{/snippet}
{#snippet pvEl()}{#if pvw}<AxSheet title="미리보기와 승인" onClose={() => setPvw(null)} tall={true}  ><div
  class="ax-pv"><div><b>{axN(pvw.total)}</b><span>개</span></div><small>{`사진 ${axN(pvw.images)} \xB7 동영상 ${axN(pvw.videos)} \xB7 폴더 ${axN(pvw.folders)}개`}</small></div><ul
  class="ax-pvl"><li>{`폴더: ${pvw.folder}${pvw.include_subfolders ? " (하위 포함)" : ""}`}</li><li>{#if pvw.share_gps}{`촬영 위치가 ${axN(pvw.with_gps)}장에서 공유돼요`}{:else}촬영 위치는 공유하지 않아요{/if}</li><li>{#if pvw.allow_motion}모션·라이브 포토 재생 허용{:else}모션·라이브 포토는 재생하지 않아요{/if}</li></ul><div
  class="ax-btns"><button
    type="button"
    class="ax-btn"
    onclick={() => setPvw(null)}>닫기</button><button
    type="button"
    class="ax-btn ax-pri"
    disabled={noFalse(busy || !pvw.complete || pvw.total === 0)}
    onclick={() => {
                setBusy(true);
                axApi(
                  `/api/albums/${id}/scopes/${pvw.scope_id}/approve`,
                  "POST",
                  { expected_total: pvw.total },
                )
                  .then(() => {
                    toast(
                      "공유 조건을 승인했어요",
                    );
                    setPvw(null);
                    loadMeta();
                    refresh();
                  })
                  .catch((e) => {
                    if (e.status === 409 && e.body && e.body.changed) {
                      setPvw(e.body.preview);
                      toast(
                        "숫자가 달라졌어요. 다시 확인해 주세요",
                      );
                    } else toast(axErr(e));
                  })
                  .finally(() => setBusy(false));
              }}>승인하고 공유</button></div></AxSheet>{/if}{/snippet}
{#snippet alTools()}{#key "m"}<button
          type="button"
          class="fx-ib"
          aria-label="앨범 메뉴"
          onclick={() => setSheet("menu")}><Icon k="more" size={22} /></button>{/key}{/snippet}
{#snippet hero()}{#if d && !cov}<div
  class="ax-ttl0"><b>{text(d.name)}</b><small>{`${total != null ? axN(total) + "개 \xB7 " : ""}${AX_ROLE[d.role]}${d.owner && d.role !== "owner" ? ` \xB7 ${d.owner}님의 앨범` : ""}`}</small></div>{/if}{#if d && cov}{#snippet ppEl()}{#if shared2}<div class="ax-pp" aria-label={`참여자 ${d.participants.length}명`}>{#each d.participants.slice(0, 3) as m (m.account)}<i
    style={`background:${axHue(m.account)}`}
    title={m.account}>{[...m.account][0].toUpperCase()}</i>{/each}{#if d.participants.length > 3}<b>+</b>{/if}</div>{/if}{/snippet}<HeroBlock bleed={true} overlay={ppEl} cover={{ id: cov.id, type: "image" }} kicker="앨범" title={d.name} sub={`${total != null ? axN(total) + "개 \xB7 " : ""}${AX_ROLE[d.role]}${d.owner && d.role !== "owner" ? ` \xB7 ${d.owner}님의 앨범` : ""}`} from={heroFrom.current || null} />{/if}{/snippet}
<div
  class={"fx-root ax-root ax-flat" + (d && cov ? " ax-hashero" : "")}
  style={styleStr({ "--fx-top": top + "px" })}><button
    type="button"
    class={"ax-back" + (bar.hide ? " ax-back-hide" : "")}
    aria-label="앨범 목록"
    onclick={onBack}><Icon k="back" size={22} /></button><div
    {@attach attachRef(bodyR)}
    class="fx-body"
    data-fx-body="1">{@render hero()}{@render body()}<div
      class="fx-pad"></div></div><GxScrub scRef={bodyR} labelAt={axScrubLabel(bodyR, itemsR, tz)} /></div>{@render sheetEl()}{@render pvEl()}{#if viewer && items[viewer.index]}<C_jp {items} index={viewer.index} timeZone={tz} onIndexChange={(i) => setViewer((v) => (v ? { ...v, index: i } : v))} onClose={() => setViewer(null)} />{/if}

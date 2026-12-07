<script>
  import SkelRows from "../ui/SkelRows.svelte";
  import EmptyArt from "../ui/EmptyArt.svelte";
  import { sh } from "../lib/core/shared.js";
  import Icon from "../ui/Icon.svelte";
  import { pillSet, bar } from "../lib/bar.svelte.js";
  import { untrack } from "svelte";
  import { text, styleStr, noFalse, attachRef } from "../lib/dom.js";
  import { fxPrefsLoad, fxPrefsSave, fxAutoG, fxAutoC } from "../lib/core/folders.js";
  import { AX_ROLE, axN } from "../lib/core/albums.js";
  import { watch, _init, pinchColumns } from "../lib/hooks.svelte.js";
  import AxSheet from "../albums/AxSheet.svelte";
  import GxCard from "../ui/GxCard.svelte";
let {
  top,
  data,
  err,
  retry,
  setSel,
  answer,
  mk,
  setMk,
  busy,
  create,
  open = false,
} = $props();
let axs = $state.raw((() => {
      try {
        return localStorage.getItem("gx.ax.sort") || "upd:desc";
      } catch {
        return "upd:desc";
      }
    })());
const setAxs = (v) => { axs = typeof v === "function" ? v(axs) : v; };
let shS = $state.raw(false);
const setShS = (v) => { shS = typeof v === "function" ? v(shS) : v; };
const setSort = (v) => {
    setAxs(v);
    try {
      localStorage.setItem("gx.ax.sort", v);
    } catch { /* 의도: 저장소를 쓸 수 없는 환경(사생활 보호 모드 등)이면 건너뜀 */ }
  };
const [sk, so2] = $derived(axs.split(":"));
const sdir = $derived(so2 === "asc" ? 1 : -1);
const albums = $derived(((data && data.albums) || []).slice().sort((x, y) => {
    const a =
      sk === "name"
        ? String(x.name).localeCompare(String(y.name), "ko")
        : sk === "count"
          ? (x.count || 0) - (y.count || 0)
          : String(x.updated_at || "").localeCompare(
              String(y.updated_at || ""),
            );
    return (y.pinned ? 1 : 0) - (x.pinned ? 1 : 0) || a * sdir || String(x.name).localeCompare(String(y.name), "ko");
  }));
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
const bodyR = { current: null };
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
const ccols = $derived(prefs.fc ? Math.max(3, prefs.fc) : fxAutoC(W0));
const isList = $derived(prefs.view === "list");
const cc2 = $derived(live
    ? Math.max(
        3,
        Math.min(
          7,
          Math.ceil((live.W + live.gap) / (live.w + live.gap) - 1e-4),
        ),
      )
    : ccols);
pinchColumns(bodyR, pzR, setLive, anchR, () => (live), () => (prefs));


const gst = $derived(isList
    ? void 0
    : live
      ? {
          gridTemplateColumns: `repeat(${cc2}, ${live.w}px)`,
          width: cc2 * live.w + (cc2 - 1) * live.gap,
        }
      : { gridTemplateColumns: `repeat(${ccols}, minmax(0, 1fr))` });

$effect.pre(() => {
  pzR.current = { prefs, setPrefs, gcols: prefs.fg || fxAutoG(W0), ccols };
});
// 0.56.0 (사용자 요청): 앨범 목록의 위쪽 버튼(보기 방식·정렬·새 앨범)은 오른쪽 위 알약에, 업로드 왼쪽으로
$effect(() => {
  if (open) return;
  const a = pillSet(axTools);
  return () => a();
});
// 0.86.1 (사용자 결정 2026-12-07): 앱과 같은 앨범 탭 위 바로가기. 휴지통은 기기 휴지통이라 PWA 에는 없다.
const PT_SC = [
  { l: "즐겨찾기", d: "M12 20s-7-4.4-7-10a4 4 0 0 1 7-2.6A4 4 0 0 1 19 10c0 5.6-7 10-7 10z", go: () => sh.gxGoTab && sh.gxGoTab("fav") },
  { l: "최근 추가", d: "M12 7v5l3 2M12 3a9 9 0 1 0 0 18 9 9 0 1 0 0-18z", go: () => sh.gxGoTab && sh.gxGoTab("recent") },
  { l: "폴더", d: "M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z", go: () => sh.gxGoTab && sh.gxGoTab("folder") },
  { l: "공유 링크", d: "M10 14a4 4 0 0 0 5.7 0l3-3a4 4 0 0 0-5.7-5.7l-1 1M14 10a4 4 0 0 0-5.7 0l-3 3a4 4 0 0 0 5.7 5.7l1-1", go: () => sh.GxFt && sh.GxFt.myLinks && sh.GxFt.myLinks() },
];
</script>



{#snippet axTools()}<button
          type="button"
          class={"fx-ib" + (axs !== "upd:desc" ? " fx-act" : "")}
          aria-label="보기 · 정렬"
          onclick={() => setShS(true)}><Icon k="sort" size={20} /></button>{/snippet}
<div
  class={"fx-root ax-root fx-flat fx-cc" + cc2}
  style={styleStr({ "--fx-top": top + "px" })}><!-- 0.56.1 (사용자 요청): "앨범" 제목줄을 없앴다. 위쪽은 알약 높이만큼만 비우고, 내리면 그 자리까지 쓴다 --><div
    {@attach attachRef(bodyR)}
    class="fx-body ax-lbody"><nav
      class="pt-sc"
      aria-label="바로가기">{#each PT_SC as s (s.l)}<button
        type="button"
        class="pt-sc-b"
        onclick={s.go}><span class="pt-sc-i"><Icon d={s.d} size={22} /></span><span>{s.l}</span></button>{/each}</nav>{#if err &&
          !data}<div
      class="fx-state"
      role="alert"><p>{#if typeof err === "function"}{@render err()}{:else}{err}{/if}</p><button
        type="button"
        class="fx-btn"
        onclick={retry}>다시 시도</button></div>{/if}{#if data &&
          data.invitations.length > 0}<section
      class="ax-invs">{#each data.invitations as i (i.id)}<div
        class="ax-inv-card"><span><b>{text(i.from)}</b>{`님이 '${i.name}' 앨범에 ${AX_ROLE[i.role]}로 초대했어요`}</span><div
          class="ax-btns"><button
            type="button"
            class="ax-mini"
            onclick={() => answer(i, "decline")}>거절</button><button
            type="button"
            class="ax-mini ax-pri"
            onclick={() => answer(i, "accept")}>수락</button></div></div>{/each}</section>{/if}{#if data &&
          albums.length === 0 &&
          !err}<EmptyArt kind="album" text="아직 앨범이 없어요" />{/if}{#if !data &&
          !err}<SkelRows kind="card" n={6} />{/if}{#if albums.length > 0 || data}<div
      class={"fx-folders" + (isList ? " fx-listv" : "")}
      style={styleStr(gst)}><GxCard id="new" name="새 앨범" cover={null}  list={isList} label="새 앨범 만들기" onClick={() => setMk("")} lines={[]} >{#snippet icon()}<Icon k="plus" size={34} />{/snippet}</GxCard>{#each albums as a (a.id)}<GxCard id={a.id} name={a.name} cover={a.cover}  list={isList} label={`앨범 ${a.name}${a.count == null ? "" : ", " + a.count + "개"}`} onClick={(e) => {
                  const r = e.currentTarget.getBoundingClientRect();
                  sh.axFrom = {
                    id: a.id,
                    top: r.top,
                    left: r.left,
                    right: r.right,
                    bottom: r.bottom,
                  };
                  setSel(a.id);
                }} lines={[
                  {
                    t: `${a.pinned ? "고정 \xB7 " : ""}${a.count == null ? "…" : axN(a.count) + "개"}${a.shared ? " \xB7 공유 " + a.members + "명" : ""}${a.conditions ? " \xB7 조건 " + a.conditions : ""}`,
                  },
                  {
                    t:
                      a.role !== "owner"
                        ? `${a.owner}님의 앨범 \xB7 ${AX_ROLE[a.role]}`
                        : null,
                    all: 1,
                  },
                ]} >{#snippet icon()}<Icon k="album" size={34} />{/snippet}</GxCard>{/each}</div>{/if}<div
      class="fx-pad"></div></div></div>{#if shS}<AxSheet title="보기 · 정렬" onClose={() => setShS(false)}  ><p
  class="fx-lab">보기 방식</p><div
  class="fx-seg"
  style="--n:2"><button
  type="button"
  class={"fx-chip" + (!isList ? " fx-on" : "")}
  aria-pressed={!isList}
  onclick={() => setPrefs({ ...prefs, view: "grid" })}>격자</button><button
  type="button"
  class={"fx-chip" + (isList ? " fx-on" : "")}
  aria-pressed={isList}
  onclick={() => setPrefs({ ...prefs, view: "list" })}>목록</button></div><p
  class="fx-lab">기준</p><div
  class="fx-seg"
  style="--n:3">{#each [
          ["upd", "최근 바뀐 순"],
          ["name", "이름"],
          ["count", "사진 수"],
        ] as [k, l] (k)}<button
  type="button"
  class={"fx-chip" + (sk === k ? " fx-on" : "")}
  aria-pressed={sk === k}
  onclick={() => setSort(k + ":" + (so2 || "desc"))}>{l}</button>{/each}</div><p
  class="fx-lab">방향</p><div
  class="fx-seg"
  style="--n:2">{#each [
          ["desc", "내림차순"],
          ["asc", "오름차순"],
        ] as [k, l] (k)}<button
  type="button"
  class={"fx-chip" + (so2 === k ? " fx-on" : "")}
  aria-pressed={so2 === k}
  onclick={() => setSort(sk + ":" + k)}>{l}</button>{/each}</div><p
  class="fx-sub fx-quiet">내림차순은 큰 것·최근 것이 먼저, 오름차순은 작은 것·오래된 것이 먼저예요</p></AxSheet>{/if}{#if mk != null}<AxSheet title="새 앨범" form={true} onClose={() => setMk(null)}  ><input
  class="ax-in"
  autofocus={true}
  value={mk}
  maxlength="80"
  placeholder="앨범 이름"
  oninput={(e) => setMk(e.target.value)}
  onkeydown={(e) => e.key === "Enter" && mk.trim() && !busy && create()}
  aria-label="앨범 이름" /><p
  class="ax-note">만든 뒤 사진을 직접 담거나, 폴더 조건으로 자동으로 채우거나, 다른 사람과 공유할 수 있어요. 앨범은 원본 파일을 옮기거나 복사하지 않아요.</p><div
  class="ax-btns"><button
    type="button"
    class="ax-btn ax-pri"
    disabled={noFalse(busy || !mk.trim())}
    onclick={create}>만들기</button></div></AxSheet>{/if}

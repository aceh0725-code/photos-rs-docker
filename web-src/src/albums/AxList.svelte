<script>
  import SkelRows from "../ui/SkelRows.svelte";
  import EmptyArt from "../ui/EmptyArt.svelte";
  import { sh } from "../lib/core/shared.js";
  import Icon from "../ui/Icon.svelte";
  import { untrack } from "svelte";
  import { text, styleStr, noFalse, attachRef } from "../lib/dom.js";
  import { fxPrefsLoad, fxPrefsSave, fxAutoG, fxAutoC } from "../lib/core/folders.js";
  import { AX_ROLE, axN } from "../lib/core/albums.js";
  import { watch, _init, pinchColumns } from "../lib/hooks.svelte.js";
  import AxSheet from "../albums/AxSheet.svelte";
  import GxCard from "../ui/GxCard.svelte";
  import { notice } from "../lib/snack.js";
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
// 0.87.0: 머리글 "+ > 앨범" 이 앨범 탭으로 온 뒤 새 앨범 창을 연다
$effect(() => {
  const f = () => setMk("");
  sh.gxNewAlbum = f;
  return () => { if (sh.gxNewAlbum === f) sh.gxNewAlbum = null; };
});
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


const gst = $derived(live
      ? {
          gridTemplateColumns: `repeat(${cc2}, ${live.w}px)`,
          width: cc2 * live.w + (cc2 - 1) * live.gap,
        }
      : { gridTemplateColumns: `repeat(${ccols}, minmax(0, 1fr))` });

$effect.pre(() => {
  pzR.current = { prefs, setPrefs, gcols: prefs.fg || fxAutoG(W0), ccols };
});
// 0.87.3: 앱처럼 "내 앨범" 줄의 정렬(드롭다운)·새 앨범 글자 단추. 목록 보기는 앱에 없어 뺐다
const SORTS = [["upd:desc", "최근 바뀐 순"], ["upd:asc", "오래된 순"], ["name:asc", "이름 순"], ["name:desc", "이름 거꾸로"], ["count:desc", "많은 순"], ["count:asc", "적은 순"]];
// 0.86.1 (사용자 결정 2026-12-07): 앱과 같은 앨범 탭 위 바로가기.
// 0.87.8: 앱과 같은 6칸. "이 기기의 사진"·"휴지통"은 앱에서 기기 사진·기기 휴지통이라 PWA 에서는 안내만 띄운다 (검색 화면과 같은 방식)
const PT_SC = [
  { l: "즐겨찾기", d: "M12 20s-7-4.4-7-10a4 4 0 0 1 7-2.6A4 4 0 0 1 19 10c0 5.6-7 10-7 10z", go: () => sh.gxGoTab && sh.gxGoTab("fav") },
  { l: "최근 추가", d: "M12 7v5l3 2M12 3a9 9 0 1 0 0 18 9 9 0 1 0 0-18z", go: () => sh.gxGoTab && sh.gxGoTab("recent") },
  { l: "폴더", d: "M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z", go: () => sh.gxGoTab && sh.gxGoTab("folder") },
  { l: "이 기기의 사진", d: "M8 2h8a2 2 0 0 1 2 2v16a2 2 0 0 1-2 2H8a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2zM11 18h2", go: () => notice("이 기기의 사진은 안드로이드 앱에서 볼 수 있어요") },
  { l: "공유 링크", d: "M10 14a4 4 0 0 0 5.7 0l3-3a4 4 0 0 0-5.7-5.7l-1 1M14 10a4 4 0 0 0-5.7 0l-3 3a4 4 0 0 0 5.7 5.7l1-1", go: () => sh.GxFt && sh.GxFt.myLinks && sh.GxFt.myLinks() },
  { l: "휴지통", d: "M4 7h16M10 11v6M14 11v6M6 7l1 13h10l1-13M9 7V4h6v3", go: () => notice("휴지통은 안드로이드 앱에서 볼 수 있어요") },
];
</script>



<div
  class={"fx-root ax-root fx-flat fx-cc" + cc2}
  style={styleStr({ "--fx-top": top + "px" })}><!-- 0.56.1 (사용자 요청): "앨범" 제목줄을 없앴다. 위쪽은 알약 높이만큼만 비우고, 내리면 그 자리까지 쓴다 --><div
    {@attach attachRef(bodyR)}
    class="fx-body ax-lbody"><nav
      class="pt-sc"
      aria-label="바로가기">{#each PT_SC as s (s.l)}<button
        type="button"
        class="pt-sc-b"
        onclick={s.go}><span class="pt-sc-i"><Icon d={s.d} size={22} /></span><span>{s.l}</span></button>{/each}</nav><div
      class="pt-myh"><b>내 앨범</b><span class="pt-myh-s"><button
          type="button"
          class="pt-tb"
          aria-haspopup="menu"
          aria-expanded={shS}
          onclick={() => setShS(!shS)}>{(SORTS.find((x) => x[0] === axs) || [0, "정렬"])[1]}</button>{#if shS}<button
          type="button"
          class="pt-ddx"
          aria-label="닫기"
          onclick={() => setShS(false)}></button><div
          class="pt-dd"
          role="menu">{#each SORTS as [k, l] (k)}<button
            type="button"
            role="menuitem"
            class={axs === k ? "pt-dd-on" : ""}
            onclick={() => (setSort(k), setShS(false))}>{l}</button>{/each}</div>{/if}</span><button
        type="button"
        class="pt-tb"
        onclick={() => setMk("")}>새 앨범</button></div>{#if err &&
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
      class="fx-folders"
      style={styleStr(gst)}>{#each albums as a (a.id)}<GxCard cls="ax-c" id={a.id} name={a.name} cover={a.cover} list={false} label={`앨범 ${a.name}${a.count == null ? "" : ", " + a.count + "개"}`} onClick={() => setSel(a.id)} lines={[{ t: a.count == null ? "…" : axN(a.count) + "개" }]} >{#snippet icon()}<Icon k="album" size={34} />{/snippet}</GxCard>{/each}</div>{/if}<div
      class="fx-pad"></div></div></div>{#if mk != null}<AxSheet title="새 앨범" form={true} onClose={() => setMk(null)}  ><input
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

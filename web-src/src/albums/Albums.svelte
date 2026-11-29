<script>
  import { sh } from "../lib/core/shared.js";
  import { untrack } from "svelte";
  import { noFalse } from "../lib/dom.js";
  import { axMem, axApi, axPersist, axRestore, axErr } from "../lib/core/albums.js";
  import { gxAlbOf, gxVer } from "../lib/core/registry.js";
  import { closeOnBack, watch } from "../lib/hooks.svelte.js";
  import AxAlbum from "../albums/AxAlbum.svelte";
  import AxList from "../albums/AxList.svelte";
  import AxSheet from "../albums/AxSheet.svelte";
let { tz, toast, top } = $props();
let sel = $state.raw(axMem.sel);
const setSel = (v) => { sel = typeof v === "function" ? v(sel) : v; };
let data = $state.raw(axMem.list);
const setData = (v) => { data = typeof v === "function" ? v(data) : v; };
let err = $state.raw(null);
const setErr = (v) => { err = typeof v === "function" ? v(err) : v; };
let mk = $state.raw(null);
const setMk = (v) => { mk = typeof v === "function" ? v(mk) : v; };
let busy = $state.raw(false);
const setBusy = (v) => { busy = typeof v === "function" ? v(busy) : v; };
const axClR = { current: 0 };
const axRect = { current: null };
const axClose = () => {
    if (axClR.current) return;
    const el = document.querySelector(".ax-root:not([class*='fx-cc'])");
    if (!el) return setSel(null);
    axClR.current = 1;
    sh.GxMod.heroOut(el, axRect.current, () => {
      axClR.current = 0;
      setSel(null);
    });
  };
const axOpen = (id) => {
    // 닫을 때 머리 사진이 돌아갈 자리: 카드의 표지 사진 (없으면 카드 전체)
    const card = document.querySelector('.fx-card[data-fxid="' + id + '"]');
    axRect.current = sh.GxMod.rectOf((card && card.querySelector("img")) || card) || sh.GxMod.rectOf(card);
    // 날아 들어가는 동안 숨길 타일(모서리 둥글기도 여기서)과 자리를 다시 잴 표지 사진
    if (axRect.current) { axRect.current.el = card; axRect.current.box = (card && card.querySelector("img")) || card; }
    setSel(id);
  };
watch(() => [sel], () => {
    if (sel != null && axRect.current) {
      const ar = document.querySelector(".ax-root:not([class*='fx-cc'])");
      ar && (ar.__from = axRect.current);
      sh.GxMod.heroIn(ar, axRect.current);
    }
  });
// 0.62.0: 다른 메뉴에 갔다 돌아와 앨범이 그대로 열려 있을 때, 앨범의 뒤로가기 칸이 메뉴(Main)의 칸보다 먼저 쌓여
// 아래로 내려 닫으면 앨범이 아니라 메뉴가 닫혀 타임라인으로 가던 문제. 마운트 직후 한 틱 뒤에 쌓아 메뉴 칸 위에 오게 한다.
let axArmed = $state(false);
$effect(() => {
  queueMicrotask(() => (axArmed = true));
});
closeOnBack(() => (axArmed && sel != null), () => (axClose)());
const tryN = { current: 0 };
const tryT = { current: 0 };
const load = () =>
    axApi("/api/albums")
      .then((r) => {
        tryN.current = 0;
        axMem.list = r;
        axPersist();
        setData(r);
        r.albums.forEach(
          (a) => a.cover && a.cover.ver && gxVer.set(a.cover.id, a.cover.ver),
        );
        r.albums.forEach((a) => a.cover && gxAlbOf.set(a.cover.id, a.id));
        setErr(null);
        if (r.albums.some((a) => a.count == null)) {
          clearTimeout(tryT.current);
          tryT.current = setTimeout(load, 4e3);
        }
      })
      .catch((e) => {
        const s = e && e.status;
        if (!axMem.list && (!s || s >= 500) && tryN.current < 2) {
          tryN.current++;
          clearTimeout(tryT.current);
          tryT.current = setTimeout(load, 2500);
          return;
        }
        setErr(axErr(e));
      });
const retry = () => {
    tryN.current = 0;
    setErr(null);
    load();
  };
watch(() => [sel], () => {
    axRestore();
    if (axMem.list && !data) setData(axMem.list);
    if (sel == null) load();
    return () => clearTimeout(tryT.current);
  });
watch(() => [], () => () => {
      (axMem.list ? axMem.list.albums : []).forEach(
        (a) => a.cover && gxAlbOf.delete(a.cover.id),
      );
    });
const create = () => {
    setBusy(true);
    axApi("/api/albums", "POST", { name: mk.trim() })
      .then((r) => {
        setMk(null);
        toast("앨범을 만들었어요");
        setSel(r.id);
      })
      .catch((e) => toast(axErr(e)))
      .finally(() => setBusy(false));
  };
const answer = (i, a) =>
    axApi(`/api/albums/invitations/${i.id}/${a}`, "POST")
      .then((r) => {
        toast(
          a === "accept"
            ? "앨범에 참여했어요"
            : "초대를 거절했어요",
        );
        a === "accept" ? setSel(r.album_id) : load();
      })
      .catch((e) => toast(axErr(e)));
let am = $state.raw(null);
const setAm = (v) => { am = typeof v === "function" ? v(am) : v; };
let rn = $state.raw(null);
const setRn = (v) => { rn = typeof v === "function" ? v(rn) : v; };
let bz = $state.raw(false);
const setBz = (v) => { bz = typeof v === "function" ? v(bz) : v; };
watch(() => [], () => {
    const f = (e) => {
      const x = e.detail || {};
      if (x.kind !== "album") return;
      const a = ((axMem.list && axMem.list.albums) || []).find(
        (y) => String(y.id) === String(x.id),
      );
      a && setAm(a);
    };
    window.addEventListener("gx:lp", f);
    return () => window.removeEventListener("gx:lp", f);
  });


const doIt = (p, okMsg) => {
    setBz(true);
    p.then(() => {
      toast(okMsg);
      setAm(null);
      setRn(null);
      load();
    })
      .catch((e) => toast(axErr(e)))
      .finally(() => setBz(false));
  };

$effect.pre(() => {
  axMem.sel = sel;
});
</script>


<AxList {top} open={sel != null} {data} {err} {retry} setSel={axOpen} {answer} {mk} {setMk} {busy} {create} />{#if sel != null}{#key sel}<AxAlbum id={sel} {tz} {toast} {top} onBack={axClose}  ></AxAlbum>{/key}{/if}{#if am}<AxSheet title={am.name} onClose={() => setAm(null)}  ><button
  type="button"
  class="ax-row"
  onclick={() => {
              const a = am;
              setAm(null);
              setSel(a.id);
            }}><span
    class="ax-grow">열기</span></button>{#if am.role !== "viewer"}<button
  type="button"
  class="ax-row"
  onclick={() => {
                setRn({ id: am.id, name: am.name });
                setAm(null);
              }}><span
    class="ax-grow">이름 바꾸기</span></button>{/if}{#if am.role === "owner"}<button
  type="button"
  class="ax-row ax-danger"
  disabled={noFalse(bz)}
  onclick={() => {
                if (
                  confirm(
                    "앨범을 삭제할까요? 사진과 동영상 파일은 지워지지 않아요.",
                  )
                )
                  doIt(
                    axApi(`/api/albums/${am.id}`, "DELETE"),
                    "앨범을 삭제했어요",
                  );
              }}><span
    class="ax-grow">앨범 삭제 (파일은 그대로)</span></button>{/if}{#if am.role !== "owner"}<button
  type="button"
  class="ax-row ax-danger"
  disabled={noFalse(bz)}
  onclick={() => {
                if (
                  confirm(
                    "이 앨범에서 나갈까요? 더는 볼 수 없어요.",
                  )
                )
                  doIt(
                    axApi(`/api/albums/${am.id}/members/me`, "DELETE"),
                    "앨범에서 나왔어요",
                  );
              }}><span
    class="ax-grow">앨범에서 나가기</span></button>{/if}</AxSheet>{/if}{#if rn}<AxSheet title="이름 바꾸기" form={true} onClose={() => setRn(null)}  ><input
  class="ax-in"
  autofocus={true}
  value={rn.name}
  maxlength="80"
  oninput={(e) => setRn({ ...rn, name: e.target.value })}
  onkeydown={(e) =>
            e.key === "Enter" &&
            rn.name.trim() &&
            !bz &&
            doIt(
              axApi(`/api/albums/${rn.id}`, "PATCH", { name: rn.name.trim() }),
              "이름을 바꿨어요",
            )}
  aria-label="앨범 이름" /><div
  class="ax-btns"><button
    type="button"
    class="ax-btn ax-pri"
    disabled={noFalse(bz || !rn.name.trim())}
    onclick={() =>
                doIt(
                  axApi(`/api/albums/${rn.id}`, "PATCH", {
                    name: rn.name.trim(),
                  }),
                  "이름을 바꿨어요",
                )}>저장</button></div></AxSheet>{/if}

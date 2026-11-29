<script>
  import { noted } from "../lib/core/safe.js";
  import Icon from "../ui/Icon.svelte";
  import { untrack } from "svelte";
  import { text, noFalse } from "../lib/dom.js";
  import { axApi, axN, axErr } from "../lib/core/albums.js";
  import { watch } from "../lib/hooks.svelte.js";
  import AxSheet from "../albums/AxSheet.svelte";
let { aid, role, onClose, onDone, toast } = $props();
let step = $state.raw(1);
const setStep = (v) => { step = typeof v === "function" ? v(step) : v; };
let trail = $state.raw([]);
const setTrail = (v) => { trail = typeof v === "function" ? v(trail) : v; };
let kids = $state.raw(null);
const setKids = (v) => { kids = typeof v === "function" ? v(kids) : v; };
let pick = $state.raw(null);
const setPick = (v) => { pick = typeof v === "function" ? v(pick) : v; };
let o = $state.raw({
    sub: true,
    img: true,
    vid: true,
    motion: false,
    gps: false,
    from: "",
    to: "",
    camera: "",
    tag: "",
  });
// 0.83.0: 카메라·태그 조건. 태그는 내 태그 목록에서 고르고, 카메라는 이름을 치면 색인에 있는 기기 이름을 제안한다
let tags = $state.raw([]);
let cams = $state.raw([]);
axApi("/api/tags").then((r) => (tags = r.tags || [])).catch((e) => noted("태그 목록", e));
const suggest = (q) => {
    if (!q.trim()) return;
    axApi(`/api/exif/suggest?q=${encodeURIComponent(q.trim())}`)
      .then((r) => (cams = (r.values || []).filter((v) => v.kind === "model")))
      .catch((e) => noted("카메라 제안", e));
  };
const setO = (v) => { o = typeof v === "function" ? v(o) : v; };
let pv = $state.raw(null);
const setPv = (v) => { pv = typeof v === "function" ? v(pv) : v; };
let sid = $state.raw(null);
const setSid = (v) => { sid = typeof v === "function" ? v(sid) : v; };
let busy = $state.raw(false);
const setBusy = (v) => { busy = typeof v === "function" ? v(busy) : v; };
let msg = $state.raw(null);
const setMsg = (v) => { msg = typeof v === "function" ? v(msg) : v; };
const cur = $derived(trail.length ? trail[trail.length - 1] : null);
watch(() => [cur && cur.id], () => {
    let live = true;
    setKids(null);
    const p = cur
      ? axApi(
          `/api/folders/${cur.id}/contents?limit=1&show=folders&fsort=name`,
        ).then((r) => r.folders || [])
      : axApi("/api/folders").then((r) =>
          (r.sections || []).map((s) => ({ id: s.id, name: s.label })),
        );
    p.then((l) => live && setKids(l)).catch(() => live && setKids([]));
    return () => {
      live = false;
    };
  });


const createScope = () => {
    const types = [o.img && "image", o.vid && "video"].filter(Boolean);
    if (!types.length) {
      setMsg(
        "사진이나 동영상 중 하나는 골라 주세요",
      );
      return;
    }
    const iso = (d, end) =>
      d ? new Date(d + (end ? "T23:59:59" : "T00:00:00")).toISOString() : null;
    setBusy(true);
    setMsg(null);
    axApi(`/api/albums/${aid}/scopes`, "POST", {
      folder_id: pick.id,
      include_subfolders: o.sub,
      media_types: types,
      allow_motion: o.motion,
      share_gps: o.gps,
      camera: o.camera.trim() || null,
      tag: o.tag || null,
      date_from: iso(o.from),
      date_to: o.to
        ? new Date(new Date(o.to + "T00:00:00").getTime() + 864e5).toISOString()
        : null,
    })
      .then((r) => {
        setSid(r.id);
        return axApi(`/api/albums/${aid}/scopes/${r.id}/preview`);
      })
      .then((p) => {
        setPv(p);
        setStep(3);
      })
      .catch((e) => setMsg(axErr(e)))
      .finally(() => setBusy(false));
  };

const reload = () => {
    setBusy(true);
    axApi(`/api/albums/${aid}/scopes/${sid}/preview`)
      .then((p) => {
        setPv(p);
        setMsg(null);
      })
      .catch((e) => setMsg(axErr(e)))
      .finally(() => setBusy(false));
  };

const approve = () => {
    setBusy(true);
    setMsg(null);
    axApi(`/api/albums/${aid}/scopes/${sid}/approve`, "POST", {
      expected_total: pv.total,
    })
      .then(() => {
        toast("공유 조건을 승인했어요");
        onDone();
      })
      .catch((e) => {
        if (e.status === 409 && e.body && e.body.changed) {
          setPv(e.body.preview);
          setMsg(
            "그 사이 사진이 바뀌어 숫자가 달라졌어요. 다시 확인해 주세요",
          );
        } else
          setMsg(
            e.status === 409
              ? "아직 폴더 권한을 확인하는 중이에요. 잠시 뒤 다시 눌러 주세요"
              : axErr(e),
          );
      })
      .finally(() => setBusy(false));
  };

const cancel = () => {
    if (sid && step === 3)
      axApi(`/api/albums/${aid}/scopes/${sid}/revoke`, "POST").catch((e) => noted("조건 철회 요청", e));
    onClose();
  };


</script>
{#snippet body()}{#if step === 1}<p
  class="ax-note">앨범에 자동으로 들어올 사진이 있는 폴더를 고르세요. 폴더를 열면 하위 폴더를 볼 수 있어요.</p><div
  class="ax-trail"><button
    type="button"
    class="ax-link"
    onclick={() => setTrail([])}>폴더</button>{#each trail as t, i (t.id)}<span>{" › "}<button
      type="button"
      class="ax-link"
      onclick={() => setTrail(trail.slice(0, i + 1))}>{t.name}</button></span>{/each}</div>{#if kids == null}<p
  class="ax-note">불러오는 중…</p>{:else if kids.length === 0}<p
  class="ax-note">하위 폴더가 없어요</p>{:else}<div
  class="ax-list">{#each kids as k (k.id)}<button
    type="button"
    class="ax-row"
    onclick={() =>
                      setTrail([...trail, { id: k.id, name: k.name }])}><Icon k="folder" size={20} /><span
      class="ax-grow">{k.name}</span><Icon k="chev" size={18} /></button>{/each}</div>{/if}{#if cur}<button
  type="button"
  class="ax-btn ax-pri"
  onclick={() => {
                setPick(cur);
                setStep(2);
              }}>{`'${cur.name}' 폴더 선택`}</button>{/if}{:else if step === 2}<p
  class="ax-note">{`선택한 폴더: ${pick.name}`}</p>{@render chk(
        "sub",
        "하위 폴더 포함",
        "그 아래 모든 폴더의 사진도 들어와요",
      )}<p
  class="ax-lab">종류</p>{@render chk("img", "사진")}{@render chk("vid", "동영상")}<p
  class="ax-lab">기간 (비워 두면 전체)</p><div
  class="ax-dates"><input
    type="date"
    value={o.from}
    oninput={(e) => setO({ ...o, from: e.target.value })}
    aria-label="시작일" /><span>~</span><input
    type="date"
    value={o.to}
    oninput={(e) => setO({ ...o, to: e.target.value })}
    aria-label="종료일" /></div><p
  class="ax-lab">카메라 (비워 두면 전체)</p><input
    class="ax-in"
    list="ax-cams"
    maxlength="200"
    placeholder="예: iPhone 17 Pro"
    value={o.camera}
    oninput={(e) => {
      setO({ ...o, camera: e.target.value });
      suggest(e.target.value);
    }}
    aria-label="카메라" /><datalist id="ax-cams">{#each cams as c (c.value)}<option value={c.value}></option>{/each}</datalist>{#if tags.length}<p
  class="ax-lab">태그</p><select
    class="ax-in"
    value={o.tag}
    onchange={(e) => setO({ ...o, tag: e.target.value })}
    aria-label="태그"><option value="">전체</option>{#each tags as t (t.name)}<option value={t.name}>{t.name}</option>{/each}</select>{/if}<p
  class="ax-lab">공유 옵션</p>{@render chk(
        "motion",
        "모션\xB7라이브 포토 재생 허용",
        "끄면 정지 사진으로만 보여요",
      )}{@render chk(
        "gps",
        "촬영 위치 공유",
        "끄면 지도 위치를 숨겨요",
      )}{#if msg}<p
  class="ax-err"
  role="alert">{msg}</p>{/if}<div
  class="ax-btns"><button
    type="button"
    class="ax-btn"
    onclick={() => setStep(1)}>뒤로</button><button
    type="button"
    class="ax-btn ax-pri"
    disabled={noFalse(busy)}
    onclick={createScope}>{#if busy}확인 중…{:else}미리보기{/if}</button></div>{:else}{#if pv}<p
  class="ax-note">{#if role === "owner"}아래 숫자를 확인하고 승인하면 이 조건에 맞는 사진이 앨범에 들어와요. 앨범 멤버는 자신이 볼 수 있는 사진만 보게 돼요.{:else}소유자가 승인하면 적용돼요. 지금은 대기 상태로 남겨 둘게요.{/if}</p><div
  class="ax-pv"><div><b>{axN(pv.total)}</b><span>개</span></div><small>{`사진 ${axN(pv.images)} \xB7 동영상 ${axN(pv.videos)} \xB7 폴더 ${axN(pv.folders)}개`}</small></div><ul
  class="ax-pvl"><li>{`폴더: ${pv.folder}${pv.include_subfolders ? " (하위 포함)" : ""}`}</li>{#if pv.camera}<li>{`카메라: ${pv.camera}`}</li>{/if}{#if pv.tag}<li>{`태그: #${pv.tag}`}</li>{/if}{#if pv.from}<li>{`기간: ${pv.from.slice(0, 10)} ~ ${pv.to.slice(0, 10)}`}</li>{/if}<li>{#if pv.share_gps}{`촬영 위치가 ${axN(pv.with_gps)}장에서 공유돼요`}{:else}{`촬영 위치는 공유하지 않아요 (${axN(pv.with_gps)}장에 위치가 있음)`}{/if}</li><li>{#if pv.allow_motion}{`모션\xB7라이브 포토 ${axN(pv.motion)}장은 재생돼요`}{:else}모션·라이브 포토는 재생하지 않아요{/if}</li></ul>{#if !pv.complete}<p
  class="ax-note ax-warn">폴더 권한을 아직 확인하는 중이라 숫자가 적을 수 있어요. 잠시 뒤 '다시 계산'을 눌러 주세요.</p>{/if}{#if msg}<p
  class="ax-err"
  role="alert">{msg}</p>{/if}<div
  class="ax-btns"><button
    type="button"
    class="ax-btn"
    onclick={cancel}>취소</button><button
    type="button"
    class="ax-btn"
    disabled={noFalse(busy)}
    onclick={reload}>다시 계산</button>{#if role === "owner"}<button
    type="button"
    class="ax-btn ax-pri"
    disabled={noFalse(busy || !pv.complete || pv.total === 0)}
    onclick={approve}>승인하고 공유</button>{:else}<button
    type="button"
    class="ax-btn ax-pri"
    onclick={onDone}>대기로 두기</button>{/if}</div>{:else}<p
  class="ax-note">불러오는 중…</p>{/if}{/if}{/snippet}


{#snippet chk(k, l, sub)}<label
  class="ax-chk"><input
    type="checkbox"
    checked={o[k]}
    onchange={(e) => setO({ ...o, [k]: e.target.checked })} /><span><b>{text(l)}</b>{#if sub}<small>{text(sub)}</small>{/if}</span></label>{/snippet}
<AxSheet title={step === 3
          ? "미리보기와 승인"
          : "공유 조건 추가"} onClose={step === 3 ? cancel : onClose} tall={true}  >{@render body()}</AxSheet>

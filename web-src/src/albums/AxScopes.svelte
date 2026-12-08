<script>
  // 폴더 조건 (0.87.7, 앱 ScopesScreen 과 같게): 조건 줄(승인 · 취소/철회) · 조건 추가(폴더 고르기, 스위치, 날짜·카메라, 태그) · 미리 보기 → 승인하고 공유
  import { axApi, axErr, axN } from "../lib/core/albums.js";
  import { sh } from "../lib/core/shared.js";
  import AxSheet from "./AxSheet.svelte";
  import Icon from "../ui/Icon.svelte";
  let { id, d, toast, onClose, reload } = $props();
  let folder = $state.raw(null), sub = $state(true), img = $state(true), vid = $state(true), motion = $state(false), gps = $state(false);
  let from = $state(""), to = $state(""), camera = $state(""), tag = $state(""), tags = $state.raw([]), busy = $state(false), pv = $state.raw(null);
  axApi("/api/tags").then((r) => (tags = r.tags || [])).catch(() => {});
  const owner = $derived(d.role === "owner");
  function run(p) { busy = true; return p.catch((e) => toast(axErr(e))).finally(() => (busy = false)); }
  const open = (sid) => axApi(`/api/albums/${id}/scopes/${sid}/preview`).then((p) => (pv = p));
  const day = (s, plus) => {
    if (!s.trim()) return null;
    if (!/^\d{4}-\d{2}-\d{2}$/.test(s.trim())) return undefined;
    const t = new Date(s.trim() + "T00:00:00").getTime();
    return isNaN(t) ? undefined : new Date(t + plus * 864e5).toISOString();
  };
  function create() {
    if (!folder) return toast("폴더를 골라 주세요");
    if (!img && !vid) return toast("사진이나 동영상 중 하나는 골라 주세요");
    const a = day(from, 0), b = day(to, 1);
    if (a === undefined || b === undefined) return toast("날짜는 2026-12-01 처럼 입력해 주세요");
    run(axApi(`/api/albums/${id}/scopes`, "POST", {
      folder_id: folder.id, include_subfolders: sub, media_types: [img && "image", vid && "video"].filter(Boolean),
      allow_motion: motion, share_gps: gps, camera: camera.trim() || null, tag: tag || null, date_from: a, date_to: b,
    }).then((r) => { reload(); return open(r.id); }));
  }
  function approve() {
    const p = pv; pv = null;
    run(axApi(`/api/albums/${id}/scopes/${p.scope_id}/approve`, "POST", { expected_total: p.total })
      .then(() => { toast("공유 조건을 승인했어요"); reload(true); })
      .catch((e) => { if (e.status === 409) { toast("그 사이 사진이 바뀌었어요. 다시 확인해 주세요"); return open(p.scope_id); } throw e; }));
  }
  const pick = () => sh.GxFt.pickFolder(folder && folder.id, (f) => (folder = f), { title: "조건에 쓸 폴더", use: "이 폴더 고르기" });
  const tagMenu = () => sh.GxFt.sheetMenu("", [["전체", "", () => (tag = "")]].concat(tags.map((t) => [t.name, "", () => (tag = t.name)])));
  const F = { folder: "M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z", open: "M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v1M3 7v10a2 2 0 0 0 2 2h13l3-8H7l-3 8" };
  const toggles = $derived([
    ["하위 폴더 포함", null, sub, (v) => (sub = v)], ["사진", null, img, (v) => (img = v)], ["동영상", null, vid, (v) => (vid = v)],
    ["모션·라이브 포토 재생 허용", "끄면 정지 사진으로만 보여요", motion, (v) => (motion = v)], ["촬영 위치 공유", "끄면 지도 위치를 숨겨요", gps, (v) => (gps = v)],
  ]);
</script>

<AxSheet title="폴더 조건" page={true} {onClose}>
  <p class="axs-n">조건에 맞는 사진이 앨범에 자동으로 들어와요. 새 조건은 승인하기 전에는 아무에게도 보이지 않아요.</p>
  {#each d.scopes || [] as s (s.id)}
    {@const ok = s.status === "approved"}
    <div class="axs-ln">
      <Icon d={F.folder} size={24} w={1.8} />
      <span class="axs-t"><b>{s.folder || "폴더 조건"}</b><small>{(ok ? "승인됨" : "대기") + (s.camera ? " · " + s.camera : "") + (s.tag ? " · #" + s.tag : "") + (s.approved_count != null ? ` · 승인 당시 ${axN(s.approved_count)}개` : "")}</small></span>
      {#if !ok && owner}<button type="button" class="pt-tb" disabled={busy} onclick={() => run(open(s.id))}>승인</button>{/if}
      {#if owner || !ok}<button type="button" class="pt-tb" disabled={busy} onclick={() => run(axApi(`/api/albums/${id}/scopes/${s.id}/revoke`, "POST").then(() => { toast(ok ? "철회했어요. 바로 보이지 않아요" : "취소했어요"); reload(true); }))}>{ok ? "철회" : "취소"}</button>{/if}
    </div>
  {/each}
  <h3 class="axs-h">조건 추가</h3>
  <button type="button" class="axs-ln axs-btn" onclick={pick}><Icon d={F.open} size={24} w={1.8} /><span class="axs-t"><b>{folder ? folder.path : "폴더 고르기"}</b></span></button>
  {#each toggles as [label, note, on, set] (label)}
    <button type="button" class="axs-ln axs-btn" role="switch" aria-checked={on} onclick={() => set(!on)}>
      <span class="axs-t"><b>{label}</b>{#if note}<small>{note}</small>{/if}</span>
      <span class={"gs-sw" + (on ? " on" : "")} aria-hidden="true"><span class="gs-sw-k"></span></span>
    </button>
  {/each}
  <div class="axs-f">
    <label class="pt-of"><input bind:value={from} placeholder=" " inputmode="numeric" /><span>시작일 (예: 2026-01-01, 비우면 전체)</span></label>
    <label class="pt-of"><input bind:value={to} placeholder=" " inputmode="numeric" /><span>종료일 (비우면 전체)</span></label>
    <label class="pt-of"><input bind:value={camera} placeholder=" " /><span>카메라 (예: iPhone 17 Pro, 비우면 전체)</span></label>
    <button type="button" class="pt-ob" onclick={tagMenu}>태그: {tag || "전체"}</button>
    <button type="button" class="axs-go" disabled={busy || !folder} onclick={create}>미리 보기</button>
  </div>
</AxSheet>
{#if pv}
  <AxSheet title={`${axN(pv.total)}개가 들어와요`} grab={true} onClose={() => (pv = null)}>
    <p class="axs-pv">{[
      `사진 ${axN(pv.images)} · 동영상 ${axN(pv.videos)} · 폴더 ${axN(pv.folders)}개`,
      pv.folder ? `폴더: ${pv.folder}${pv.include_subfolders ? " (하위 포함)" : ""}` : null,
      pv.share_gps ? `촬영 위치가 ${axN(pv.with_gps)}장에서 공유돼요` : "촬영 위치는 공유하지 않아요",
      pv.allow_motion ? `모션·라이브 포토 ${axN(pv.motion)}장은 재생돼요` : "모션·라이브 포토는 재생하지 않아요",
      pv.complete ? null : "아직 다 세지 못했어요. 잠시 뒤 다시 확인해 주세요.",
    ].filter(Boolean).join("\n")}</p>
    <div class="axs-pvb">
      <button type="button" class="pt-tb" onclick={() => (pv = null)}>대기로 두기</button>
      {#if owner}<button type="button" class="pt-tb" disabled={!pv.complete || !pv.total} onclick={approve}>승인하고 공유</button>{/if}
    </div>
  </AxSheet>
{/if}

<style>
  .axs-n { margin: 0; padding: 0 20px 8px; font-size: 13px; color: var(--bx-t2); }
  .axs-ln { display: flex; align-items: center; gap: 20px; width: 100%; min-height: 56px; padding: 8px 12px 8px 20px; color: var(--bx-t1); box-sizing: border-box; }
  .axs-ln :global(svg) { flex: none; color: var(--bx-t2); }
  .axs-btn { border: 0; background: none; font: inherit; text-align: left; cursor: pointer; padding-right: 20px; }
  .axs-t { flex: 1; display: flex; flex-direction: column; min-width: 0; }
  .axs-t b { font-size: 16px; font-weight: 400; }
  .axs-t small { font-size: 13px; color: var(--bx-t2); }
  .axs-h { margin: 16px 0 8px; padding: 0 20px; font-size: 14px; font-weight: 600; color: var(--bx-t1); }
  .axs-f { display: flex; flex-direction: column; gap: 8px; padding: 0 20px 24px; }
  .axs-go { height: 40px; border: 0; border-radius: 20px; background: var(--bx-blue); color: #fff; font: inherit; font-size: 14px; font-weight: 500; cursor: pointer; }
  .axs-go:disabled { opacity: .38; }
  .axs-pv { margin: 0 0 8px; white-space: pre-line; font-size: 14px; color: var(--bx-t2); line-height: 1.5; }
  .axs-pvb { display: flex; justify-content: flex-end; gap: 4px; }
  .pt-tb:disabled { opacity: .38; }
</style>

<script>
  // 멤버와 공유 (0.87.7, 앱 MembersScreen 과 같게): 멤버 줄 · 추가 대기 · 멤버 추가(계정 이름, 로그인한 적 있는 계정 줄, 보기만/편집자, 추가)
  import { axApi, axErr, AX_ROLE } from "../lib/core/albums.js";
  import { sh } from "../lib/core/shared.js";
  import AxSheet from "./AxSheet.svelte";
  import Icon from "../ui/Icon.svelte";
  let { id, d, toast, onClose, reload } = $props();
  let acct = $state(""), role = $state("viewer"), busy = $state(false), cand = $state.raw([]);
  const canAdd = $derived(d.role === "owner" || d.role === "editor");
  $effect(() => {
    d.members && d.invitations;
    if (canAdd) axApi(`/api/albums/${id}/members/candidates`).then((r) => (cand = r.accounts || [])).catch(() => (cand = []));
  });
  const names = $derived(cand.filter((a) => !acct.trim() || a.includes(acct.trim().toLowerCase())).slice(0, 20));
  const members = $derived(d.members || [{ account: d.owner, role: "owner", user_id: 0 }, { account: "나", role: d.role, user_id: -1 }]);
  function act(p, ok, after) {
    busy = true;
    p.then(() => { ok && toast(ok); after && after(); reload(); })
      .catch((e) => toast(e && e.status === 404 ? "이 갤러리에 로그인한 적이 없는 계정이에요" : axErr(e)))
      .finally(() => (busy = false));
  }
  const P = { person: "M12 12a4 4 0 1 0 0-8 4 4 0 0 0 0 8zM4 20a8 8 0 0 1 16 0", add: "M10 12a4 4 0 1 0 0-8 4 4 0 0 0 0 8zM2 20a8 8 0 0 1 14.5-4.6M19 14v6M16 17h6", rm: "M10 12a4 4 0 1 0 0-8 4 4 0 0 0 0 8zM2 20a8 8 0 0 1 16 0M16 9h6", clock: "M12 3a9 9 0 1 0 0 18 9 9 0 0 0 0-18zM12 7v5l3 2" };
</script>

<AxSheet title="멤버와 공유" page={true} {onClose}>
  {#each members as m (m.user_id + m.account)}
    <div class="axm-ln">
      <Icon d={P.person} size={24} w={1.8} />
      <span class="axm-t"><b>{m.account}</b><small>{AX_ROLE[m.role]}</small></span>
      {#if d.role === "owner" && m.role !== "owner"}
        <button type="button" class="pt-tb" disabled={busy} onclick={() => act(axApi(`/api/albums/${id}/members/${m.user_id}`, "PATCH", { role: m.role === "editor" ? "viewer" : "editor" }))}>{m.role === "editor" ? "보기만으로" : "편집 허용"}</button>
        <button type="button" class="ax-ib" aria-label="내보내기" onclick={() => sh.GxFt.sure("내보내기", `${m.account} 님을 이 앨범에서 내보내요. 바로 볼 수 없게 돼요.`, "내보내기", () => act(axApi(`/api/albums/${id}/members/${m.user_id}`, "DELETE"), "내보냈어요"))}><Icon d={P.rm} size={24} w={1.8} /></button>
      {/if}
    </div>
  {/each}
  {#if (d.invitations || []).length}<h3 class="axm-h">추가 대기 (처음 로그인하면 들어와요)</h3>{/if}
  {#each d.invitations || [] as i ("i" + i.id)}
    <div class="axm-ln">
      <Icon d={P.clock} size={24} w={1.8} />
      <span class="axm-t"><b>{i.account}</b><small>{AX_ROLE[i.role]}</small></span>
      {#if d.role === "owner"}<button type="button" class="pt-tb" onclick={() => act(axApi(`/api/albums/${id}/invitations/${i.id}`, "DELETE"))}>취소</button>{/if}
    </div>
  {/each}
  {#if canAdd}
    <h3 class="axm-h">멤버 추가</h3>
    <label class="pt-of axm-pad"><input value={acct} placeholder=" " autocapitalize="none" autocorrect="off" spellcheck="false" oninput={(e) => (acct = e.target.value)} /><span>계정 이름</span></label>
    {#each names as n (n)}
      <button type="button" class="axm-ln axm-btn" onclick={() => (acct = n)}>
        <Icon d={P.add} size={24} w={1.8} />
        <span class="axm-t"><b>{n}</b><small>눌러서 고르기</small></span>
      </button>
    {/each}
    <div class="pt-pills axm-pad axm-v">
      <button type="button" class={"pt-pill" + (role === "viewer" ? " on" : "")} onclick={() => (role = "viewer")}>보기만</button>
      <button type="button" class={"pt-pill" + (role === "editor" ? " on" : "")} onclick={() => (role = "editor")}>편집자</button>
    </div>
    <div class="axm-pad"><button type="button" class="axm-go" disabled={busy || !acct.trim()} onclick={() => act(axApi(`/api/albums/${id}/members`, "POST", { account: acct.trim(), role }), "멤버로 추가했어요", () => (acct = ""))}>추가</button></div>
    <p class="axm-n">이 갤러리에 로그인한 적이 있는 계정만 추가할 수 있어요.</p>
  {/if}
</AxSheet>

<style>
  .axm-ln { display: flex; align-items: center; gap: 20px; min-height: 64px; padding: 8px 12px 8px 20px; color: var(--bx-t1); box-sizing: border-box; }
  .axm-ln :global(svg) { flex: none; color: var(--bx-t2); }
  .axm-btn { width: 100%; border: 0; background: none; font: inherit; text-align: left; cursor: pointer; }
  .axm-t { flex: 1; display: flex; flex-direction: column; min-width: 0; }
  .axm-t b { font-size: 16px; font-weight: 400; }
  .axm-t small { font-size: 13px; color: var(--bx-t2); }
  .axm-h { margin: 16px 0 8px; padding: 0 20px; font-size: 14px; font-weight: 600; color: var(--bx-t1); }
  .axm-pad { margin-left: 20px; margin-right: 20px; }
  .axm-v { padding: 8px 0; }
  .axm-go { height: 40px; padding: 0 24px; border: 0; border-radius: 20px; background: var(--bx-blue); color: #fff; font: inherit; font-size: 14px; font-weight: 500; cursor: pointer; }
  .axm-go:disabled { opacity: .38; }
  .axm-n { margin: 0; padding: 20px; font-size: 12px; color: var(--bx-t2); }
</style>

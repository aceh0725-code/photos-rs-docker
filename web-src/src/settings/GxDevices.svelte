<script>
  import { untrack } from "svelte";
  import { text, noFalse } from "../lib/dom.js";
  import { axApi } from "../lib/core/albums.js";
  import { watch } from "../lib/hooks.svelte.js";
  import { sh } from "../lib/core/shared.js";
let { local = false } = $props();
let l = $state.raw(null);
const setL = (v) => { l = typeof v === "function" ? v(l) : v; };
let err = $state.raw(null);
const setErr = (v) => { err = typeof v === "function" ? v(err) : v; };
let busy = $state.raw(false);
const setBusy = (v) => { busy = typeof v === "function" ? v(busy) : v; };
const load = () =>
    axApi("/api/auth/sessions")
      .then((r) => {
        setL(r.sessions);
        setErr(null);
      })
      .catch(() =>
        setErr(
          "목록을 불러오지 못했어요",
        ),
      );
watch(() => [], () => {
    load();
    // 비밀번호를 바꾸면 다른 기기가 로그아웃된다: 목록을 다시 받는다
    window.addEventListener("gx:sessions", load);
    return () => window.removeEventListener("gx:sessions", load);
  });


const out = (id) => {
    setBusy(true);
    axApi(
      id ? `/api/auth/sessions/${id}` : "/api/auth/sessions/revoke-others",
      id ? "DELETE" : "POST",
    )
      .then(load)
      .catch(() =>
        setErr("로그아웃하지 못했어요"),
      )
      .finally(() => setBusy(false));
  };

// 기기 이름 바꾸기 (예: "문스의 갤럭시 S26 울트라"). 0.87.7 (앱과 같게): 앱과 같은 이름 창 "기기 이름 · 바꾸기"
const rename = (s) => {
    sh.GxFt && sh.GxFt.ask("기기 이름", s.device, (v) => {
      setBusy(true);
      axApi("/api/auth/sessions/device", "POST", { id: s.id, name: v })
        .then(load)
        .catch(() => setErr("이름을 바꾸지 못했어요"))
        .finally(() => setBusy(false));
    }, "바꾸기");
  };
const fmt = (s) =>
    new Date(s).toLocaleString("ko-KR", {
      month: "numeric",
      day: "numeric",
      hour: "numeric",
      minute: "2-digit",
    });
</script>


<!-- 0.87.7 (앱 DevicesPart 와 같게): 기기 아이콘 · 이름 · 설명, 오른쪽에 이름 바꾸기 ✏ 와 로그아웃 아이콘 -->
{#if err}<div class="gs-row"><span class="gs-sm">{text(err)}</span><button type="button" class="gs-act" onclick={load}>다시 시도</button></div>
{:else if l == null}<div class="gs-note">불러오는 중…</div>
{:else}{#each l as s (s.id)}<div class="gd-ln"><span class="gd-i"><svg viewBox="0 0 24 24" width="24" height="24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M4 6h12v9H4zM2 18h16M18 9h4v9h-4z" /></svg></span><span class="gx-col"><span class="gd-t">{s.device + (s.current ? " (이 기기)" : "")}</span><span class="gd-s">{`${s.model || s.named ? s.browser + " · " : ""}${s.ip || "-"} · 마지막 사용 ${fmt(s.last_seen_at)}`}</span></span><button type="button" class="gd-b" aria-label="기기 이름 바꾸기" disabled={noFalse(busy)} onclick={() => rename(s)}><svg viewBox="0 0 24 24" width="24" height="24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M4 20h4L19 9l-4-4L4 16v4zM13.5 6.5l4 4" /></svg></button>{#if !s.current}<button type="button" class="gd-b" aria-label="로그아웃" disabled={noFalse(busy)} onclick={() => out(s.id)}><svg viewBox="0 0 24 24" width="24" height="24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M15 4h4v16h-4M10 8l-4 4 4 4M6 12h10" /></svg></button>{/if}</div>{/each}
  {#if l.length > 1}<button type="button" class="gd-ln gd-all" disabled={noFalse(busy)} onclick={() => sh.GxFt && sh.GxFt.sure("모두 로그아웃", "다른 모든 기기에서 로그아웃할까요?", "로그아웃", () => out(null))}><span class="gd-i"><svg viewBox="0 0 24 24" width="24" height="24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M7 2h8a2 2 0 0 1 2 2v6M17 20a2 2 0 0 1-2 2H7a2 2 0 0 1-2-2V4M14 14l6 6M20 14l-6 6" /></svg></span><span class="gd-t">다른 기기 모두 로그아웃</span></button>{/if}
{/if}
<p class="gd-note">{local ? "처음 보는 기기가 있으면 바로 로그아웃하고 비밀번호를 바꾸세요." : "처음 보는 기기가 있으면 바로 로그아웃하고 DSM 비밀번호를 바꾸세요."}</p>

<style>
  .gd-ln { display: flex; align-items: center; gap: 20px; width: 100%; min-height: 64px; padding: 8px 0 8px 8px; border: 0; background: none; color: var(--bx-t1); font: inherit; text-align: left; }
  .gd-all { cursor: pointer; }
  .gd-i { flex: none; display: flex; color: var(--bx-t2); }
  .gd-ln .gx-col { flex: 1; min-width: 0; }
  .gd-t { font-size: 16px; }
  .gd-s { font-size: 13px; color: var(--bx-t2); }
  .gd-b { flex: none; display: grid; place-items: center; width: 44px; height: 44px; border: 0; border-radius: 50%; background: none; color: var(--bx-t1); cursor: pointer; }
  .gd-b:active { background: var(--bx-line); }
  .gd-note { margin: 0; padding: 20px 4px; font-size: 12px; color: var(--bx-t2); }
</style>

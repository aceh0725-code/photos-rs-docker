<script>
  import { untrack } from "svelte";
  import { text, noFalse } from "../lib/dom.js";
  import { axApi } from "../lib/core/albums.js";
  import { watch } from "../lib/hooks.svelte.js";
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

// 기기 이름 바꾸기 (예: "문스의 갤럭시 S26 울트라"). 비우면 자동 이름으로 돌아간다.
const rename = (s) => {
    const v = prompt("이 기기의 이름 (비우면 자동 이름)", s.named ? s.device : s.device);
    if (v == null) return;
    setBusy(true);
    axApi("/api/auth/sessions/device", "POST", { id: s.id, name: v.trim() })
      .then(load)
      .catch(() => setErr("이름을 바꾸지 못했어요"))
      .finally(() => setBusy(false));
  };
const fmt = (s) =>
    new Date(s).toLocaleString("ko-KR", {
      month: "numeric",
      day: "numeric",
      hour: "numeric",
      minute: "2-digit",
    });
</script>


<div
  class="gs-rows">{#if err}<div
    class="gs-row"><span
      class="gs-sm">{text(err)}</span><button
      type="button"
      class="gs-act"
      onclick={load}>다시 시도</button></div>{:else if l == null}<div
    class="gs-row"><span
      class="gs-sm">불러오는 중</span></div>{:else}{#each l as s (s.id)}<div
  class="gs-row"><div
    class="gx-col"><span
      class="gs-k">{s.device + (s.current ? " (이 기기)" : "")}</span><span
      class="gs-sm">{`${s.model || s.named ? s.browser + " \xB7 " : ""}${s.ip || "-"} \xB7 마지막 사용 ${fmt(s.last_seen_at)}`}</span></div><button
    type="button"
    class="gs-ico"
    title="이름 바꾸기"
    aria-label="기기 이름 바꾸기"
    disabled={noFalse(busy)}
    onclick={() => rename(s)}><svg
      viewBox="0 0 24 24"
      width="18"
      height="18"
      fill="none"
      stroke="currentColor"
      stroke-width="1.9"
      stroke-linecap="round"
      stroke-linejoin="round"
      aria-hidden="true"><path
        d="M4 20h4L19 9l-4-4L4 16v4zM13.5 6.5l4 4"></path></svg></button>{#if s.current}{:else}<button
    type="button"
    class="gs-act"
    disabled={noFalse(busy)}
    onclick={() => out(s.id)}>로그아웃</button>{/if}</div>{/each}{#if l.length > 1}{#key "all"}<div
    class="gs-row"><span
      class="gs-k">다른 기기 모두 로그아웃</span><button
      type="button"
      class="gs-act"
      disabled={noFalse(busy)}
      onclick={() =>
                          confirm(
                            "다른 모든 기기에서 로그아웃할까요?",
                          ) && out(null)}>모두 로그아웃</button></div>{/key}{/if}{/if}</div><div
  class="gs-hint">{local ? "처음 보는 기기가 있으면 바로 로그아웃하고 비밀번호를 바꾸세요." : "처음 보는 기기가 있으면 바로 로그아웃하고 DSM 비밀번호를 바꾸세요."}</div>

<script>
  // 0.81.0: 보이는 폴더. 프로필의 전체/개인/공유 고르기를 대신해, 연결된 폴더(소스)마다 사진 목록에 보일지 정한다.
  // 저장은 이 기기의 gx.scope 하나: 모두 켜면 "all", 일부만 켜면 "keys:키,키" (서버 config::scope_keys 가 읽는다).
  import { sh } from "../lib/core/shared.js";
  import Icon from "../ui/Icon.svelte";
  import { apiFetch } from "../lib/core/net.js";
  import { gxScope, gxScopeSet } from "../lib/core/session.js";
  import { fxPlace } from "../lib/core/folders.js";

  let secs = $state.raw(null);
  let err = $state(false);
  let msg = $state("");
  let cur = $state(gxScope());

  apiFetch("/api/folders?scope=all")
    .then((r) => (secs = (r.sections || []).map((x) => ({ key: x.key, kind: x.kind, place: x.place, path: x.path_label || x.label, label: x.label }))))
    .catch(() => (err = true));

  // 지금 범위를 켜진 키 목록으로 (예전 personal/shared 값도 그대로 보여 준다)
  const onKeys = $derived.by(() => {
    if (!secs) return new Set();
    const all = secs.map((x) => x.key);
    if (cur.indexOf("keys:") === 0) return new Set(cur.slice(5).split(",").filter((k) => all.includes(k)));
    if (cur === "personal") return new Set(secs.filter((x) => x.kind !== "shared").map((x) => x.key));
    if (cur === "shared") return new Set(secs.filter((x) => x.kind === "shared").map((x) => x.key));
    return new Set(all);
  });

  function flip(k) {
    const on = new Set(onKeys);
    if (on.has(k)) {
      if (on.size <= 1) {
        msg = "폴더를 하나는 켜 두어야 해요";
        setTimeout(() => (msg = ""), 2200);
        return;
      }
      on.delete(k);
    } else on.add(k);
    const v = on.size === secs.length ? "all" : "keys:" + secs.map((x) => x.key).filter((x) => on.has(x)).join(",");
    cur = v;
    if (sh.gxSetScope) sh.gxSetScope(v);
    else gxScopeSet(v);
  }
</script>

<div class="gs-sec"><span>사진 목록에 보일 폴더</span></div>
<div class="gs-rows">
  {#if err && !secs}<div class="gs-row"><span class="gs-sm">폴더 목록을 불러오지 못했어요</span></div>
  {:else if !secs}<div class="gs-row"><span class="gs-sm">불러오는 중</span></div>
  {:else if !secs.length}<div class="gs-row"><span class="gs-sm">연결된 폴더가 없어요</span></div>
  {:else}{#each secs as x (x.key)}<div class="gs-row gs-shw">
      <span class="gs-shw-i"><Icon d={fxPlace(x).icon} size={20} /></span>
      <div class="gx-col"><span class="gs-k">{x.path}</span><span class="gs-sm">{fxPlace(x).sub}</span></div>
      <button type="button" class={"gs-sw" + (onKeys.has(x.key) ? " on" : "")} role="switch" aria-checked={onKeys.has(x.key)} aria-label={x.path + " 보이기"} onclick={() => flip(x.key)}><span class="gs-sw-k" aria-hidden="true"></span></button>
    </div>{/each}{/if}
</div>
{#if msg}<div class="gs-hint" role="status">{msg}</div>{/if}
<div class="gs-hint">끈 폴더는 사진·폴더·지도·기록·검색 화면에서 보이지 않아요. 파일이 지워지는 것은 아니고, 다시 켜면 그대로 보여요. 이 고르기는 이 기기에만 저장돼요.</div>

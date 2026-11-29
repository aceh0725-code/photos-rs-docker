<script>
  import { untrack } from "svelte";
  import { text } from "../lib/dom.js";
  import { watch } from "../lib/hooks.svelte.js";
let { cq, onBack } = $props();
</script>


<div
  class="mx-cq-bar"><button
    type="button"
    onclick={onBack}
    aria-label="나의 발자취 목록으로">‹ 목록</button><span><b>{text(cq.sel.name)}</b>{` \xB7 ${cq.sel.yy ? cq.sel.yy + "년 " : ""}사진 ${Number(cq.sel.n).toLocaleString("ko-KR")}장`}</span></div>

<script>
  import Icon from "../ui/Icon.svelte";
  import { untrack } from "svelte";
  import { sheetCloseOnBack, watch } from "../lib/hooks.svelte.js";
// page: 앱처럼 화면 가득 "← 제목" 화면 (0.87.7, 멤버와 공유 · 폴더 조건)
// grab: 앱의 아래 시트처럼 손잡이 + 큰 제목, 닫기(✕) 없음
let { title, onClose, children, tall, form, full, page, grab } = $props();
sheetCloseOnBack(() => (onClose)());

</script>


{#if page}<div
  class="ax-page"
  role="dialog"
  aria-label={title}><div
    class="ax-pg-h"><button
      type="button"
      class="ax-ib"
      aria-label="뒤로"
      onclick={onClose}><Icon d="M19 12H5M12 19l-7-7 7-7" size={24} w={2} /></button><b>{title}</b></div><div
    class="ax-pg-b">{@render children?.()}</div></div>{:else}<div
  class={"ax-layer" + (form ? " ax-form" : "") + (full ? " ax-full" : "")}><div
    class="ax-scrim"
    onclick={onClose}></div><div
    class={"ax-sheet" + (tall ? " ax-tall" : "") + (grab ? " ax-grab" : "")}
    role="dialog"
    aria-label={title}><div
      class="ax-sh-h"><b>{#if typeof title === "function"}{@render title()}{:else}{title}{/if}</b>{#if !grab}<button
        type="button"
        class="ax-ib"
        aria-label="닫기"
        onclick={onClose}><Icon k="x" /></button>{/if}</div><div
      class="ax-sh-b">{@render children?.()}</div></div></div>{/if}

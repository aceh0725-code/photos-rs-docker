<script>
  import Icon from "../ui/Icon.svelte";
  import { untrack } from "svelte";
  import { sheetCloseOnBack, watch } from "../lib/hooks.svelte.js";
let { title, onClose, children, tall, form, full } = $props();
sheetCloseOnBack(() => (onClose)());

</script>


<div
  class={"ax-layer" + (form ? " ax-form" : "") + (full ? " ax-full" : "")}><div
    class="ax-scrim"
    onclick={onClose}></div><div
    class={"ax-sheet" + (tall ? " ax-tall" : "")}
    role="dialog"
    aria-label={title}><div
      class="ax-sh-h"><b>{#if typeof title === "function"}{@render title()}{:else}{title}{/if}</b><button
        type="button"
        class="ax-ib"
        aria-label="닫기"
        onclick={onClose}><Icon k="x" /></button></div><div
      class="ax-sh-b">{@render children?.()}</div></div></div>

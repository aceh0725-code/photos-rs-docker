<script>
  import { untrack } from "svelte";
  import { text } from "../lib/dom.js";
  import { watch } from "../lib/hooks.svelte.js";
  import gxIp from "../ui/Thumb.svelte";
let {
  id,
  name,
  cover,
  icon,
  lines,
  list,
  label,
  onClick,
  onPointerDown,
  cls = "",
} = $props();
const C_gxIp = gxIp;
</script>


<button
  type="button"
  class={"fx-card" + (list ? " fx-row" : "") + (cls ? " " + cls : "")}
  data-fxid={id}
  onclick={onClick}
  onpointerdown={onPointerDown}
  aria-label={label}><span
    class="fx-cov">{#if cover}<C_gxIp item={{
              id: cover.id,
              type: "image",
              ver: cover.ver,
              placeholder: cover.placeholder,
            }} size={list ? 160 : 480} compact={!!list} />{:else}<span
      class="fx-ficon">{#if typeof icon === "function"}{@render icon()}{:else}{icon}{/if}</span>{/if}</span><span
    class="fx-meta"><b
      class="fx-name">{#if typeof name === "function"}{@render name()}{:else}{name}{/if}</b>{#each lines
        .filter((l) => l && l.t) as l, i (i)}<span
      class={"fx-sub" + (l.all ? " fx-all" : "")}>{text(l.t)}</span>{/each}</span></button>

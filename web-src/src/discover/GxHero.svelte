<script>
  import { sh } from "../lib/core/shared.js";
  import { untrack } from "svelte";
  import { attachRef } from "../lib/dom.js";
  import { watch } from "../lib/hooks.svelte.js";
  import gxIp from "../ui/Thumb.svelte";
  import RcPlace from "../discover/RcPlace.svelte";
let { cover, kicker, title, sub, geo, from, onDone, tall } = $props();
const ref = { current: null };
watch(() => [], () => {
    onDone && onDone();
  });
// 0.69.2: 대표는 사진만 보여 준다 (동영상·라이브 포토를 재생하지 않는다)
const C_gxIp = gxIp;
</script>


<div
  {@attach attachRef(ref)}
  class={"rc-hero" + (tall ? " rc-hero-tall" : "")}><div
    class="rc-hero-i">{#if cover}<C_gxIp item={cover} size={480} hi={true} />{/if}{#if cover}<img
      class="rc-hero-big"
      src={`/api/assets/${cover.id}/mid`}
      alt=""
      decoding="async"
      draggable="false"
      onload={(e) => e.currentTarget.classList.add("rc-ok")} />{/if}</div><div
    class="rc-hero-sh"
    aria-hidden="true"></div><div
    class="rc-hero-t">{#if kicker}<small
      class="rc-hero-k">{#if typeof kicker === "function"}{@render kicker()}{:else}{kicker}{/if}</small>{/if}<b
      class="rc-hero-h">{#if typeof title === "function"}{@render title()}{:else}{title}{/if}</b>{#if sub}<span
      class="rc-hero-s">{#if typeof sub === "function"}{@render sub()}{:else}{sub}{/if}</span>{/if}{#if geo}<RcPlace {geo} cls="rc-place rc-place-h" />{/if}</div></div>

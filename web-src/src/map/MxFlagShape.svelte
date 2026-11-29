<script>
  import { untrack } from "svelte";
  import { noFalse } from "../lib/dom.js";
  import { gxCjLoad, gxShapeOf, gxCjShapeCache, gxFlagBox } from "../lib/core/map-cq.js";
  import { watch } from "../lib/hooks.svelte.js";
let { id, fu } = $props();
let s = $state.raw((() => gxCjShapeCache.get(id) || null)());
const setS = (v) => { s = typeof v === "function" ? v(s) : v; };
watch(() => [id], () => {
    if (s) return;
    let dead = false;
    gxCjLoad().then((m) => {
      if (dead || !m) return;
      const g = m.get(id),
        shape = g && gxShapeOf(g);
      if (shape) {
        gxCjShapeCache.set(id, shape);
        setS(shape);
      }
    });
    return () => {
      dead = true;
    };
  });


const cid = $derived("mxs" + id);
</script>


{#if !s}<img
  src={noFalse(fu)}
  alt=""
  decoding="async"
  loading="lazy"
  draggable="false" />{:else}<svg
  class="mx-shape"
  viewBox={noFalse(s.vb)}
  preserveAspectRatio="xMidYMid meet"
  aria-hidden="true"><defs><clipPath
      id={noFalse(cid)}><path
        d={noFalse(s.d)}></path></clipPath></defs><g
    clip-path={`url(#${cid})`}><image
        href={fu} {...gxFlagBox(s)}
        preserveAspectRatio="none"
        decoding="async"
        loading="lazy"></image></g><path
    d={noFalse(s.d)}
    fill="none"
    stroke="rgba(255,255,255,.55)"
    stroke-width="1.2"
    vector-effect="non-scaling-stroke"
    stroke-linejoin="round"></path></svg>{/if}

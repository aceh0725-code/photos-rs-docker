<script>
  import { untrack } from "svelte";
  import { text, styleStr } from "../lib/dom.js";
  import { RC_MSG } from "../lib/core/discover.js";
  import { watch } from "../lib/hooks.svelte.js";
let i = $state.raw((() => Math.floor(Math.random() * RC_MSG.length))());
const setI = (v) => { i = typeof v === "function" ? v(i) : v; };
watch(() => [], () => {
    const t = setInterval(() => setI((x) => (x + 1) % RC_MSG.length), 1500);
    return () => clearInterval(t);
  });

</script>


<div><p
    class="rc-msg"
    role="status"><i
      class="rc-dot"></i>{text(RC_MSG[i])}</p><div
    class="rc-grid">{#each ["w", "n", "n", "t", "n", "w", "n", "t"] as v, k (k)}<i
      class={"rc-tile rc-sk rc-v-" + v}
      style={styleStr({ animationDelay: k * 90 + "ms" })}></i>{/each}</div></div>

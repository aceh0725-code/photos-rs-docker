<script>
  import { sh } from "../lib/core/shared.js";
  import EmptyArt from "../ui/EmptyArt.svelte";
  import { untrack } from "svelte";
  import { text } from "../lib/dom.js";
  import { axApi } from "../lib/core/albums.js";
  import { watch, closeOnBack } from "../lib/hooks.svelte.js";
  import GxFavs from "../ui/GxFavs.svelte";
let { tz, top = 0, sel0 = null } = $props();
closeOnBack(() => sel != null && sel0 == null, () => setSel(null));
let list = $state.raw(null);
const setList = (v) => { list = typeof v === "function" ? v(list) : v; };
let sel = $state.raw(untrack(() => sel0));
const setSel = (v) => { sel = typeof v === "function" ? v(sel) : v; };
let n = $state.raw(0);
const setN = (v) => { n = typeof v === "function" ? v(n) : v; };
watch(() => [sel, n], () => {
    if (sel != null) return;
    axApi("/api/tags")
      .then((r) => setList(r.tags))
      .catch(() => setList([]));
  });
</script>


{#if sel != null}<div
  class="fv-wrap tg-wrap" style={`padding-top:${top}px`}><div
    class="tg-bar"><button
      type="button"
      class="bx-chip"
      onclick={() =>
              sh.GxFt && sh.GxFt.renameTag(sel, (v) => setSel(v))}>이름 바꾸기</button><button
      type="button"
      class="bx-chip"
      onclick={() =>
              sh.GxFt && sh.GxFt.deleteTag(sel, () => setSel(null))}>지우기</button></div><div
    class="fv-wrap">{#key sel}<GxFavs inline={true} {tz} src={"/api/tags/items?name=" + encodeURIComponent(sel) + "&"} title={"#" + sel} />{/key}</div></div>{:else}<div
  class="fv-wrap tg-wrap" style={`padding-top:${top + 6}px`}>{#if list == null}<div
    class="fx-msg"><p
      class="ax-note">불러오는 중…</p></div>{:else if !list.length}<EmptyArt kind="tag" text="태그가 없어요" />{:else}<div
    class="tg-list">{#each list as t (t.name)}<button
      type="button"
      class="bx-chip"
      onclick={() => setSel(t.name)}>{text("#" + t.name)}<small>{text(t.count)}</small></button>{/each}</div>{/if}</div>{/if}

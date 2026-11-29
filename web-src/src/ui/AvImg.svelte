<script>
  // 아바타 안에 깔리는 프로필 사진. 사진이 없으면(404) 스스로 사라지고 글자가 보인다.
  import { av, avatarUrl } from "../lib/avatar.svelte.js";
</script>

{#if av.has}<img class="gx-avimg" src={avatarUrl()} alt="" draggable="false" onerror={() => (av.has = false)} />{/if}

<script>
  // 그리드 위에 놓는 대표(히어로) 블록 공통 모듈 (0.69.2). 앨범 상세와 기록 상세가 같이 쓴다.
  //  - 아래 간격은 그리드 사진 사이 간격(GRID_GAP)과 같다
  //  - 대표는 사진만 보여 준다 (동영상·라이브 포토도 재생하지 않는다)
  //  - bleed: 바깥 패딩(좌우 12/24px)을 뚫고 화면 끝까지 (앨범 상세)
  import { attachRef } from "../lib/dom.js";
  import { GRID_GAP } from "../lib/core/grid.js";
  import GxHero from "../discover/GxHero.svelte";
  let { boxRef = null, bleed = false, overlay = null, cover, kicker, title, sub, geo, from, tall } = $props();
</script>

<div {@attach attachRef(boxRef)} class={"rc-herobox hb" + (bleed ? " hb-bleed" : "")} style={`--hb-gap:${GRID_GAP}px`}>
  {#if overlay}{@render overlay()}{/if}
  <GxHero {cover} {kicker} {title} {sub} {geo} {from} {tall} />
</div>

<script>
  // 0.83.0 설정 > 업로드: 올리기 화면에 있던 두 선택을 옮겨 왔다 (사용자 요청). 이 기기에만 저장한다.
  import { upPref, upPrefSet, UP_LIVE, UP_SKIP } from "../lib/core/upprefs.js";

  const ROWS = [
    [UP_LIVE, "라이브 포토로 저장", "모션 포토(HEIC·JPEG)를 아이폰 라이브 포토(사진 + MOV)로 바꿔 저장해요. 원본 모션 포토는 남지 않아요."],
    [UP_SKIP, "이미 있는 파일은 건너뛰기", "올릴 위치에 이름과 크기가 같은 파일이 있으면 올리지 않아요."],
  ];
  let on = $state.raw(Object.fromEntries(ROWS.map(([k]) => [k, upPref(k)])));
  function flip(k) {
    upPrefSet(k, !on[k]);
    on = { ...on, [k]: !on[k] };
  }
</script>

<div class="gs-sec"><span>사진 올리기</span></div>
<div class="gs-rows">
  {#each ROWS as [k, title, desc] (k)}<div class="gs-row gs-up">
      <div class="gx-col"><span class="gs-k">{title}</span><span class="gs-sm">{desc}</span></div>
      <button type="button" class={"gs-sw" + (on[k] ? " on" : "")} role="switch" aria-checked={on[k]} aria-label={title} onclick={() => flip(k)}><span class="gs-sw-k" aria-hidden="true"></span></button>
    </div>{/each}
</div>
<div class="gs-hint">이 설정은 이 기기에만 저장돼요.</div>

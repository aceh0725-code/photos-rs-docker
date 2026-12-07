<script>
  // 0.86.3: 목록 화면의 "불러오는 중" 대신 보이는 자리표시. card = 앨범 칸, row = 폴더·태그 줄.
  let { kind = "row", n = 8 } = $props();
</script>

<div class={"pt-skl pt-skl-" + kind} role="status" aria-busy="true" aria-label="불러오는 중">
  {#each { length: n } as _}<div class="pt-skl-i"><i class="gx-skel pt-skl-a"></i><i class="gx-skel pt-skl-t"></i></div>{/each}
</div>

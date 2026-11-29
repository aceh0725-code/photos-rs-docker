<script>
  let { top } = $props();
</script>

<div class="gx-skgrid" aria-busy="true" style:padding-top="{top}px">
  {#each { length: 72 } as _}<i class="gx-sk"></i>{/each}
</div>

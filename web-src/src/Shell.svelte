<script>
  // Placeholder shown while the session check runs.
  import Skel from "./ui/Skel.svelte";
  import NavTabs from "./ui/NavTabs.svelte";
</script>

<div class="flex h-full flex-col gx-root">
  <header class="gx-header z-20"><div class="gx-brand"><h1 class="gx-title">타임라인</h1></div></header>
  <div class="relative min-h-0 flex-1"><Skel top={64} /></div>
  <NavTabs />
</div>

<script>
  // Renders children at the end of <body>, like the old createPortal.
  import { mount, unmount } from "svelte";
  import PortalInner from "./PortalInner.svelte";
  let { children } = $props();
  $effect(() => {
    const app = mount(PortalInner, { target: document.body, props: { children } });
    return () => unmount(app);
  });
</script>

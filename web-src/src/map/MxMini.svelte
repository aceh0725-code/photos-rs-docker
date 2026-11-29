<script>
  // Small non-interactive map tile in the info sheet.
  import { untrack } from "svelte";
  import { mxPal, mxDark, mxStyleOnline, mxStyleOffline } from "../lib/core/map-style.js";
  import { mxPinEl } from "../lib/core/map-sheet.js";
  import { mxLoadLib, mxConfig, MX } from "../lib/core/map-core.js";
  let { lat, lon, onOpen, wait } = $props();
  let box = $state(null),
    st = $state("load");
  // 시트가 다시 그려질 때 props 묶음이 새로 와도 값이 같으면 지도를 다시 만들지 않는다 (열 때 깜빡임)
  const LA = $derived(lat),
    LO = $derived(lon),
    WT = $derived(wait);
  $effect(() => {
    const el = box,
      la = LA,
      lo = LO,
      wt = WT;
    if (!el) return;
    let alive = true,
      map = null,
      tm = 0,
      fell = false,
      loaded = false,
      mk = null,
      gl = null;
    const P = untrack(() => mxPal(mxDark()));
    const pin = () => {
      if (!map) return;
      if (!mk) mk = new gl.Marker({ element: mxPinEl(P.sel), anchor: "bottom" }).setLngLat([lo, la]).addTo(map);
    };
    new Promise((r) => setTimeout(r, wt == null ? 520 : wt))
      .then(() => (alive ? Promise.all([mxLoadLib(), mxConfig()]) : null))
      .then((r) => {
        if (!r || !alive) return;
        const [g, cfg] = r;
        gl = g;
        const online = !!(cfg.tiles && cfg.glyphs);
        map = new g.Map({
          container: el,
          style: online ? mxStyleOnline(cfg, P) : mxStyleOffline(P),
          center: [lo, la],
          zoom: online ? 13 : 5,
          interactive: false,
          attributionControl: false,
          fadeDuration: 0,
          dragRotate: false,
          maxTileCacheSize: 20,
          refreshExpiredTiles: false,
          localIdeographFontFamily: '"Noto Sans KR","Apple SD Gothic Neo","Malgun Gothic",sans-serif',
        });
        map.addControl(new g.AttributionControl({ compact: true }), "top-right");
        map.on("style.load", pin);
        const gxFold = () => {
          try {
            const a = el.querySelector(".maplibregl-ctrl-attrib");
            if (a) {
              a.classList.remove("maplibregl-compact-show");
              a.removeAttribute("open");
              if (!a.__gxs) {
                a.__gxs = 1;
                a.addEventListener("click", (ev) => ev.stopPropagation());
                a.addEventListener("pointerdown", (ev) => ev.stopPropagation());
              }
            }
          } catch { /* 의도: 이미 정리됐거나 정리 중 오류는 무시 */ }
        };
        gxFold();
        map.on("load", () => {
          loaded = true;
          pin();
          st = "ok";
          clearTimeout(tm);
          gxFold();
          setTimeout(gxFold, 300);
        });
        const toOff = () => {
          if (fell || !map || !online) return;
          fell = true;
          clearTimeout(tm);
          map.setStyle(mxStyleOffline(P), { diff: false });
          map.jumpTo({ center: [lo, la], zoom: 5 });
        };
        map.on("error", (e) => {
          if (e && (e.sourceId === "omt" || /tiles|fonts|glyph|planet/i.test(String((e.error && e.error.message) || "")))) toOff();
        });
        tm = setTimeout(() => {
          if (!loaded) toOff();
        }, MX.baseTimeout);
      })
      .catch(() => alive && (st = "error"));
    return () => {
      alive = false;
      clearTimeout(tm);
      try {
        map && map.remove();
      } catch { /* 의도: 이미 정리됐거나 정리 중 오류는 무시 */ }
    };
  });
</script>

<div class="mx-mini" role="button" tabindex="0" aria-label="지도에서 보기" onclick={onOpen} onkeydown={(e) => (e.key === "Enter" || e.key === " ") && onOpen && onOpen()}>
  <div bind:this={box} class="mx-mini-map"></div>
  {#if st === "error"}<p class="mx-mini-err">지도를 불러오지 못했어요</p>{/if}
</div>

<script>
  import { untrack } from "svelte";
  import { text, attachRef } from "../lib/dom.js";
  import { mxFlagUrl } from "../lib/core/map-country.js";
  import { mxPct, mxCqDay, mxCqCover } from "../lib/core/map-cq.js";
  import { watch } from "../lib/hooks.svelte.js";
  import MxFlagShape from "../map/MxFlagShape.svelte";
let { it, gy, yy, lvd, tz, on, wide, onGo } = $props();
const ref = { current: null };
let cv = $state.raw(null);
const setCv = (v) => { cv = typeof v === "function" ? v(cv) : v; };
watch(() => [it.key, it.kr], () => {
    const el = ref.current;
    if (!el || cv || wide) return void 0;
    let dead = false;
    const go = () =>
      mxCqCover((it.kr ? "k" : "c") + it.key, it.lat, it.lon, lvd).then((c) => {
        if (!dead && c) setCv(c);
      });
    if (typeof IntersectionObserver !== "function") {
      go();
      return () => {
        dead = true;
      };
    }
    const io2 = new IntersectionObserver(
      (es) => {
        if (es.some((e) => e.isIntersecting)) {
          io2.disconnect();
          go();
        }
      },
      { rootMargin: "240px" },
    );
    io2.observe(el);
    return () => {
      dead = true;
      io2.disconnect();
    };
  });


const nn = $derived(yy && it.yn && !it.ynb
        ? it.yn[Math.min(30, Math.max(0, yy - 2e3))] || 0
        : it.n);

const fy = $derived(it.t0 ? parseInt(mxCqDay(it.t0, tz, { year: "numeric" })) : 0);

const d = $derived(it.t0 ? mxCqDay(it.t0, tz, { month: "long", day: "numeric" }) : "");
</script>


{#if wide && !it.kr}{@const fu = mxFlagUrl(it.id)}<button
  {@attach attachRef(ref)}
  type="button"
  data-cqid={String(it.id)}
  class={"mx-cc mx-cc-w mx-fl mx-fs" + (on ? " mx-cc-on" : "")}
  onclick={() => onGo({ ...it, yy })}>{#if fu}<MxFlagShape id={it.id} {fu} />{:else}<i
    class="mx-cc-ph"
    aria-hidden="true"></i>{/if}<span
    class="mx-cc-n">{`${Number(nn).toLocaleString("ko-KR")}장`}</span><span
    class="mx-cc-t"><b>{text(it.name)}</b><small>{[
            it.k > 0 && `도시 ${it.k}곳`,
            it.pct != null && `발자취 ${mxPct(it.pct)}`,
            d && `처음 ${d}`,
          ]
            .filter(Boolean)
            .join(" \xB7 ")}</small></span></button>{:else}<button
  {@attach attachRef(ref)}
  type="button"
  data-cqid={String(it.id)}
  class={"mx-cc" + (wide ? " mx-cc-w" : "") + (on ? " mx-cc-on" : "")}
  onclick={() => onGo({ ...it, yy })}>{#if cv}<img
    src={`/api/assets/${cv.id}/thumbnail?size=480&v=1`}
    alt=""
    decoding="async" />{:else}<i
    class="mx-cc-ph"
    aria-hidden="true"></i>{/if}<span
    class="mx-cc-n">{`${Number(nn).toLocaleString("ko-KR")}장`}</span><span
    class="mx-cc-t"><b>{text(it.name)}</b><small>{[
          it.kr && it.parent,
          it.k > 0 && `도시 ${it.k}곳`,
          d && `처음 ${d}`,
        ]
          .filter(Boolean)
          .join(" \xB7 ")}</small></span></button>{/if}

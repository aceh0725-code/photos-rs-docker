<script>
  import { untrack } from "svelte";
  import { text, styleStr, attachRef } from "../lib/dom.js";
  import { GXS } from "../lib/core/scrub.js";
  import { watch } from "../lib/hooks.svelte.js";
let { scRef, labelAt } = $props();
let lab = $state.raw("");
const setLab = (v) => { lab = typeof v === "function" ? v(lab) : v; };
let on = $state.raw(false);
const setOn = (v) => { on = typeof v === "function" ? v(on) : v; };
let drag = $state.raw(false);
const setDrag = (v) => { drag = typeof v === "function" ? v(drag) : v; };
const R = { current: null };
const S = { current: { t: 0, d: null, g: null, labelAt } };
const place = () => {
    const el = scRef.current,
      bar = R.current;
    if (!el || !bar) return false;
    const room = el.scrollHeight - el.clientHeight;
    if (room < 40) return false;
    const track = Math.max(40, el.clientHeight - GXS.pad * 2),
      th2 = Math.max(
        GXS.thumbMin,
        Math.min(track, (track * el.clientHeight) / el.scrollHeight),
      );
    const fr = Math.min(1, Math.max(0, el.scrollTop / room));
    bar.style.height = th2 + "px";
    bar.style.transform = `translate3d(0,${el.offsetTop + GXS.pad + (track - th2) * fr}px,0)`;
    S.current.g = { room, track, th: th2 };
    return true;
  };
const show = () => {
    setOn(true);
    clearTimeout(S.current.t);
    S.current.t = setTimeout(() => {
      if (!S.current.d) setOn(false);
    }, GXS.hideMs);
  };
watch(() => [], () => {
    const el = scRef.current;
    if (!el) return;
    const onS = () => {
      if (!place()) return;
      let l = "";
      try {
        l = (S.current.labelAt && S.current.labelAt(el.scrollTop)) || "";
      } catch { /* 의도: 브라우저가 그 기능을 지원하지 않거나 허용하지 않으면 건너뜀 */ }
      setLab((o) => (o === l ? o : l));
      show();
    };
    el.addEventListener("scroll", onS, { passive: true });
    return () => {
      el.removeEventListener("scroll", onS);
      clearTimeout(S.current.t);
    };
  });


const down = (e) => {
    const el = scRef.current;
    if (!el || !place()) return;
    e.preventDefault();
    try {
      e.currentTarget.setPointerCapture(e.pointerId);
    } catch { /* 의도: 브라우저가 그 기능을 지원하지 않거나 허용하지 않으면 건너뜀 */ }
    S.current.d = { y: e.clientY, st: el.scrollTop };
    setDrag(true);
    setOn(true);
    clearTimeout(S.current.t);
  };

const move = (e) => {
    const D = S.current.d,
      el = scRef.current,
      g = S.current.g;
    if (!D || !el || !g) return;
    el.scrollTop = Math.max(
      0,
      Math.min(
        g.room,
        D.st + (e.clientY - D.y) * (g.room / Math.max(1, g.track - g.th)),
      ),
    );
  };

const up2 = () => {
    if (!S.current.d) return;
    S.current.d = null;
    setDrag(false);
    show();
  };

$effect.pre(() => {
  S.current.labelAt = labelAt;
});
</script>


<div
  {@attach attachRef(R)}
  class={"gx-sb" + (on ? " gx-sb-on" : "") + (drag ? " gx-sb-drag" : "")}
  aria-hidden="true"
  onpointerdown={down}
  onpointermove={move}
  onpointerup={up2}
  onpointercancel={up2}><div
    class="gx-pill"
    style={styleStr(lab ? null : { display: "none" })}>{text(lab)}</div><i
    class="gx-sbbar"></i></div>

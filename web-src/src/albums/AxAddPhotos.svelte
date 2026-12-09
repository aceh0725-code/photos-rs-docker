<script>
  import Icon from "../ui/Icon.svelte";
  import { untrack } from "svelte";
  import { text, styleStr, noFalse, attachRef } from "../lib/dom.js";
  import { axApi, axN, axErr } from "../lib/core/albums.js";
  import { gxReg } from "../lib/core/registry.js";
  import { gxScope } from "../lib/core/session.js";
  import { sheetCloseOnBack, watch } from "../lib/hooks.svelte.js";
  import { snack } from "../lib/snack.js";
  import GxIp from "../ui/Thumb.svelte";
let { aid, name, have, toast, onClose, onDone, onUndo } = $props();
sheetCloseOnBack(() => (onClose)());
let items = $state.raw([]);
const setItems = (v) => { items = typeof v === "function" ? v(items) : v; };
let next = $state.raw(void 0);
const setNext = (v) => { next = typeof v === "function" ? v(next) : v; };
let err = $state.raw(null);
const setErr = (v) => { err = typeof v === "function" ? v(err) : v; };
let sel = $state.raw((() => new Set())());
const setSel = (v) => { sel = typeof v === "function" ? v(sel) : v; };
let busy = $state.raw(false);
const setBusy = (v) => { busy = typeof v === "function" ? v(busy) : v; };
const loading = { current: false };
const nx = { current: void 0 };
const sent = { current: null };
const sc = { current: null };
function more(first) {
    if (loading.current) return;
    if (!first && !nx.current) return;
    loading.current = true;
    const q = ["limit=300", "scope=" + encodeURIComponent(gxScope())];
    if (!first && nx.current)
      q.push("cursor=" + encodeURIComponent(nx.current));
    axApi("/api/timeline?" + q.join("&"))
      .then((r) => {
        gxReg(r);
        loading.current = false;
        setItems((l) => (first ? r.items : l.concat(r.items)));
        setNext(r.next_cursor || null);
        setErr(null);
      })
      .catch(() => {
        loading.current = false;
        setErr(
          "사진을 불러오지 못했어요",
        );
        setNext(null);
      });
  }
watch(() => [], () => {
    more(true);
  });
watch(() => [next, items.length], () => {
    const el = sent.current;
    if (!el || !sc.current) return;
    const io = new IntersectionObserver(
      (e) => {
        e[0].isIntersecting && more(false);
      },
      { root: sc.current, rootMargin: "1200px" },
    );
    io.observe(el);
    return () => io.disconnect();
  });


const toggle = (it) => {
    if (have.has(it.id)) return;
    setSel((s0) => {
      const n = new Set(s0);
      n.has(it.id) ? n.delete(it.id) : n.add(it.id);
      return n;
    });
  };

const go = () => {
    const ids = [...sel];
    if (!ids.length || busy) return;
    setBusy(true);
    const parts = [],
      fresh = [];
    for (let i = 0; i < ids.length; i += 200) parts.push(ids.slice(i, i + 200));
    parts
      .reduce(
        (p, c) =>
          p.then((n) =>
            axApi(`/api/albums/${aid}/items`, "POST", { asset_ids: c }).then(
              (r) => {
                fresh.push(...(r.new_ids || []));
                return n + (r.added || 0);
              },
            ),
          ),
        Promise.resolve(0),
      )
      .then((n) => {
        if (n && fresh.length)
          snack(`${axN(n)}장을 '${name}' 앨범에 추가했어요`, {
            onAction: () =>
              axApi(`/api/albums/${aid}/items/remove`, "POST", { asset_ids: fresh }).then(() => onUndo && onUndo()),
            doneMsg: "추가를 취소했어요",
          });
        else toast(n ? `${axN(n)}장을 '${name}' 앨범에 추가했어요` : "이미 앨범에 있는 사진이에요");
        onDone();
      })
      .catch((e) => {
        toast(axErr(e));
        setBusy(false);
      });
  };

$effect.pre(() => {
  nx.current = next;
});
</script>


<div
  class="rc-detail ap-detail"
  role="dialog"
  aria-label="사진 추가"><div
    class="ap-head"><button
      type="button"
      class="ax-ib"
      aria-label="닫기"
      onclick={onClose}><Icon k="x" size={22} /></button><b>사진 추가</b><small>{#if sel.size}{`${axN(sel.size)}장 선택`}{:else}사진을 눌러 고르세요{/if}</small></div><div
    {@attach attachRef(sc)}
    class="ap-scroll"
    data-fx-body="1"><div
      class="ap-grid">{#each items as it}{@const on = sel.has(it.id)}{@const dup = have.has(it.id)}{#key it.id}<button
  type="button"
  class={"ap-c" + (on ? " on" : "") + (dup ? " dup" : "")}
  aria-pressed={on}
  aria-label={dup
                ? "이미 앨범에 있음"
                : void 0}
  onclick={() => toggle(it)}><GxIp item={it} size={480} compact={true} /><span
    class="ap-k">{#if on || dup}<Icon k="check" size={14} />{/if}</span></button>{/key}{/each}</div>{#if next !== null}<div
      {@attach attachRef(sent)}
      class="fx-more"
      role="status">…</div>{/if}{#if err}<p
      class="ax-note"
      role="alert"
      style={styleStr({ padding: "12px 16px" })}>{text(err)}</p>{/if}<div
      style={styleStr({ height: 88 })}></div></div><div
    class="ax-bar"><span>{`${axN(sel.size)}장`}</span><button
      type="button"
      class="ax-btn ax-pri"
      disabled={noFalse(busy || !sel.size)}
      onclick={go}>앨범에 추가</button></div></div>

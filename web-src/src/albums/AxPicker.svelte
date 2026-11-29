<script>
  import Icon from "../ui/Icon.svelte";
  import { untrack } from "svelte";
  import { noFalse } from "../lib/dom.js";
  import { axMem, axApi, axN, axErr } from "../lib/core/albums.js";
  import { watch } from "../lib/hooks.svelte.js";
  import { snack } from "../lib/snack.js";
  import AxSheet from "../albums/AxSheet.svelte";
let { item, toast, onClose } = $props();
const mine = (r) => r.albums.filter((a) => a.role !== "viewer");
let list = $state.raw(axMem.list ? mine(axMem.list) : null);
const setList = (v) => { list = typeof v === "function" ? v(list) : v; };
let err = $state.raw(null);
const setErr = (v) => { err = typeof v === "function" ? v(err) : v; };
let name = $state.raw("");
const setName = (v) => { name = typeof v === "function" ? v(name) : v; };
let busy = $state.raw(false);
const setBusy = (v) => { busy = typeof v === "function" ? v(busy) : v; };
const load = () => {
    setErr(null);
    axApi("/api/albums?lite=1")
      .then((r) => setList(mine(r)))
      .catch((e) => setErr(axErr(e)));
  };
watch(() => [], load);


const add = (aid, label) => {
    setBusy(true);
    const ids = item.ids || [item.id],
      parts = [],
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
        const msg = n
          ? ids.length > 1
            ? `${axN(n)}장을 '${label}' 앨범에 추가했어요`
            : `'${label}' 앨범에 추가했어요`
          : "이 사진은 앨범에 추가할 수 없어요";
        if (n && fresh.length)
          snack(msg, {
            onAction: () =>
              axApi(`/api/albums/${aid}/items/remove`, "POST", { asset_ids: fresh }).then(() => {
                try { window.dispatchEvent(new CustomEvent("gx:albadd", { detail: { ids, id: aid, name: label, undo: true } })); } catch { /* 의도: 알림 실패는 무시 */ }
              }),
            doneMsg: "추가를 취소했어요",
          });
        else toast(msg);
        item.done && item.done();
        try {
          window.dispatchEvent(
            new CustomEvent("gx:albadd", {
              detail: { ids, id: aid, name: label },
            }),
          );
        } catch { /* 의도: 브라우저가 그 기능을 지원하지 않거나 허용하지 않으면 건너뜀 */ }
        onClose();
      })
      .catch((e) => toast(axErr(e)))
      .finally(() => setBusy(false));
  };

const make = () => {
    setBusy(true);
    axApi("/api/albums", "POST", { name: name.trim() })
      .then((r) => {
        setBusy(false);
        add(r.id, name.trim());
      })
      .catch((e) => {
        setBusy(false);
        toast(axErr(e));
      });
  };
</script>


<AxSheet title="앨범에 추가" form={true} full={true} {onClose}  ><div
  class="ax-list">{#if list == null}{#if err}<div
    class="fx-state"
    role="alert"><p>{"앨범 목록을 불러오지 못했어요. " +
                  err}</p><button
      type="button"
      class="fx-btn"
      onclick={load}>다시 시도</button></div>{:else}<p
    class="ax-note"
    role="status">불러오는 중…</p>{/if}{:else if list.length === 0}<p
    class="ax-note">추가할 수 있는 앨범이 없어요. 아래에서 새로 만들어 보세요</p>{:else}{#each list as a (a.id)}<button
    type="button"
    class="ax-row"
    disabled={noFalse(busy)}
    onclick={() => add(a.id, a.name)}><Icon k="album" size={20} /><span
      class="ax-grow">{a.name}</span>{#if a.count == null}{:else}<small>{`${axN(a.count)}개`}</small>{/if}</button>{/each}{/if}</div><p
  class="ax-lab">새 앨범에 추가</p><input
  class="ax-in"
  value={name}
  maxlength="80"
  placeholder="앨범 이름"
  oninput={(e) => setName(e.target.value)}
  aria-label="새 앨범 이름" /><div
  class="ax-btns"><button
    type="button"
    class="ax-btn ax-pri"
    disabled={noFalse(busy || !name.trim())}
    onclick={make}>만들고 추가</button></div></AxSheet>

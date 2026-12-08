<script>
  import { sh } from "../lib/core/shared.js";
  import { notice } from "../lib/snack.js";
  import Icon from "../ui/Icon.svelte";
  import { untrack } from "svelte";
  import { text, noFalse, attachRef } from "../lib/dom.js";
  import { apiFetch } from "../lib/core/net.js";
  import { fxMem } from "../lib/core/folders.js";
  import { axMem } from "../lib/core/albums.js";
  import { GXV, gxApplyVer } from "../lib/core/version.js";
  import { mxReset } from "../lib/core/map-data.js";
  import { GX_SEC } from "../lib/core/session.js";
  import GxAccounts from "./GxAccounts.svelte";
  import { closeOnBack, watch } from "../lib/hooks.svelte.js";
  import GxDiagSet from "../settings/GxDiagSet.svelte";
  import GxLookSet from "../settings/GxLookSet.svelte";
  import GxDevices from "../settings/GxDevices.svelte";
  import GxProfile from "../settings/GxProfile.svelte";
  import GxQuotaBar from "../settings/GxQuotaBar.svelte";
  import GxQuotas from "../settings/GxQuotas.svelte";
  import GxLinkAddr from "../settings/GxLinkAddr.svelte";
  import GxShowSet from "../settings/GxShowSet.svelte";
  import GxUpSet from "../settings/GxUpSet.svelte";
  import GxSaver from "../settings/GxSaver.svelte";
  import GxStatus from "../settings/GxStatus.svelte";
let { session, onBack, onLogout } = $props();
// 앱 계정을 쓰는 방식(local, hybrid)에서 앱 계정 본인이나 관리자에게는 "로그인된 기기" 화면에 비밀번호·계정 관리도 함께 있다
const gxAcc = (session.auth_mode === "local" || session.auth_mode === "hybrid") && (session.local_account || session.is_admin);
// 0.88.0 (앱과 같게): 앱 설정에는 진단("문제 해결")이 없다. 진단 모드(주소에 ?diag=1 로 한 번 연 기기)에서만 보인다
const diagOn = (() => { try { return localStorage.getItem("photos.diag.enabled.v1") === "1"; } catch (_) { return false; } })();
const SEC = (gxAcc ? GX_SEC.map((x) => (x[0] === "account" ? [x[0], "계정과 기기", "비밀번호, 계정 관리, 로그인한 기기", x[3], x[4]] : x)) : GX_SEC).filter((x) => x[0] !== "diag" || diagOn);
let st = $state.raw((() => sh.gxCS || null)());
const setSt = (v) => { st = typeof v === "function" ? v(st) : v; };
let err = $state.raw(false);
const setErr = (v) => { err = typeof v === "function" ? v(err) : v; };
let dev = $state.raw(null);
const setDev = (v) => { dev = typeof v === "function" ? v(dev) : v; };
let devWhy = $state.raw("");
let devMid = $state.raw(null);
let devB = $state.raw(null);
const setDevB = (v) => { devB = typeof v === "function" ? v(devB) : v; };
let pg = $state.raw(null);
// 목록에서 하위 메뉴로 들어갈 때 목록 스크롤 자리를 기억해 두고, 돌아오면 그 자리로 (목록은 새로 그려져 맨 위로 가 있었다)
const listY = { current: 0 };
const setPg = (v) => {
    const nv = typeof v === "function" ? v(pg) : v;
    if (pg == null && nv != null) { const b = document.querySelector(".gs-root .gs-body"); listY.current = b ? b.scrollTop : 0; }
    const back = pg != null && nv == null;
    pg = nv;
    if (back && listY.current) requestAnimationFrame(() => { const b = document.querySelector(".gs-root .gs-body"); b && (b.scrollTop = listY.current); });
  };
closeOnBack(() => (pg != null), () => (() => setPg(null))());
// 0.87.7 (앱과 같게): 서버 저장공간은 저절로 다시 묻지 않는다. 설정을 열 때 한 번, 저장공간 화면에 들어올 때와 머리의 다시 받기를 누를 때만
let stDead = false;
const stG0 = sh.gxGen || 0;
function stGo() {
  return apiFetch("/api/cache/status")
    .then((r) => {
      if ((sh.gxGen || 0) !== stG0) return;
      sh.gxCS = r;
      stDead || (setSt(r), setErr(false));
    })
    .catch(() => {
      stDead || setErr(true);
    });
}
watch(() => [], () => {
    stGo();
    return () => {
      stDead = true;
    };
  });
let stSeen = false;
$effect(() => {
  if (pg !== "status") return;
  if (stSeen) untrack(stGo);
  stSeen = true;
});
function cnt() {
    // 0.60.1: 저장된 썸네일 용량이 안 나오던 문제. 개수(keys)가 오래 걸리면 용량도 같이 멈춰 있었다.
    // 용량은 브라우저가 알려 주는 캐시 저장소 사용량(storage.estimate)을 바로 쓰고, 없으면 표본을 본문으로 잰다.
    const est = () =>
      navigator.storage && navigator.storage.estimate
        ? navigator.storage.estimate().then((e) => {
            const v = e && e.usageDetails && e.usageDetails.caches;
            return v > 0 ? v : 0;
          }, () => 0)
        : Promise.resolve(0);
    try {
      if (!window.caches) {
        setDev(0);
        setDevB(0);
        devWhy = "이 주소는 https(보안 연결)가 아니어서 기기에 저장할 수 없어요. https 주소로 접속해 주세요.";
        return;
      }
      // 0.72.13: 0개일 때 이유를 함께 보여 준다 (서비스 워커 미연결·읽기 실패·저장소 한도)
      const sw = navigator.serviceWorker;
      devWhy = !sw ? "이 브라우저는 서비스 워커를 쓸 수 없어 썸네일을 저장하지 못해요." : !sw.controller ? "서비스 워커가 아직 이 화면을 맡지 않았어요. 한 번 새로고침하면 그때부터 저장돼요." : "";
      caches.open("gallery-mid").then((m) => m.keys()).then((k) => (devMid = k.length), () => (devMid = null));
      est().then((v) => v && setDevB((x) => (x == null ? v : x)));
      caches
        .open("gallery-thumbs")
        .then(async (c) => {
          const ks = await c.keys();
          setDev(ks.length);
          if (!ks.length) {
            setDevB(0);
            return;
          }
          const n = Math.min(24, ks.length),
            pick = [];
          for (let i = 0; i < n; i++) pick.push(ks[Math.floor((i * ks.length) / n)]);
          let t = 0,
            got = 0;
          const run = async () => {
            for (const k of pick) {
              const r = await c.match(k, { ignoreVary: true });
              if (!r) continue;
              const z = (await r.blob().catch(() => ({ size: 0 }))).size || +(r.headers.get("content-length") || 0);
              if (z) {
                t += z;
                got++;
              }
            }
          };
          await Promise.race([run(), new Promise((ok) => setTimeout(ok, 4000))]);
          if (got) setDevB(Math.round((t / got) * ks.length));
          else {
            const v = await est();
            setDevB(v || -1);
          }
        })
        .catch(async (e) => {
          devWhy = "기기 저장소를 읽지 못했어요" + (e && e.name ? " (" + e.name + ")" : "") + ".";
          setDev(0);
          const v = await est();
          setDevB(v || 0);
        });
    } catch {
      setDev(0);
      setDevB(0);
    }
  }
watch(() => [], () => {
    cnt();
  });
function clr() {
    try {
      localStorage.setItem("gx.ep", String(Date.now()));
      localStorage.removeItem("gx.tl");
      localStorage.removeItem("gx.fx1");
      localStorage.removeItem("gx.ax1");
      axMem.list = null;
      axMem.det.clear();
      fxMem.cache.clear();
      fxMem.stats.clear();
      mxReset();
      (window.caches
        ? Promise.all([
            caches.delete("gallery-thumbs"),
            caches.delete("gallery-mid"),
          ])
        : Promise.resolve()
      ).then(() => {
        cnt();
        notice("기기에 저장된 캐시를 비웠어요");
      });
    } catch { /* 의도: 저장소를 쓸 수 없는 환경(사생활 보호 모드 등)이면 건너뜀 */ }
  }


const fb = (n) =>
      n >= 1e12
        ? (n / 1e12).toFixed(2) + " TB"
        : n >= 1e9
          ? (n / 1e9).toFixed(1) + " GB"
          : n >= 1e6
            ? Math.round(n / 1e6) + " MB"
            : Math.round(n / 1e3) + " KB";

const num = (n) => n.toLocaleString("ko-KR");

</script>
{#snippet secList(setPg)}<div class="gs-list">{#each SEC as x, i (x[0])}{#if i === 0 || x[3] !== SEC[i - 1][3]}<div class="gs-lg">{x[3]}</div>{/if}<button type="button" class="gs-lrow" onclick={() => setPg(x[0])}><span class="gs-li"><Icon d={x[4]} size={20} /></span><span class="gx-col"><span class="gs-lt">{x[1]}</span><span class="gs-ld">{x[2]}</span></span><svg class="gs-chev" viewBox="0 0 24 24" width="20" height="20" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M9 6l6 6-6 6" /></svg></button>{/each}</div>{/snippet}



{#snippet svg(d, s = 22)}<svg
  viewBox="0 0 24 24"
  width={noFalse(s)}
  height={noFalse(s)}
  fill="none"
  stroke="currentColor"
  stroke-width="1.9"
  stroke-linecap="round"
  stroke-linejoin="round"
  aria-hidden="true"><path
    d={noFalse(d)}></path></svg>{/snippet}
<div
  class="gs-root"
  role="dialog"
  aria-label="설정"><header
    class="gs-top"><button
      type="button"
      class="gs-back"
      aria-label="뒤로"
      onclick={() => (pg ? setPg(null) : onBack())}>{@render svg("M19 12H5M12 19l-7-7 7-7", 22)}</button><span
      class="gs-title">{#if pg === "status"}서버 저장공간{:else if pg}{text((SEC.find((x) => x[0] === pg) || [0, "설정"])[1])}{:else}설정{/if}</span>{#if pg === "status"}<button
      type="button"
      class="gs-back"
      aria-label="다시 받기"
      onclick={stGo}>{@render svg("M20 11a8 8 0 1 0-2.3 5.7M20 4v7h-7", 22)}</button>{:else}<span
      class="gs-sp"></span>{/if}</header>{#key pg || "list"}<div
    class="gs-body">{#if pg == null}<GxProfile className="gs-prof" {session} {onLogout} onMsg={(m) => notice(m)} /><GxQuotaBar />{/if}{#if pg === "status"}<GxStatus {st} {err} />{/if}{#if pg === "device"}<div
  class="gs-sec"><span>이 기기에 저장된 것</span></div><div
  class="gs-rows"><div
    class="gs-row"><div
      class="gx-col"><span
        class="gs-k">저장된 썸네일</span><span
        class="gs-sm">{#if dev == null}확인하는 중{:else}{`${num(dev)}개 \xB7 ${devB == null ? "계산 중" : devB < 0 ? "크기 확인 불가" : "약 " + fb(devB)}`}{/if}</span>{#if dev === 0 && devWhy}<span class="gs-sm">{devWhy}</span>{/if}</div><button
      type="button"
      class="gs-act"
      onclick={clr}>캐시 비우기</button></div>{#if devMid != null}<div
    class="gs-row"><div
      class="gx-col"><span
        class="gs-k">저장된 중간 크기 사진</span><span
        class="gs-sm">{`${num(devMid)}개 (사진 크게 볼 때 쓰는 것, 최대 500개)`}</span></div></div>{/if}</div>{/if}{#if pg === "look"}<GxLookSet part="look" /><div
  class="gs-sec"><span>영상 재생</span></div><div
  class="gs-rows"><div
    class="gs-row"><div
      class="gx-col"><span
        class="gs-k">그리드에서 영상 미리 재생</span><span
        class="gs-sm">와이파이·배터리 50% 이상일 때, 화면에 따라 2~3장까지 소리 없이</span></div><button
      type="button"
      class="gs-sw"
      role="switch"
      aria-checked="true" {@attach attachRef((el) => {
                    sh.gvBind && sh.gvBind(el);
                  })}><span
        class="gs-sw-k"
        aria-hidden="true"></span></button></div></div><div
  class="gs-rows"><div
    class="gs-row"><div
      class="gx-col"><span
        class="gs-k">모바일 데이터에서도 재생</span><span
        class="gs-sm">켜면 와이파이가 아니어도 위 기능이 동작해요. 데이터가 쓰여요</span></div><button
      type="button"
      class="gs-sw"
      role="switch"
      aria-checked="false" {@attach attachRef((el) => {
                    sh.gvBindM && sh.gvBindM(el);
                  })}><span
        class="gs-sw-k"
        aria-hidden="true"></span></button></div></div>{/if}{#if pg === "lang"}<GxLookSet part="lang" />{/if}{#if pg === "diag"}<GxDiagSet />{/if}{#if pg === "linkaddr"}<GxLinkAddr />{/if}{#if pg === "show"}<GxShowSet />{/if}{#if pg === "upload"}<GxUpSet />{/if}{#if pg === "saver"}<GxSaver tz={session.timezone} />{/if}{#if pg === "account"}{#if gxAcc}<GxAccounts {session} />{/if}{#if session.is_admin}<GxQuotas />{/if}<div
  class="gs-sec"><span>로그인된 기기</span></div><GxDevices local={!!session.local_account} />{/if}{#if pg === "about"}<div
  class="gs-rows"><div
    class="gs-row"><span
      class="gs-k">버전</span><span
      class="gs-v">{GXV}{#if sh.gxVmOn}<button type="button" class="gx-vm-b" onclick={gxApplyVer}>새 버전 적용</button>{/if}</span></div></div><div
  class="gs-sec"><span>지도 출처</span></div><div
  class="gs-rows"><div
    class="gs-row gs-col"><span
      class="gs-k">지도 데이터</span><span
      class="gs-sm gs-credit">지도 데이터 © OpenStreetMap contributors (ODbL) · 벡터 타일 © OpenMapTiles (CC-BY 4.0) · 제공 OpenFreeMap · 지도 표시 MapLibre GL JS (BSD-3-Clause) · 간단한 세계 지도 Natural Earth (공공 영역)</span></div></div><div
  class="gs-pad"></div>{/if}{#if pg == null}{@render secList(setPg)}{/if}</div>{/key}</div>

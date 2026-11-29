import { sh } from "./shared.js";
import { noted } from "./safe.js";
export const GXV = __APP_VERSION__;

export function gxAutoUpd(v) {
  try {
    if (document.visibilityState !== "visible") return;
    if (sh.gxLy && sh.gxLy.s.length) return;
    if (sh.gxSel && sh.gxSel.on) return;
    const k = (sessionStorage.getItem("gx.upd") || "").split("@");
    if (k[0] === v && Date.now() - Number(k[1] || 0) < 6e5) return;
    sessionStorage.setItem("gx.upd", v + "@" + Date.now());
    gxApplyVer();
  } catch { /* 의도: 저장소를 쓸 수 없는 환경(사생활 보호 모드 등)이면 건너뜀 */ }
}

export let gxVcT = 0;

export function gxVerCheck(set) {
  try {
    if (Date.now() - gxVcT < 2e3) return;
    gxVcT = Date.now();
    fetch("/version.json?t=" + Date.now(), {
      cache: "no-store",
      credentials: "same-origin",
    })
      .then((r) => (r.ok ? r.json() : null))
      .then((o) => {
        if (o && o.v) {
          const nv = o.v !== GXV;
          set(nv);
          nv && gxAutoUpd(o.v);
        }
      })
      .catch((e) => noted("새 버전 확인", e));
  } catch (e) { noted("새 버전 확인", e); }
}

(function () {
  if (sh.gxVcInst) return;
  sh.gxVcInst = 1;
  const run = () => {
    document.visibilityState === "visible" && gxVerCheck(() => {});
  };
  document.addEventListener("visibilitychange", run);
  window.addEventListener("pageshow", run);
  window.addEventListener("focus", run);
  window.addEventListener("online", run);
  setInterval(run, 3e5);
  setTimeout(run, 3e3);
})();

export async function gxApplyVer() {
  try {
    await Promise.race([
      Promise.all(
        ["/", "/sw.js", "/pwa.js"].map((u) =>
          fetch(u, { cache: "reload", credentials: "same-origin" }).catch(
            () => {},
          ),
        ),
      ),
      new Promise((r) => setTimeout(r, 4e3)),
    ]);
  } catch (e) { noted("새 버전 파일 받기", e); }
  try {
    const rs = await navigator.serviceWorker.getRegistrations();
    await Promise.all(
      rs.map((x) =>
        x
          .update()
          .catch(() => { /* 의도: 서비스 워커 갱신에 실패해도 다음에 다시 한다 */ })
          .then(() => x.unregister()),
      ),
    );
    const ks = await caches.keys();
    await Promise.all(
      ks.filter((k) => k !== "gallery-thumbs").map((k) => caches.delete(k)),
    );
  } catch { /* 의도: 저장소를 쓸 수 없는 환경(사생활 보호 모드 등)이면 건너뜀 */ }
  try {
    const u = new URL(location.href);
    u.searchParams.set("_u", String(Date.now()));
    location.replace(u.toString());
  } catch {
    location.reload();
  }
}

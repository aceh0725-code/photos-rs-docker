// 지도 버튼 동작: 확대/축소, 내 위치 찾기, 목록 다시 받기, 넓은 화면의 지도·목록 나눔선 끌기 (MapExplorer.svelte 에서 나눔, FE-3).
import { MX } from "../../lib/core/map-core.js";
import { mxPoint } from "../../lib/core/map-sheet.js";

/** @param {any} ctx Main.svelte 의 상태를 읽고 쓰는 묶음 (Main 의 ctx) */
export function useMapActions(ctx) {
function zoomBy(d) {
    ctx.C.map && ctx.C.map.easeTo({ zoom: ctx.C.map.getZoom() + d, duration: 220 });
  }
function locate() {
    if (!navigator.geolocation) {
      ctx.toast(
        "이 기기에서는 현재 위치를 쓸 수 없어요",
      );
      return;
    }
    if (window.isSecureContext === false) {
      ctx.toast(
        "주소가 http:// 라서 브라우저가 위치를 막아요. https:// 로 열어야 현재 위치를 쓸 수 있어요",
      );
      return;
    }
    const m = ctx.C.map;
    let last = ctx.C.lastMe;
    if (!last) {
      try {
        const s = JSON.parse(localStorage.getItem("mx.me") || "null");
        if (s && Date.now() - s.t < 7 * 864e5) last = s;
      } catch { /* 의도: 저장소를 쓸 수 없는 환경(사생활 보호 모드 등)이면 건너뜀 */ }
    }
    const show = (la, lo2, first) => {
      ctx.C.data.me = mxPoint(la, lo2);
      if (ctx.C.map) {
        ctx.C.map.getSource("mx-me") && ctx.C.map.getSource("mx-me").setData(ctx.C.data.me);
        ctx.C.map.flyTo({
          center: [lo2, la],
          zoom: Math.max(first ? 13 : 0, ctx.C.map.getZoom()),
          duration: first ? 500 : 350,
          essential: true,
        });
      }
    };
    if (last && m) show(last.la, last.lo, true);
    ctx.toast(
      last
        ? "현재 위치를 확인하는 중이에요"
        : "현재 위치를 찾는 중이에요 (처음에는 몇 초 걸릴 수 있어요)",
    );
    const ok = (p) => {
      const { latitude: la, longitude: lo2 } = p.coords;
      ctx.C.lastMe = { la, lo: lo2, t: Date.now() };
      try {
        localStorage.setItem("mx.me", JSON.stringify(ctx.C.lastMe));
      } catch { /* 의도: 저장소를 쓸 수 없는 환경(사생활 보호 모드 등)이면 건너뜀 */ }
      show(la, lo2, !last);
    };
    const bad = (e) =>
      ctx.toast(
        e && e.code === 1
          ? "위치 권한이 꺼져 있어요. 브라우저\xB7사이트 설정에서 위치를 허용해 주세요"
          : "현재 위치를 가져오지 못했어요",
      );
    navigator.geolocation.getCurrentPosition(
      ok,
      (e) => {
        if (e && e.code === 1) return bad(e);
        navigator.geolocation.getCurrentPosition(ok, bad, {
          enableHighAccuracy: true,
          timeout: 12e3,
          maximumAge: 0,
        });
      },
      { enableHighAccuracy: false, timeout: 4e3, maximumAge: 3e5 },
    );
  }
function retryList() {
    if (ctx.C.feeds) {
      ctx.setList((c) => ({ ...c, pending: true, error: null }));
      ctx.C.feeds.photos.fire(true, true);
    }
  }
function onSplitDown(e) {
    e.preventDefault();
    const rt = ctx.rootR.current,
      r = rt.getBoundingClientRect();
    const mv = (ev) =>
      ctx.setSplit(
        Math.max(
          MX.splitMin,
          Math.min(MX.splitMax, (ev.clientX - r.left) / r.width),
        ),
      );
    const up2 = () => {
      removeEventListener("pointermove", mv);
      removeEventListener("pointerup", up2);
      ctx.setSplit((s) => {
        try {
          localStorage.setItem("gx.map.split", String(s));
        } catch { /* 의도: 저장소를 쓸 수 없는 환경(사생활 보호 모드 등)이면 건너뜀 */ }
        return s;
      });
    };
    addEventListener("pointermove", mv);
    addEventListener("pointerup", up2);
  }
  return { zoomBy, locate, retryList, onSplitDown };
}

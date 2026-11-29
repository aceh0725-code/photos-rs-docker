import { sh } from "./shared.js";
export const gxAlbOf = new Map();

export const gxVer = new Map();
// 0.66.0: 목록으로 받은 사진이 라이브(모션) 사진인지 (여러 장 받기에서 사진마다 HEAD 를 보내지 않으려고)
export const gxMo = new Map();

export function gxReg(o) {
  try {
    if (o && typeof o === "object") {
      const a = o.items || (o.list && o.list.items),
        c = o.clusters || o.cells;
      if (gxVer.size > 3e5) gxVer.clear();
      if (gxMo.size > 3e5) gxMo.clear();
      if (a) for (const t of a) { t.ver && gxVer.set(t.id, t.ver); typeof t.motion === "boolean" && gxMo.set(t.id, t.motion); }
      if (c) for (const t of c) t.cover_v && gxVer.set(t.cover, t.cover_v);
    }
  } catch { /* 의도: 이미 정리됐거나 정리 중 오류는 무시 */ }
  return o;
}

export function gxVs(i) {
  const t = gxVer.get(i);
  return t ? "." + t : "";
}

export function gxHs(t) {
  let h = 0;
  for (let i = 0; i < t.length; i++) h = (h * 31 + t.charCodeAt(i)) | 0;
  return (h >>> 0).toString(36);
}

export function gxEp() {
  try {
    return (
      (localStorage.getItem("gx.ep") || "1").slice(-8) +
      (sh.gxA ? gxHs(sh.gxA) : "")
    );
  } catch {
    return "1";
  }
}

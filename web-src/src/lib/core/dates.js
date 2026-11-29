import { gridColumnSteps } from "./layout.js";
import { savedColumns } from "./grid.js";

export const gxFmt = {};

export function gxYM(iso, tz) {
  try {
    const p = (
      gxFmt[tz] ||
      (gxFmt[tz] = new Intl.DateTimeFormat("en-US", {
        timeZone: tz,
        year: "numeric",
        month: "numeric",
      }))
    ).formatToParts(new Date(iso));
    return [
      +p.find((x) => x.type === "year").value,
      +p.find((x) => x.type === "month").value,
    ];
  } catch {
    const d = new Date(iso);
    return [d.getFullYear(), d.getMonth() + 1];
  }
}

export function gxRange(f, t, tz) {
  if (!f || !t) return "";
  const a = gxYM(f, tz),
    c = gxYM(t, tz);
  return a[0] === c[0] && a[1] === c[1]
    ? `${c[1]}월 ${c[0]}`
    : `${a[1]}월 ${a[0]} - ${c[1]}월 ${c[0]}`;
}

export function gxMC() {
  try {
    const i = Math.min(7, Number(localStorage.getItem("gx.mc")));
    if (gridColumnSteps.includes(i)) return i;
  } catch { /* 의도: 저장소를 쓸 수 없는 환경(사생활 보호 모드 등)이면 건너뜀 */ }
  return savedColumns();
}

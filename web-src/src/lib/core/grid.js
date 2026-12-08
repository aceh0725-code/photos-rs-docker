import { gridColumnSteps, gxDC } from "./layout.js";

export const GRID_GAP = 2,
  SECTION_HEADER_H = 56,
  SCROLLBAR_HIDE_MS = 1500,
  TIMELINE_REFETCH_MS = 300,
  COLUMNS_KEY = "gallery.columns";

export function savedColumns() {
  try {
    const i = Math.min(12, Number(localStorage.getItem(COLUMNS_KEY)));
    if (gridColumnSteps.includes(i)) return i;
  } catch { /* 의도: 저장소를 쓸 수 없는 환경(사생활 보호 모드 등)이면 건너뜀 */ }
  return gxDC;
}

// 올리기 설정 (설정 > 업로드). 이 기기에만 저장하고, 고른 적이 없으면 켜진 상태다.
export const UP_LIVE = "gx.upLive";
export const UP_SKIP = "gx.upSkip";
export function upPref(key) {
  try { return localStorage.getItem(key) !== "0"; } catch { return true; }
}
export function upPrefSet(key, on) {
  try { localStorage.setItem(key, on ? "1" : "0"); } catch { /* 저장 못 해도 올리기는 그대로 */ }
}

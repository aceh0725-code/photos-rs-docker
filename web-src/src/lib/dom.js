// 화면 마크업에서 쓰는 작은 도우미 (Svelte 마크업과 DOM 사이)

// 글자 자리: null·true·false 는 비운다
export function text(v) {
  if (v == null || v === true || v === false) return "";
  return v;
}
// false 인 속성은 붙이지 않는다
export const noFalse = (v) => (v === false ? null : v);
// 함수가 아니면 이벤트를 달지 않는다
export const fnOrNull = (v) => (typeof v === "function" ? v : null);

const UNITLESS = new Set([
  "opacity", "zIndex", "flex", "flexGrow", "flexShrink", "fontWeight", "lineHeight", "order", "zoom",
  "gridRow", "gridColumn", "columnCount", "fillOpacity", "strokeOpacity", "aspectRatio", "scale",
]);
const kebab = (s) => s.replace(/[A-Z]/g, (m) => "-" + m.toLowerCase());
// { backgroundColor: "red", width: 10 } → "background-color:red;width:10px;"
export function styleStr(o) {
  if (!o || typeof o === "string") return o;
  let s = "";
  for (const k in o) {
    const v = o[k];
    if (v == null || v === "" || v === false) continue;
    const name = k.startsWith("--") ? k : kebab(k);
    s += `${name}:${typeof v === "number" && v !== 0 && !UNITLESS.has(k) && !k.startsWith("--") ? v + "px" : v};`;
  }
  return s;
}
// {@attach} 용: ref 는 함수이거나 { current }
export const attachRef = (r) => (el) => {
  if (!r) return;
  typeof r === "function" ? r(el) : (r.current = el);
  return () => (typeof r === "function" ? r(null) : r.current === el && (r.current = null));
};
export const attachMuted = (v) => (el) => {
  if (v !== undefined) el.muted = !!v;
};

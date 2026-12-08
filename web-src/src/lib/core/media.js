import { sh } from "./shared.js";
import { gxAlbOf, gxEp, gxVs } from "./registry.js";
import { HttpError } from "./net.js";
import { gridColumnSteps } from "./layout.js";

export function gxAb(i) {
  const a = gxAlbOf.get(i);
  return a ? `/api/albums/${a}/assets/${i}` : `/api/assets/${i}`;
}

sh.gxAb = gxAb;

export function thumbUrl(i, u) {
  return `${gxAb(i)}/thumbnail?size=${u}&v=${gxEp()}${gxVs(i)}`;
}

export function previewUrl(i) {
  return `${gxAb(i)}/preview?v=${gxVs(i).slice(1)}`;
}

export function gxXm(i) {
  return `${gxAb(i)}/mid?v=${gxVs(i).slice(1)}`;
}

export function loginErrorText(i) {
  if (i instanceof HttpError) {
    if (i.status === 401)
      return "계정 또는 비밀번호가 올바르지 않습니다.";
    if (i.status === 429)
      return i.retryAfter
        ? `시도가 너무 많습니다. ${Math.ceil(i.retryAfter / 60) >= 2 ? `${Math.ceil(i.retryAfter / 60)}분` : `${i.retryAfter}초`} 뒤에 다시 시도하세요.`
        : "시도가 너무 많습니다. 잠시 뒤에 다시 시도하세요.";
    if (i.status === 503)
      return "NAS에 연결할 수 없습니다. 잠시 뒤에 다시 시도하세요.";
    if (i.status === 422)
      return "입력한 값을 확인하세요.";
  }
  return "로그인하지 못했습니다. 잠시 뒤에 다시 시도하세요.";
}

export function dateGrain(i) {
  return i <= gridColumnSteps[1] ? "day" : i <= gridColumnSteps[gridColumnSteps.length - 1] ? "month" : "year";
}

export const ymdFormatCache = new Map();

export function ymdParts(i, u) {
  let l = ymdFormatCache.get(u);
  l ||
    ((l = new Intl.DateTimeFormat("en-CA", {
      timeZone: u,
      year: "numeric",
      month: "2-digit",
      day: "2-digit",
    })),
    ymdFormatCache.set(u, l));
  const a = Object.fromEntries(
    l.formatToParts(new Date(i)).map((f) => [f.type, f.value]),
  );
  return { y: a.year ?? "0000", m: a.month ?? "01", d: a.day ?? "01" };
}

export function groupKey(i, u, l) {
  const { y: a, m: f, d } = ymdParts(i, u);
  return l === "year" ? a : l === "month" ? `${a}-${f}` : `${a}-${f}-${d}`;
}

export const monthFormat = new Intl.DateTimeFormat("ko-KR", {
    timeZone: "UTC",
    year: "numeric",
    month: "long",
  });

export function groupLabel(i, u) {
  const [l = "1970", a = "01", f = "01"] = i.split("-");
  if (u === "year") return `${l}년`;
  const d = new Date(Date.UTC(Number(l), Number(a) - 1, Number(f)));
  if (u === "month") return monthFormat.format(d);
  // 0.87.1: 앱과 같은 "12월 28일 (월)", 다른 해는 "2025년 12월 28일 (월)"
  const wd = "일월화수목금토"[d.getUTCDay()],
    md = `${Number(a)}월 ${Number(f)}일 (${wd})`;
  return l === String(new Date().getFullYear()) ? md : `${l}년 ${md}`;
}

export const ASPECT_MIN = 0.5,
  ASPECT_MAX = 2.5;

export function aspectOf(i) {
  return !i.width || !i.height
    ? 1
    : Math.min(ASPECT_MAX, Math.max(ASPECT_MIN, i.width / i.height));
}

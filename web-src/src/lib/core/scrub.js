export const GXS = { hideMs: 1100, thumbMin: 44, pad: 8 };

export function gxScrubIndex(cells, topY) {
  let lo2 = 0,
    hi = cells.length - 1;
  if (hi < 0) return -1;
  while (lo2 < hi) {
    const m = (lo2 + hi) >> 1;
    if (cells[m].getBoundingClientRect().bottom <= topY) lo2 = m + 1;
    else hi = m;
  }
  return lo2;
}

export function gxScrubMonth(iso, tz) {
  if (!iso) return "";
  try {
    return new Intl.DateTimeFormat("ko-KR", {
      timeZone: tz,
      year: "numeric",
      month: "long",
    }).format(new Date(iso));
  } catch {
    return "";
  }
}

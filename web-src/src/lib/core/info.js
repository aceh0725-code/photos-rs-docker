export const GX_SAM = {
  S948: "Galaxy S26 Ultra",
  S947: "Galaxy S26+",
  S942: "Galaxy S26",
  S938: "Galaxy S25 Ultra",
  S937: "Galaxy S25 Edge",
  S936: "Galaxy S25+",
  S931: "Galaxy S25",
  S928: "Galaxy S24 Ultra",
  S926: "Galaxy S24+",
  S921: "Galaxy S24",
  S918: "Galaxy S23 Ultra",
  S916: "Galaxy S23+",
  S911: "Galaxy S23",
  S908: "Galaxy S22 Ultra",
  S906: "Galaxy S22+",
  S901: "Galaxy S22",
  S998: "Galaxy S21 Ultra",
  S996: "Galaxy S21+",
  S991: "Galaxy S21",
  F966: "Galaxy Z Fold7",
  F766: "Galaxy Z Flip7",
  F956: "Galaxy Z Fold6",
  F741: "Galaxy Z Flip6",
  F946: "Galaxy Z Fold5",
  F731: "Galaxy Z Flip5",
  F936: "Galaxy Z Fold4",
  F721: "Galaxy Z Flip4",
  N986: "Galaxy Note20 Ultra",
  N981: "Galaxy Note20",
  A566: "Galaxy A56",
  A556: "Galaxy A55",
  A546: "Galaxy A54",
  A366: "Galaxy A36",
  A356: "Galaxy A35",
};

export function bxPhone(dv) {
  try {
    const m = String(dv.model || "")
      .toUpperCase()
      .match(/^SM-([A-Z]\d{3})/);
    if (m && GX_SAM[m[1]]) return GX_SAM[m[1]] + " (" + dv.model + ")";
  } catch { /* 의도: 모델명을 못 읽으면 기본 표기 */ }
  return dv.display || [dv.make, dv.model].filter(Boolean).join(" ") || null;
}

const dateTimeFormatCache = new Map();

export function dateTimeText(i, u) {
  let l = dateTimeFormatCache.get(u);
  return (
    l ||
      ((l = new Intl.DateTimeFormat("ko-KR", {
        timeZone: u,
        year: "numeric",
        month: "long",
        day: "numeric",
        weekday: "short",
        hour: "2-digit",
        minute: "2-digit",
      })),
      dateTimeFormatCache.set(u, l)),
    l.format(new Date(i))
  );
}

export const BXI = {
  // 정보 카드용 (Lucide 모양, 선 굵기 같게)
  ap: "M12 2a10 10 0 1 0 0 20 10 10 0 0 0 0-20zM14.31 8l5.74 9.94M9.69 8h11.48M7.38 12l5.74-9.94M9.69 16 3.95 6.06M14.31 16H2.83M16.62 12l-5.74 9.94",
  sh: "M10 2h4M12 14l3-3M12 22a8 8 0 1 0 0-16 8 8 0 0 0 0 16z",
  fo: "M3 7V5a2 2 0 0 1 2-2h2M17 3h2a2 2 0 0 1 2 2v2M21 17v2a2 2 0 0 1-2 2h-2M7 21H5a2 2 0 0 1-2-2v-2M12 9a3 3 0 1 0 0 6 3 3 0 0 0 0-6z",
  iso: "M12 8a4 4 0 1 0 0 8 4 4 0 0 0 0-8zM12 2v2M12 20v2M4.93 4.93l1.41 1.41M17.66 17.66l1.41 1.41M2 12h2M20 12h2M6.34 17.66l-1.41 1.41M19.07 4.93l-1.41 1.41",
  res: "M8 3H5a2 2 0 0 0-2 2v3M21 8V5a2 2 0 0 0-2-2h-3M3 16v3a2 2 0 0 0 2 2h3M16 21h3a2 2 0 0 0 2-2v-3",
  folder: "M20 20a2 2 0 0 0 2-2V8a2 2 0 0 0-2-2h-7.9a2 2 0 0 1-1.69-.9L9.6 3.9A2 2 0 0 0 7.93 3H4a2 2 0 0 0-2 2v13a2 2 0 0 0 2 2z",
  alb: "M4 6a2 2 0 0 1 2-2h12a2 2 0 0 1 2 2v12a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2zM4 16l4-4 3 3 4-4 5 5",
  file: "M15 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V7zM14 2v4a2 2 0 0 0 2 2h4",
  link: "M10 13a5 5 0 0 0 7.5.5l3-3a5 5 0 0 0-7-7l-1.7 1.7M14 11a5 5 0 0 0-7.5-.5l-3 3a5 5 0 0 0 7 7l1.7-1.7",
  plus: "M12 5v14M5 12h14",
  chev: "M15 18l-6-6 6-6",
  next: "M9 18l6-6-6-6",
  down: "M6 9l6 6 6-6",
  heart:
    "M20.8 4.6a5.5 5.5 0 0 0-7.8 0L12 5.7l-1-1.1a5.5 5.5 0 0 0-7.8 7.8l1 1.1L12 21l7.8-7.5 1-1.1a5.5 5.5 0 0 0 0-7.8z",
  more: "M12 5h.01M12 12h.01M12 19h.01",
  share: "M18 8a3 3 0 1 0 0-6 3 3 0 0 0 0 6zM6 15a3 3 0 1 0 0-6 3 3 0 0 0 0 6zM18 22a3 3 0 1 0 0-6 3 3 0 0 0 0 6zM8.6 13.5l6.8 4M15.4 6.5l-6.8 4",
  edit: "M4 21v-7M4 10V3M12 21v-9M12 8V3M20 21v-5M20 12V3M1 14h6M9 8h6M17 16h6",
  info: "M12 22a10 10 0 1 0 0-20 10 10 0 0 0 0 20zM12 16v-4M12 8h.01",
  trash:
    "M3 6h18M8 6V4a1 1 0 0 1 1-1h6a1 1 0 0 1 1 1v2M19 6l-1 14a2 2 0 0 1-2 2H8a2 2 0 0 1-2-2L5 6",
  pin: "M12 21s7-6.2 7-12a7 7 0 1 0-14 0c0 5.8 7 12 7 12zM12 11.5a2.5 2.5 0 1 0 0-5 2.5 2.5 0 0 0 0 5z",
  cam: "M3 8a2 2 0 0 1 2-2h2l2-2h6l2 2h2a2 2 0 0 1 2 2v10a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2zM12 17a4 4 0 1 0 0-8 4 4 0 0 0 0 8z",
};

export function bxSize(n) {
  if (n == null) return ["-", ""];
  const u = ["B", "KB", "MB", "GB"];
  let i = 0,
    v = n;
  for (; v >= 1024 && i < 3; ) (v /= 1024), i++;
  return [
    (i ? v.toFixed(v < 10 ? 2 : 1) : v) + " " + u[i],
    n.toLocaleString("ko-KR") + " bytes",
  ];
}

export function bxShutter(s) {
  if (s == null) return "-";
  return s >= 1 ? +s.toFixed(1) + "s" : "1/" + Math.round(1 / s) + "s";
}

export function bxDur(s) {
  if (s == null) return null;
  const t = Math.round(s),
    p = (n) => String(n).padStart(2, "0");
  return `${p(Math.floor(t / 3600))}:${p(Math.floor((t % 3600) / 60))}:${p(t % 60)}`;
}

export function bxBps(n) {
  return n == null
    ? null
    : n >= 1e6
      ? (n / 1e6).toFixed(n >= 1e7 ? 1 : 2) + " Mbps"
      : Math.round(n / 1e3) + " kbps";
}

export function bxFps(f) {
  return f == null ? null : Math.round(f * 100) / 100 + " fps";
}

export function bxChan(n, l) {
  if (n == null) return null;
  const nm = {
    1: "모노",
    2: "스테레오",
    6: "5.1",
    8: "7.1",
  }[n];
  return n + "채널" + (l ? ` (${l})` : nm ? ` (${nm})` : "");
}

export function bxDevSrc(dv) {
  if (!dv || (!dv.make && !dv.model)) return null;
  if ((dv.inferred || []).includes("make") && !dv.model)
    return "파일 이름으로 추정 (정확하지 않을 수 있어요)";
  const m = { tag: "파일 태그" },
    u = [
      ...new Set(
        ["make", "model"]
          .map((k) => dv.sources && dv.sources[k])
          .filter(Boolean)
          .map((x) => m[x] || x),
      ),
    ];
  return u.length
    ? u.join(", ") +
        ((dv.inferred || []).length ? " (일부는 추정)" : "")
    : null;
}

export function bxCodec(c) {
  if (!c || (!c.name && !c.display)) return null;
  return c.display && c.name && c.display !== c.name
    ? `${c.display} (${c.name})`
    : c.display || c.name;
}

export const BX_TSRC = {
  "com.apple.quicktime.creationdate":
    "촬영 시각 태그 (QuickTime)",
  "format.creation_time": "컨테이너 생성 시각",
  "stream.creation_time":
    "영상 스트림 생성 시각",
  "format.date": "날짜 태그",
};

export const BX_SKIP = ".bx-sheet,.bx-top,.bx-foot",
  BX_CHROME = ".bx-top,.bx-foot";

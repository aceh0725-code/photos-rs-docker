// 사진 칸 하나의 썸네일 (예전 Ip). 예전 ThumbInner 컴포넌트와 같은 DOM·클래스를 만들되,
// 칸마다 상태·파생값·효과를 만들지 않고 DOM 을 직접 다룬다 (스크롤할 때 칸을 새로 만드는 비용이 가장 크다).
// 사진(item)이나 크기(size)가 바뀌면 붙인 곳이 처음부터 다시 만든다 ({@attach} 가 다시 돈다).
import { sh } from "./core/shared.js";
import { thumbUrl } from "./core/media.js";
import { clockText, THUMB_MAX_TRIES, THUMB_RETRY_STEP_MS, THUMB_RETRY_MAX_MS } from "./core/geometry.js";
import { gxIs360, GX360_D } from "./core/pano.js";
import { thumbWant, BATCH } from "./thumbs.js";
import { placeholderLater } from "./placeholders.js";

const SVG = "http://www.w3.org/2000/svg";
function el(tag, cls, attrs) {
  const e = document.createElement(tag);
  if (cls) e.className = cls;
  if (attrs) for (const k in attrs) e.setAttribute(k, attrs[k]);
  return e;
}
function svg(tag, attrs) {
  const e = document.createElementNS(SVG, tag);
  for (const k in attrs) e.setAttribute(k, attrs[k]);
  return e;
}

const FADE = "pointer-events-none absolute inset-0 overflow-hidden transition-opacity duration-200 ";
const IMG = "relative h-full w-full object-cover transition-opacity duration-200 ";

/**
 * {@attach thumbTile(item, size, () => compact, () => hi, gt)} — root 는 예전과 같은 바깥 div.
 * compact·hi 는 바뀌어도 칸을 다시 만들지 않도록 함수로 받는다.
 */
export function thumbTile(i, u, lGet, hiGet, gt) {
  return (root) => {
    const base = thumbUrl(i.id, u);
    const seen = !!(sh.gl && sh.gl.has(base));
    const pv = seen ? null : (sh.gls && sh.gls.get(i.id)) || null;
    let ok = !gt || hiGet() || seen,
      tries = 0,
      m = false,
      ready = seen,
      blob = null,
      tk = null,
      rt,
      rt2,
      rt3,
      dead = false;
    const url = () => (tries === 0 ? base : `${base}${base.includes("?") ? "&" : "?"}r=${tries}`);

    // 흐린 자리표시 + 이전 크기 그림 (다 보이고 0.4초 뒤 치운다)
    let fade = null,
      prev = null,
      phOff = null;
    const addPh = (u) => {
      if (!fade || fade.firstChild) return;
      const ph = el("div", "absolute inset-0");
      ph.style.backgroundImage = `url(${u})`;
      ph.style.backgroundSize = "cover";
      ph.style.backgroundPosition = "center";
      fade.appendChild(ph);
    };
    {
      // 이미 받은 크기여도 흐린 자리표시를 먼저 깔아 둔다 (다시 열 때 칸이 위에서 아래로 따로따로 채워지지 않게). 그림이 바로 쓸 수 있으면 아래에서 곧바로 걷어낸다
      fade = el("div", FADE + (m ? "opacity-0" : "opacity-100"), { "aria-hidden": "true" });
      if (i.placeholder) addPh(i.placeholder);
      // 미리 받아 둔 가벼운 목록에서 온 칸은 자리표시를 따로 받아 그림이 오기 전이면 깐다 (lib/placeholders.js)
      else phOff = placeholderLater(i, (u) => !m && addPh(u));
      root.appendChild(fade);
      if (!seen && pv && pv !== base) {
        prev = el("img", "pointer-events-none absolute inset-0 h-full w-full object-cover", { src: pv, alt: "", "aria-hidden": "true", draggable: "false" });
        root.appendChild(prev);
      }
    }
    let img = el("img", IMG + (m ? "opacity-100" : "opacity-0"), { alt: "", fetchpriority: hiGet() ? "high" : "low", decoding: "async", draggable: "false" });
    root.appendChild(img);

    // 배지 (동영상 길이, 모션 포토, 360°). 모두 오른쪽 위 (0.55.12, 사용자 요청). 칸이 작아지면(compact) 작은 배지로 바꾼다
    let bv = null,
      bm = null,
      b3 = null;
    $effect(() => {
      const l = lGet();
      bv && bv.remove();
      bm && bm.remove();
      b3 && b3.remove();
      bv = bm = b3 = null;
      if (i.type === "video") {
        bv = el("div", l ? "gx-badge gx-badge-s" : "gx-badge");
        const s = svg("svg", { viewBox: "0 0 24 24", width: l ? 7 : 10, height: l ? 7 : 10, fill: "currentColor", "aria-hidden": "true" });
        s.appendChild(svg("path", { d: "M8 5v14l11-7z" }));
        bv.appendChild(s);
        if (!l && i.duration != null) bv.appendChild(el("span")).textContent = clockText(i.duration);
        root.appendChild(bv);
      }
      if (gxIs360(i)) {
        // 360° 배지: 동영상이면 길이 배지 맨 앞에 아이콘으로, 사진이면 오른쪽 위 (모션 배지가 있으면 그 왼쪽)
        const z = l ? 8 : 12;
        const s = svg("svg", { viewBox: "0 0 24 24", width: z, height: z, fill: "none", stroke: "currentColor", "stroke-width": "2.2", "stroke-linecap": "round", "stroke-linejoin": "round", "aria-hidden": "true" });
        s.appendChild(svg("path", { d: GX360_D }));
        if (bv) {
          s.setAttribute("class", "gx-b360i");
          bv.insertBefore(s, bv.firstChild);
        } else {
          b3 = el("div", (l ? "gx-b360 gx-b360-s" : "gx-b360") + (i.motion ? " gx-b360-sh" : ""), { "aria-hidden": "true" });
          b3.appendChild(s);
          root.appendChild(b3);
        }
      }
      if (i.motion) {
        bm = el("div", l ? "gx-mo gx-mo-s" : "gx-mo", { "aria-hidden": "true" });
        const z = l ? 9 : 13;
        const s = svg("svg", { viewBox: "0 0 24 24", width: z, height: z, fill: "none", stroke: "currentColor", "stroke-width": "2", "stroke-linecap": "round" });
        s.appendChild(svg("circle", { cx: "12", cy: "12", r: "2.4", fill: "currentColor" }));
        s.appendChild(svg("circle", { cx: "12", cy: "12", r: "6.2" }));
        s.appendChild(svg("circle", { cx: "12", cy: "12", r: "9.6", "stroke-dasharray": "2 3" }));
        bm.appendChild(s);
        root.appendChild(bm);
      }
    });

    const setSrc = () => {
      if (!img || !ok || !(ready || tries > 0)) return;
      const s = (tries === 0 && blob) || url();
      if (img.getAttribute("src") !== s) img.setAttribute("src", s);
    };
    const settle = () => {
      clearTimeout(rt3);
      rt3 = setTimeout(() => {
        // 다 보인 뒤 자리표시와 이전 그림을 치운다
        fade && fade.remove();
        prev && prev.remove();
        fade = prev = null;
      }, 400);
    };
    img.onload = () => {
      const E = sh.gl || (sh.gl = new Set());
      E.size > 4e3 && E.clear(), E.add(base);
      const M = sh.gls || (sh.gls = new Map());
      M.size > 3e3 && M.clear();
      M.set(i.id, url());
      if (!m) {
        m = true;
        img.className = IMG + "opacity-100";
        if (fade) fade.className = FADE + "opacity-0";
      }
      settle();
    };
    img.onerror = () => {
      if (tries >= THUMB_MAX_TRIES) {
        // 끝내 못 받은 칸
        const x = el("div", "flex h-full w-full items-center justify-center text-xs text-neutral-500", { role: "img", "aria-label": "불러오지 못한 사진" });
        x.innerHTML = '<svg viewBox="0 0 24 24" width="28" height="28" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M12 3L2 20h20z M12 10v4 M12 17h.01"/></svg>';
        img.replaceWith(x);
        img = null;
        return;
      }
      rt = setTimeout(() => {
        tries++;
        setSrc();
      }, Math.min(THUMB_RETRY_STEP_MS * (tries + 1), THUMB_RETRY_MAX_MS));
    };
    const go = () => {
      if (!BATCH) ready = true;
      if (ready || tk) return setSrc();
      tk = thumbWant(base, i.id, u);
      tk.p.then((v) => {
        if (dead) return;
        if (typeof v === "string") blob = v;
        ready = true;
        setSrc();
      });
    };
    if (ok) go();
    else
      rt2 = setTimeout(() => {
        ok = true;
        go();
      }, 450);
    // 메모리에 이미 있는 그림이면 첫 그리기 전에 바로 보인다 (자리표시 깜박임 없음)
    if (seen && img && img.complete && img.naturalWidth > 0) {
      m = true;
      img.className = IMG + "opacity-100";
      fade && fade.remove();
      prev && prev.remove();
      fade = prev = null;
    }

    // 화면 밖에서 만든 칸이 화면에 들어오면 바로 받는다. fetchpriority 도 예전처럼 따라 바꾼다
    $effect(() => {
      const h = hiGet();
      if (img) img.setAttribute("fetchpriority", h ? "high" : "low");
      if (h && !ok) {
        clearTimeout(rt2);
        ok = true;
        go();
      }
    });

    return () => {
      dead = true;
      phOff && phOff();
      clearTimeout(rt);
      clearTimeout(rt2);
      clearTimeout(rt3);
      tk && tk.cancel();
      blob && URL.revokeObjectURL(blob);
      if (img && !img.complete) img.src = "";
      root.textContent = "";
    };
  };
}

// 지도 나라·지역 묶음(cq): 켜고 끄기, 묶음 그리기, 고른 곳 사진 받기, 그곳으로 날아가기 (MapExplorer.svelte 에서 나눔, FE-3).
import { csrfToken } from "../../lib/core/net.js";
import { mxPoint } from "../../lib/core/map-sheet.js";
import { mxSc } from "../../lib/core/map-data.js";
import { MX_HEAT } from "../../lib/core/map-heat.js";
import { mxCqLoad, mxCqCount, mxCqSubCount } from "../../lib/core/map-country.js";
import { mxCqYf, mxCqColsLoad, mxCqPhotos, mxCqLists, mxCqPacks, mxCqFc, MX_CQ_LAYERS } from "../../lib/core/map-cq.js";

/** @param {any} ctx Main.svelte 의 상태를 읽고 쓰는 묶음 (Main 의 ctx) */
export function useCluster(ctx) {
function cqVis(on) {
    ctx.C.data.cqOn = on;
    const m = ctx.C.map;
    if (!m) return;
    for (const id of MX_CQ_LAYERS)
      m.getLayer(id) &&
        m.setLayoutProperty(id, "visibility", on ? "visible" : "none");
    for (const [, id] of MX_HEAT)
      m.getLayer(id) &&
        m.setLayoutProperty(id, "visibility", on ? "none" : "visible");
    on && cqLayers();
  }
// 0.88.2 (앱과 같게): 나라 보기는 나라만(한국도 나라째로), 도시 보기는 나라마다 시·도(한국은 시·군·구).
// 도시 보기에서 경계 조각이 없는 나라는 나라째로 칠한다 (나라 층에서 조각이 있는 나라만 뺀다)
function cqLayers() {
    const m = ctx.C.map;
    if (!m || !ctx.C.data.cqOn) return;
    const city = ctx.cqMode === "city";
    for (const id of ["mx-cq-k-f", "mx-cq-k-l", "mx-cq-hk-f", "mx-cq-hk-l", "mx-cq-ka-l"])
      try {
        m.getLayer(id) && m.setLayoutProperty(id, "visibility", city ? "visible" : "none");
      } catch { /* 의도: 지도가 이미 정리됐으면 건너뜀 */ }
    const cov = city ? [...(ctx.C.cqSubIso || [])] : [];
    const f = cov.length ? ["!", ["in", ["get", "id"], ["literal", cov]]] : null;
    for (const id of ["mx-cq-c-f", "mx-cq-c-l"])
      try {
        m.getLayer(id) && m.setFilter(id, f);
      } catch { /* 의도: 지도가 이미 정리됐으면 건너뜀 */ }
  }
async function cqRun(tok) {
    const q = mxSc !== "all" ? "?scope=" + encodeURIComponent(mxSc) : "";
    const [G2, v, pk] = await Promise.all([
      mxCqLoad(),
      fetch("/api/map/visited-cells" + q, { credentials: "same-origin" }).then(
        (r) => {
          if (!r.ok) throw new Error("cells");
          return r.json();
        },
      ),
      fetch("/api/geo/packs", { credentials: "same-origin" })
        .then((r) => (r.ok ? r.json() : null))
        .catch(() => null),
    ]);
    if (ctx.C.cqTok !== tok) return;
    const cells = v.cells || [];
    await new Promise((res) => mxCqCount(G2, cells, res));
    if (ctx.C.cqTok !== tok) return;
    const avail = new Set(((pk && pk.packs) || []).map((p) => p.iso)),
      seen = G2.c.filter((r) => r.n > 0).map((r) => r.f.properties.id);
    await mxCqPacks(
      G2,
      seen.filter((i) => i !== "KOR" && avail.has(i) && !(G2.p && G2.p[i])),
    );
    if (ctx.C.cqTok !== tok) return;
    await new Promise((res) => mxCqSubCount(G2, cells, res));
    if (ctx.C.cqTok !== tok) return;
    const cf = mxCqFc(G2.c),
      kf = mxCqFc(G2.sub);
    ctx.C.data.cqC = cf;
    ctx.C.data.cqK = kf;
    ctx.C.data.cqKa = {
      type: "FeatureCollection",
      features: G2.sub.map((r) => r.f),
    };
    ctx.C.cqSubIso = new Set(kf.features.map((f) => f.properties.iso));
    ctx.C.cqG = G2;
    const m = ctx.C.map;
    if (m) {
      m.getSource("mx-cq-c") && m.getSource("mx-cq-c").setData(cf);
      m.getSource("mx-cq-k") && m.getSource("mx-cq-k").setData(kf);
      m.getSource("mx-cq-ka") && m.getSource("mx-cq-ka").setData(ctx.C.data.cqKa);
    }
    cqVis(true);
    const nm = (iso) => {
      const r = G2.c.find((x) => x.f.properties.id === iso);
      return r ? r.f.properties.n : iso;
    };
    const by = [];
    for (const iso of new Set(G2.sub.map((r) => r.iso))) {
      const a = G2.sub.filter((r) => r.iso === iso);
      by.push([nm(iso), a.filter((r) => r.n > 0).length, a.length]);
    }
    by.sort((a, b2) => b2[1] - a[1]);
    const miss = seen.filter((i) => i !== "KOR" && !avail.has(i));
    const st = (pk && pk.status) || {};
    const bad = miss.filter((i) => st[i] && st[i].state === "fail");
    ctx.C.cqMiss = miss;
    ctx.C.cqCanFetch = !!(pk && pk.can_fetch);
    ctx.C.cqLvd = 90 / Math.pow(2, v.level || 13);
    bad.length &&
      console.warn(
        "geo pack 실패",
        bad.map((i) => i + " " + (st[i].msg || "")).join(", "),
      );
    ctx.setCq((o) => ({
      st: "ready",
      tab: (o && o.tab) || "c",
      L: mxCqLists(G2),
      lvd: 90 / Math.pow(2, v.level || 13),
      yc: v.years || {},
      nC: cf.features.length,
      nK: kf.features.length,
      by: by.filter((x) => x[1] > 0).slice(0, 4),
      miss: miss.map((i) => [i, nm(i)]),
      bad: bad.map((i) => nm(i)),
      cols: (o && o.cols) || mxCqColsLoad(),
      note: o && o.note,
      sel: o && o.sel,
    }));
    if (ctx.cqMode === "city") cityFetch(tok);
    // 경계 조각을 받아 다시 칠할 때는 지도를 옮기지 않는다
    const first = ctx.C.cqFitTok !== tok;
    ctx.C.cqFitTok = tok;
    first && cqFit(tok);
  }
// 0.88.7 (앱 0.21.19 와 같게): 메뉴에서 나라·도시 보기로 바꿀 때만 옮긴다. 폰은 위치 권한이 이미 있으면 현재 위치로
// (나라 4.5, 도시 8), 위치를 모르면 사진이 있는 나라 전체에 맞춘다. 권한을 새로 묻지는 않는다
function cqFit(tok) {
    const m = ctx.C.map, G2 = ctx.C.cqG;
    if (!m || !G2) return;
    const all = () => ctx.C.cqTok === tok && cqFitAll(m, G2);
    if (ctx.desk || !navigator.geolocation || !navigator.permissions) return void all();
    navigator.permissions
      .query({ name: "geolocation" })
      .then((st) => {
        if (st.state !== "granted") return all();
        navigator.geolocation.getCurrentPosition(
          (p) => {
            if (ctx.C.cqTok !== tok || !ctx.C.map) return;
            const { latitude: la, longitude: lo } = p.coords;
            ctx.C.data.me = mxPoint(la, lo);
            m.getSource("mx-me") && m.getSource("mx-me").setData(ctx.C.data.me);
            try {
              m.easeTo({ center: [lo, la], zoom: ctx.cqMode === "city" ? 8 : 4.5, duration: 350 });
            } catch { /* 의도: 지도·WebGL 객체가 이미 정리된 뒤에 불려도 무시 */ }
          },
          all,
          { enableHighAccuracy: false, timeout: 4e3, maximumAge: 3e5 },
        );
      })
      .catch(all);
  }
function cqFitAll(m, G2) {
    const kf = ctx.C.data.cqK;
    const vis2 = (kf && kf.features.length ? G2.sub : G2.c).filter((r) => r.n);
    if (vis2.length) {
      let w = 180,
        e = -180,
        s = 90,
        n = -90;
      for (const r of vis2) {
        w = Math.min(w, r.bb[0]);
        e = Math.max(e, r.bb[2]);
        s = Math.min(s, r.bb[1]);
        n = Math.max(n, r.bb[3]);
      }
      // 폰(앱과 같게): 사진이 있는 위치 칸을 모두 담게 맞춘다 (사방 1도 여유)
      if (!ctx.desk) {
        let a = 90, b = -90, c = 180, d = -180;
        for (const r of G2.c) for (const x of r.cl || []) {
          a = Math.min(a, x[0]); b = Math.max(b, x[0]); c = Math.min(c, x[1]); d = Math.max(d, x[1]);
        }
        if (a <= b) {
          try {
            m.fitBounds([[Math.max(-180, c - 1), Math.max(-80, a - 1)], [Math.min(180, d + 1), Math.min(80, b + 1)]], { padding: 80, duration: 350 });
            return;
          } catch { /* 의도: 지도·WebGL 객체가 이미 정리된 뒤에 불려도 무시 */ }
        }
      }
      try {
        const cw = m.getContainer().clientWidth || 400;
        m.easeTo({
          center: [10, 22],
          zoom: Math.max(0.7, Math.min(2, Math.log2(cw / 340) + 0.9)),
          duration: 700,
        });
      } catch { /* 의도: 지도·WebGL 객체가 이미 정리된 뒤에 불려도 무시 */ }
    }
  }
async function cqToggle() {
    if (ctx.cq) {
      ctx.C.cqTok = (ctx.C.cqTok || 0) + 1;
      ctx.C.cqPv && (ctx.C.cqPv.on = false);
      cqVis(false);
      ctx.setCq(null);
      ctx.setLoc(null);
      return;
    }
    if (ctx.tmOn) {
      ctx.setTmOn(false);
      ctx.setTimeWin(null, true);
    }
    const tok = (ctx.C.cqTok = (ctx.C.cqTok || 0) + 1);
    ctx.setCq({ st: "load" });
    try {
      await cqRun(tok);
    } catch {
      if (ctx.C.cqTok === tok) {
        ctx.setCq(null);
        ctx.toast(
          "나의 발자취를 불러오지 못했어요",
        );
      }
    }
  }
// 0.88.2 (앱 MapScreen cityNote 와 같게): 도시 보기에서 경계 조각이 없는 가 본 나라를 서버에 받아 달라고 하고(20나라씩),
// 8초마다 다시 보며 받아진 나라부터 시·도로 다시 칠한다. 새로 맡긴 것이 있으면 15번, 없으면 2번까지만 본다 (끝없이 묻지 않는다)
async function cityFetch(tok) {
    if (ctx.C.cityTok === tok) return;
    ctx.C.cityTok = tok;
    const note = (t) => ctx.cq && ctx.C.cqTok === tok && ctx.setCq((o) => (o && o.note !== t ? { ...o, note: t } : o));
    const stop = () => {
      if (ctx.C.cityTok === tok) ctx.C.cityTok = null;
    };
    let rounds = 0;
    const want = ctx.C.cqMiss || [];
    if (want.length && ctx.C.cqCanFetch) {
      const hd = { "content-type": "application/json" };
      if (csrfToken) hd["X-CSRF-Token"] = csrfToken;
      for (let i = 0; i < want.length; i += 20) {
        try {
          const r = await fetch("/api/geo/fetch", { method: "POST", headers: hd, credentials: "same-origin", body: JSON.stringify({ isos: want.slice(i, i + 20) }) });
          if (r.ok && ((await r.json()).queued || []).length) rounds = 15;
        } catch { /* 의도: 받기를 맡기지 못하면 있는 조각만으로 칠한다 */ }
      }
      // 이미 받는 중인 나라는 queued 에 들지 않으니 조금은 기다려 본다
      if (!rounds) rounds = 2;
    }
    for (let round = 0; ; round++) {
      if (ctx.C.cqTok !== tok || ctx.cqMode !== "city") return stop();
      const miss = ctx.C.cqMiss || [];
      if (!miss.length) return note(null), stop();
      if (round >= rounds) return note(`${miss.length}개 나라는 도시 경계가 없어 나라째로 칠했어요`), stop();
      note(`도시 경계를 받는 중이에요 (${miss.length}개 나라)`);
      await new Promise((res) => setTimeout(res, 8e3));
      if (ctx.C.cqTok !== tok) return stop();
      try {
        const pk = await fetch("/api/geo/packs", { credentials: "same-origin" }).then((r) => r.json());
        const got = new Set((pk.packs || []).map((p) => p.iso));
        if (miss.some((i) => got.has(i))) await cqRun(tok);
      } catch { /* 의도: 이번에 못 보면 다음 차례에 다시 본다 */ }
    }
  }
function cqPick(e) {
    const m = ctx.C.map;
    if (!m || !ctx.C.data.cqOn) return;
    const f = m.queryRenderedFeatures(e.point, {
      layers: ["mx-cq-k-f", "mx-cq-c-f"].filter((id) => m.getLayer(id)),
    })[0];
    if (!f) {
      ctx.setCq((o) =>
        o && o.st === "ready" ? { ...o, sel: null, view: false } : o,
      );
      ctx.setLoc(null);
      return;
    }
    const kr = f.layer.id === "mx-cq-k-f";
    // 폰(앱과 같게): 누르면 아래 카드에 그곳의 요약만. 사진은 카드의 "사진 보기"로
    (ctx.onPick || cqFly)({
      name: f.properties.name,
      n: f.properties.n,
      id: f.properties.id,
      kr,
      yy: mxCqYf,
    });
  }
function cqBack() {
    ctx.C.cqPv && (ctx.C.cqPv.on = false);
    ctx.setLoc(null);
    ctx.setCq((o) => (o ? { ...o, view: false, pv: null } : o));
    ctx.bodyR.current && (ctx.bodyR.current.scrollTop = 0);
  }
function cqFly(it) {
    const G2 = ctx.C.cqG,
      r =
        G2 && (it.kr ? G2.sub : G2.c).find((x) => x.f.properties.id === it.id),
      yi0 = it.yy ? Math.min(30, Math.max(0, it.yy - 2e3)) : 0,
      yy = r && it.yy && (r.ym >> yi0) & 1 ? it.yy : 0,
      sid = (it.kr ? "k" : "c") + it.id + (yy ? "@" + yy : "");
    if (yy && !r.ynb) it = { ...it, n: (r.yn && r.yn[yi0]) || 0 };
    ctx.C.cqPv && (ctx.C.cqPv.on = false);
    const live = (ctx.C.cqPv = { on: true });
    ctx.setCq((o) =>
      o && o.st === "ready"
        ? {
            ...o,
            sel: { name: it.name, n: it.n, id: it.id, kr: it.kr, yy },
            view: true,
            pv: { id: sid, items: [], done: 0, total: 1, busy: !!r, fail: 0 },
          }
        : o,
    );
    ctx.bodyR.current && (ctx.bodyR.current.scrollTop = 0);
    ctx.C.cqSelR = r || null;
    if (r)
      mxCqPhotos(
        yy ? { ...r, yy } : r,
        ctx.C.cqLvd || 0.011,
        live,
        (items, done, total, end, fail) => {
          live.on &&
            ctx.setCq((o) =>
              o && o.pv && o.pv.id === sid
                ? {
                    ...o,
                    pv: { id: sid, items, done, total, busy: !end, fail },
                  }
                : o,
            );
        },
      );
    // 폰(앱과 같게): 사진은 따로 화면으로 보므로 지도는 움직이지 않는다
    if (r && ctx.C.map && ctx.desk) {
      let bb = r.bb;
      if (!it.kr && G2) {
        let w = 180,
          e = -180,
          s = 90,
          n = -90;
        const grow = (a, b2, c2, d2) => {
          if (a < w) w = a;
          if (c2 > e) e = c2;
          if (b2 < s) s = b2;
          if (d2 > n) n = d2;
        };
        const subs = G2.sub.filter((x) => x.iso === it.id && x.n > 0);
        if (subs.length)
          for (const x of subs) grow(x.bb[0], x.bb[1], x.bb[2], x.bb[3]);
        else for (const c2 of r.cl || []) grow(c2[1], c2[0], c2[1], c2[0]);
        if (w <= e && s <= n) bb = [w, s, e, n];
      }
      if (yy) {
        let w = 180,
          e = -180,
          s = 90,
          n = -90;
        for (const c2 of r.cl || []) {
          if (!((c2[4] >> yi0) & 1)) continue;
          if (c2[1] < w) w = c2[1];
          if (c2[1] > e) e = c2[1];
          if (c2[0] < s) s = c2[0];
          if (c2[0] > n) n = c2[0];
        }
        if (w <= e && s <= n) {
          const q = 0.04;
          bb = [w - q, s - q, e + q, n + q];
        }
      }
      const bt = ctx.deskR.current
        ? 40
        : Math.round((window.innerHeight || 700) * 0.42);
      const go = (dur) => {
        const m = ctx.C.map,
          box = [
            [bb[0], bb[1]],
            [bb[2], bb[3]],
          ];
        try {
          m.resize();
        } catch { /* 의도: 지도가 이미 정리됐으면 건너뜀 */ }
        for (const pd of [
          { top: 90, left: 80, right: 80, bottom: 90 },
          { top: 40, left: 40, right: 40, bottom: 40 },
          { top: 8, left: 12, right: 12, bottom: 8 },
          0,
        ]) {
          try {
            if (m.cameraForBounds(box, { padding: pd, maxZoom: 9.5 })) {
              m.fitBounds(box, { padding: pd, maxZoom: 9.5, duration: dur });
              return;
            }
          } catch { /* 의도: 지도·WebGL 객체가 이미 정리된 뒤에 불려도 무시 */ }
        }
        try {
          m.flyTo({
            center: [(bb[0] + bb[2]) / 2, (bb[1] + bb[3]) / 2],
            zoom: Math.min(6, m.getZoom() + 1),
            duration: dur,
          });
        } catch { /* 의도: 지도·WebGL 객체가 이미 정리된 뒤에 불려도 무시 */ }
      };
      go(1600);
      clearTimeout(ctx.C.cqFlyT);
      ctx.C.cqFlyT = setTimeout(() => {
        if (live.on) go(900);
      }, 700);
    }
  }
  return { cqVis, cqToggle, cqPick, cqBack, cqFly, cqLayers, cityFetch, cqFit };
}

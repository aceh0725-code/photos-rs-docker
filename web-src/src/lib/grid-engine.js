// 타임라인 가변 블록 그리드 엔진 (sh.GxGE).
// public/assets/ge-p1.js 를 모듈로 옮긴 것이다. 동작은 같고, 시작할 때 lib/core/boot.js 가 install() 을 한 번 부른다.
import { sh } from "./core/shared.js";
/* 타임라인 가변 블록 그리드 엔진 (0.33.0)
 * 개발정의서(타임라인 가변 블록 그리드 엔진)의 모듈 나눔을 그대로 따른다.
 *   3.1 사진 데이터 어댑터   toPhotoEntities
 *   3.2 줌 단계 컨트롤러     zoomValueOf / segmentAt / snapTarget
 *   3.3 레이아웃 생성기      zoomLevelConfig / generateLayout (+ canPlaceBlock / occupyBlock / 캐시)
 *   3.4 블록 매퍼            mapBlocks
 *   3.5 전환 계획기          createTransitionPlan / evaluateTransition / detectTransitionCollision / validateTransitionPlan
 *   3.6 사진 전환 렌더러     (DOM) Renderer
 *   3.7 가상화 렌더러        intersects / 계획 안의 공간 색인 / 타일 풀
 *   3.8 타임라인 연결층      attach(scroller, adapter) — 번들의 타임라인이 부른다
 * 계산 부분(DOM 없음)은 node 에서 그대로 시험한다 (web/tests/ge.test.js).
 *
 * 좌표계 (13.1)
 *   콘텐츠 좌표: 타임라인 목록 맨 위(첫 날짜 머리글 위쪽 끝)가 (0,0). 레이아웃 스냅샷의 rect 는 모두 이 좌표.
 *   뷰포트 좌표: 스크롤 상자의 보이는 영역 왼쪽 위가 (0,0).  viewportY = contentY + offsetY - scrollY  (offsetY = 목록 위 머리 영역 높이)
 *   화면 좌표:   브라우저 창 기준.                        screenY = viewportY + viewportTop
 */
export function install() {
  (function (root) {
  "use strict";
  var ALGO_VERSION = 3;
  var SIZES = { "1x1": [1, 1], "2x2": [2, 2], "2x3": [2, 3], "3x2": [3, 2], "3x3": [3, 3] };   // [가로 칸 수, 세로 칸 수] — "3x2" 는 가로 3칸·세로 2칸(가로형)

  function LayoutError(code, msg) { var e = new Error(code + (msg ? ": " + msg : "")); e.name = "LayoutError"; e.code = code; return e; }
  function clamp01(x) { return x < 0 ? 0 : x > 1 ? 1 : x; }
  function lerp(from, to, progress) { return from + (to - from) * progress; }
  function interpolateRect(from, to, progress) {
    var p = clamp01(progress);
    return { x: lerp(from.x, to.x, p), y: lerp(from.y, to.y, p), width: lerp(from.width, to.width, p), height: lerp(from.height, to.height, p) };
  }
  function intersects(a, b) { return a.x < b.x + b.width && b.x < a.x + a.width && a.y < b.y + b.height && b.y < a.y + a.height; }
  function overlapArea(a, b) {
    var w = Math.min(a.x + a.width, b.x + b.width) - Math.max(a.x, b.x), h = Math.min(a.y + a.height, b.y + b.height) - Math.max(a.y, b.y);
    return w > 0 && h > 0 ? w * h : 0;
  }
  function hash100(s) { var h = 0; s = String(s); for (var i = 0; i < s.length; i++) h = (h * 31 + s.charCodeAt(i)) | 0; return Math.abs(h) % 100; }

  /* ===================== 3.1 사진 데이터 어댑터 ===================== */
  /* 기존 사진(item: id, taken_at, width, height ...)을 엔진 데이터로 바꾼다.
   * - 순서: 서버가 준 순서(촬영 시각 내림차순)를 그대로 쓴다. 혹시 어긋난 곳이 있으면 (촬영 시각 내림차순, 받은 순서) 로 안정 정렬해
   *   결정론적으로 만든다. index 는 원래 목록의 자리라서 사진 열기(P(index)) 같은 기존 기능이 그대로 쓴다.
   * - 같은 사진 번호가 두 번 오면 뒤의 것은 버린다(스냅샷 안 중복 금지). 버린 수를 알려 준다.
   * - 종횡비가 없거나 이상하면 1 로 두고 표시해 둔다(레이아웃 생성기는 양수 유한값만 받는다). */
  var verMap = typeof WeakMap === "function" ? new WeakMap() : null, verSeq = 0;
  function dataVersionOf(items) {
    if (!verMap) return ++verSeq;
    var v = verMap.get(items);
    if (!v) { v = ++verSeq; verMap.set(items, v); }
    return v;
  }
  function toPhotoEntities(items, dataVersion) {
    var out = [], seen = new Set(), dup = 0, sorted = true, badAspect = 0, prev = Infinity;
    for (var i = 0; i < items.length; i++) {
      var it = items[i], id = String(it.id);
      if (seen.has(id)) { dup++; continue; }
      seen.add(id);
      var t = Date.parse(it.taken_at || it.captureTime || "") || 0;
      var ar = it.width > 0 && it.height > 0 ? it.width / it.height : NaN;
      if (!(ar > 0 && isFinite(ar))) { ar = 1; badAspect++; }
      ar = Math.min(4, Math.max(0.25, ar));
      if (t > prev) sorted = false;
      prev = t;
      out.push({ photoId: id, captureTime: t, sortKey: "", aspectRatio: ar, thumbnailKey: id, dataVersion: dataVersion, index: i, item: it });
    }
    if (!sorted) out.sort(function (a, b) { return b.captureTime - a.captureTime || a.index - b.index; });
    for (var k = 0; k < out.length; k++) out[k].sortKey = String(k).padStart(9, "0");   // 정렬이 끝난 자리 = 결정론적 정렬 키
    return { photos: out, duplicates: dup, resorted: !sorted, badAspect: badAspect };
  }

  /* ===================== 5. 줌 단계 설정 ===================== */
  /* 기존 열 수 단계(3·4·5·7)를 그대로 쓰고, 단계마다 허용 블록·선호 블록·빈도를 정한다.
   * featureRate: 큰 칸 후보가 되는 사진의 비율(사진 번호 해시로 결정 → 단계가 바뀌어도 같은 사진이 후보로 남는다).
   * 큰 칸이 되는 사진은 단계마다 선호 크기·남은 열·종횡비 점수가 달라서 1×1 → 2×3 → 3×3 → 2×2 처럼 바뀔 수 있다. */
  var LEVEL_POLICY = {
    3: { allowed: ["1x1", "2x2", "2x3", "3x2"], preferred: ["2x2"], featureRate: 0.12, minRun: 5 },
    4: { allowed: ["1x1", "2x2", "2x3", "3x2", "3x3"], preferred: ["2x2"], featureRate: 0.2, minRun: 4 },
    5: { allowed: ["1x1", "2x2", "2x3", "3x2", "3x3"], preferred: ["3x3"], featureRate: 0.24, minRun: 4 },
    7: { allowed: ["1x1", "2x2", "2x3", "3x2"], preferred: ["2x2"], featureRate: 0.1, minRun: 8 },
    9: { allowed: ["1x1", "2x2", "2x3", "3x2"], preferred: ["2x2"], featureRate: 0.1, minRun: 9 },
    12: { allowed: ["1x1", "2x2", "3x3"], preferred: ["2x2"], featureRate: 0.08, minRun: 12 },
  };
  var WEIGHTS = { aspect: 1, size: 0.35, whitespace: 0.8, featureMiss: 0.55 };
  function zoomLevelConfig(level, columnCount, viewport, extra) {
    extra = extra || {};
    var pol = extra.policy || LEVEL_POLICY[columnCount] || { allowed: ["1x1"], preferred: ["1x1"], featureRate: 0, minRun: 1e9 };
    var dpr = viewport.dpr || 1, gap = Math.round((viewport.gap || 0) * dpr) / dpr;
    var cw = Math.max(1, (viewport.width - gap * (columnCount - 1)) / columnCount);
    var allowed = pol.allowed.filter(function (s) { return SIZES[s][0] <= columnCount; });
    var areaOf = function (s) { return SIZES[s][0] * SIZES[s][1]; };
    return {
      level: level, columnCount: columnCount,
      preferredBlockSizes: pol.preferred.slice(), allowedBlockSizes: allowed,
      minBlockSize: "1x1", maxBlockSize: allowed.reduce(function (m, s) { return areaOf(s) > areaOf(m) ? s : m; }, "1x1"),
      targetCellWidth: cw, targetCellHeight: Math.floor(cw * dpr) / dpr, gapX: gap, gapY: gap,
      featureRate: pol.featureRate, minRun: pol.minRun,
      weights: Object.assign({}, WEIGHTS, extra.weights || {}),
      groupBy: extra.groupBy || "day", headerHeight: viewport.headerHeight || 0, dpr: dpr, width: viewport.width,
    };
  }

  /* ===================== 6. 레이아웃 생성기 ===================== */
  /* 점유 격자: 행마다 열 수만큼 칸. cursor = 다음 사진이 놓일 첫 빈칸(행 우선). */
  function createOccupancy(columns) { return { columns: columns, rows: [], cursor: 0 }; }
  function cellTaken(occ, r, c) { var row = occ.rows[r]; return !!(row && row[c]); }
  /* 상태를 바꾸지 않는 검사 (6.3). 시간순 정책: 블록의 왼쪽 위는 반드시 지금 커서(첫 빈칸)여야 한다.
   * 그래야 읽는 순서(행 우선)로 블록의 왼쪽 위가 시간순과 같아지고, 커서 앞에 빈칸이 남지 않는다. */
  function canPlaceBlock(occ, row, column, rowSpan, columnSpan) {
    if (!(row >= 0) || !(column >= 0) || (row | 0) !== row || (column | 0) !== column) return false;
    if (!(rowSpan >= 1) || !(columnSpan >= 1)) return false;
    if (column + columnSpan > occ.columns) return false;
    if (row * occ.columns + column !== occ.cursor) return false;
    for (var r = row; r < row + rowSpan; r++) for (var c = column; c < column + columnSpan; c++) if (cellTaken(occ, r, c)) return false;
    return true;
  }
  function occupyBlock(occ, row, column, rowSpan, columnSpan) {
    for (var r = row; r < row + rowSpan; r++) {
      var a = occ.rows[r] || (occ.rows[r] = new Uint8Array(occ.columns));
      for (var c = column; c < column + columnSpan; c++) { if (a[c]) throw LayoutError("OCCUPIED", "cell taken " + r + "," + c); a[c] = 1; }
    }
    var cur = occ.cursor;
    while (cellTaken(occ, Math.floor(cur / occ.columns), cur % occ.columns)) cur++;
    occ.cursor = cur;
  }
  function freeCellsInRows(occ, r0, r1, fromIndex) {
    var n = 0;
    for (var r = r0; r < r1; r++) for (var c = 0; c < occ.columns; c++) if (r * occ.columns + c >= fromIndex && !cellTaken(occ, r, c)) n++;
    return n;
  }
  function blockAspect(cfg, cs, rs) {
    var w = cs * cfg.targetCellWidth + (cs - 1) * cfg.gapX, h = rs * cfg.targetCellHeight + (rs - 1) * cfg.gapY;
    return w / h;
  }
  /* 후보 하나의 점수 (5.4). 시간순 위반은 점수가 아니라 canPlaceBlock 에서 막는다. */
  function scoreCandidate(cfg, photo, size, featured, occ, remainingInSection) {
    var cs = SIZES[size][0], rs = SIZES[size][1], W = cfg.weights;
    var aspectError = Math.abs(Math.log(photo.aspectRatio / blockAspect(cfg, cs, rs)));
    var sizePenalty;
    if (size === "1x1") sizePenalty = 0;
    else {
      var pa = cfg.preferredBlockSizes.length ? SIZES[cfg.preferredBlockSizes[0]][0] * SIZES[cfg.preferredBlockSizes[0]][1] : 1;
      sizePenalty = Math.abs(Math.log((cs * rs) / pa));
    }
    var whitespacePenalty = 0;
    if (cs * rs > 1) {
      var r0 = Math.floor(occ.cursor / occ.columns);
      var free = freeCellsInRows(occ, r0, r0 + rs, occ.cursor) - cs * rs;   // 이 블록이 차지하는 행들에 남는 빈칸
      var holes = Math.max(0, free - remainingInSection);                    // 그 칸을 채울 사진이 구역에 모자라면 빈 공간이 된다
      whitespacePenalty = holes / (cs * rs);
    }
    return { size: size, cs: cs, rs: rs, aspectError: aspectError, sizePenalty: sizePenalty, whitespacePenalty: whitespacePenalty, orderingPenalty: 0,
      featureMiss: size === "1x1" && featured ? 1 : 0,
      totalCost: W.aspect * aspectError + W.size * sizePenalty + W.whitespace * whitespacePenalty + (size === "1x1" && featured ? W.featureMiss : 0) };
  }
  function sn(v, dpr) { return Math.round(v * dpr) / dpr; }
  /* generateLayout (6.1)
   * photos: toPhotoEntities 결과의 photos. sections: [{key, start, end, header}] (photos 의 구간, 머리글 정보) — 없으면 한 구역.
   * 실패하면 LayoutError 를 던지고, 불완전한 스냅샷은 돌려주지 않는다. */
  function generateLayout(photos, config, viewportMetrics, opts) {
    opts = opts || {};
    var cols = config.columnCount;
    if (!(cols >= 1) || (cols | 0) !== cols) throw LayoutError("BAD_COLUMNS", "columnCount " + cols);
    var dpr = config.dpr || 1, f = config.gapX, g = config.targetCellWidth, h1 = config.targetCellHeight, H = config.headerHeight;
    var sections = opts.sections || [{ key: "all", start: 0, end: photos.length, header: null }];
    var blocks = [], byId = new Map(), headers = [], bands = [], y = opts.y0 || 0, ids = [];
    var dv = photos.length ? photos[0].dataVersion : 0;
    for (var si = 0; si < sections.length; si++) {
      var sec = sections[si];
      if (sec.header) { headers.push({ key: sec.key, rect: { x: 0, y: y, width: viewportMetrics.width, height: H }, header: sec.header }); bands.push({ kind: "header", key: sec.key, y: y, height: H, header: sec.header }); y += H; }
      var occ = createOccupancy(cols), since = 1e9, secBlocks = [];
      for (var k = sec.start; k < sec.end; k++) {
        var ph = photos[k];
        if (!(ph.aspectRatio > 0 && isFinite(ph.aspectRatio))) throw LayoutError("BAD_ASPECT", "photo " + ph.photoId);
        if (byId.has(ph.photoId)) throw LayoutError("DUPLICATE_ID", "photo " + ph.photoId);
        if (opts.dataVersion != null && ph.dataVersion !== opts.dataVersion) throw LayoutError("DATA_CHANGED", "data version changed during layout");
        var featured = config.featureRate > 0 && hash100(ph.photoId) < config.featureRate * 100 && since >= config.minRun;
        var cr = Math.floor(occ.cursor / cols), cc = occ.cursor % cols, best = null;
        var cand = featured ? config.allowedBlockSizes : ["1x1"];
        for (var ci = 0; ci < cand.length; ci++) {
          var sz = cand[ci], cs = SIZES[sz][0], rs = SIZES[sz][1];
          if (!canPlaceBlock(occ, cr, cc, rs, cs)) continue;
          var sc = scoreCandidate(config, ph, sz, featured, occ, sec.end - k - 1);
          if (!best || sc.totalCost < best.totalCost - 1e-9) best = sc;
        }
        if (!best) {   // 모든 후보가 안 되면 더 작은 것부터 다시 (5.2-7,8)
          if (canPlaceBlock(occ, cr, cc, 1, 1)) best = scoreCandidate(config, ph, "1x1", false, occ, 0);
          else throw LayoutError("NO_CANDIDATE", "photo " + ph.photoId);
        }
        occupyBlock(occ, cr, cc, best.rs, best.cs);
        since = best.cs * best.rs > 1 ? 0 : since + 1;
        var L = sn(cc * (g + f), dpr), R = sn(cc * (g + f) + best.cs * g + (best.cs - 1) * f, dpr);
        var b = {
          blockId: (opts.layoutId || "L") + ":" + ph.photoId, photoId: ph.photoId, row: cr, column: cc, rowSpan: best.rs, columnSpan: best.cs,
          blockSize: best.size, rect: { x: L, y: y + cr * (h1 + f), width: R - L, height: sn(best.rs * h1 + (best.rs - 1) * f, dpr) },
          photoAspectRatio: ph.aspectRatio, index: ph.index, item: ph.item, sectionKey: sec.key, cost: best.totalCost,
        };
        blocks.push(b); secBlocks.push(b); byId.set(ph.photoId, b); ids.push(ph.photoId);
      }
      var nRows = occ.rows.length;
      /* 가상 스크롤용 띠: 블록이 가로지르지 않는 행 경계에서 자른다 */
      var r = 0, bi = 0;
      secBlocks.sort(function (a, b2) { return a.row - b2.row || a.column - b2.column; });
      while (r < nRows) {
        var end = r + 1, cells = [];
        var j = bi;
        for (; j < secBlocks.length && secBlocks[j].row < end; j++) { if (secBlocks[j].row + secBlocks[j].rowSpan > end) end = secBlocks[j].row + secBlocks[j].rowSpan; cells.push(secBlocks[j]); }
        bi = j;
        bands.push({ kind: "items", key: sec.key + ":" + r, y: y + r * (h1 + f), height: (end - r) * (h1 + f), row0: r, cells: cells });
        r = end;
      }
      y += nRows * (h1 + f);
    }
    var snap = {
      layoutId: opts.layoutId || "L" + cols, zoomLevel: config.level, layoutVersion: ALGO_VERSION, photoDataVersion: dv,
      columnCount: cols, cellWidth: g, cellHeight: h1, gapX: f, gapY: f,
      blocks: blocks, blockByPhotoId: byId, headers: headers, bands: bands,
      contentBounds: { x: 0, y: 0, width: viewportMetrics.width, height: y }, orderedPhotoIds: ids, config: config,
    };
    var v = validateLayout(snap, sections, photos);
    if (!v.ok) throw LayoutError("INVALID_LAYOUT", v.errors.join("; "));
    blocks.forEach(Object.freeze); headers.forEach(Object.freeze); Object.freeze(blocks); Object.freeze(ids);
    return Object.freeze(snap);
  }
  /* 6.2-11: 배치 결과 검증 — 시간순, 점유 충돌, 중복, 양수 크기, 모든 사진 배치 */
  function validateLayout(snap, sections, photos) {
    var errors = [], seen = new Set(), last = new Map();
    var expected = 0; sections.forEach(function (s) { expected += s.end - s.start; });
    if (snap.blocks.length !== expected) errors.push("placed " + snap.blocks.length + " of " + expected);
    var cellsBySec = new Map();
    snap.blocks.forEach(function (b, i) {
      if (seen.has(b.photoId)) errors.push("dup " + b.photoId); seen.add(b.photoId);
      if (!(b.rect.width > 0 && b.rect.height > 0)) errors.push("size " + b.photoId);
      var a = b.row * snap.columnCount + b.column, p = last.get(b.sectionKey);
      if (p != null && a <= p) errors.push("order " + b.photoId);
      last.set(b.sectionKey, a);
      var cs = cellsBySec.get(b.sectionKey) || new Set(); cellsBySec.set(b.sectionKey, cs);
      for (var r = b.row; r < b.row + b.rowSpan; r++) for (var c = b.column; c < b.column + b.columnSpan; c++) {
        var key = r * 64 + c;
        if (cs.has(key)) errors.push("overlap " + b.photoId); cs.add(key);
        if (c >= snap.columnCount) errors.push("col " + b.photoId);
      }
    });
    return { ok: !errors.length, errors: errors };
  }

  /* ===================== 7. 레이아웃 캐시 ===================== */
  var cache = new Map(), CACHE_MAX = 10;
  function cacheKey(p) { return [p.dataVersion, p.columns, Math.round(p.width * 100), p.gap, p.dpr, p.groupBy, p.tz, p.filterKey, p.headerHeight, ALGO_VERSION].join("|"); }
  function cacheGet(k) { var v = cache.get(k); if (v) { cache.delete(k); cache.set(k, v); } return v; }
  function cachePut(k, v) { cache.set(k, v); while (cache.size > CACHE_MAX) cache.delete(cache.keys().next().value); }
  function invalidate(pred) { Array.from(cache.keys()).forEach(function (k) { if (!pred || pred(k)) cache.delete(k); }); }
  /* layoutFor: 번들이 부르는 진입점. items·열 수·폭 → 스냅샷 + 기존 가상 스크롤 행(rows) 모양.
   * groupKey(item, groupBy) 와 header(key, groupBy, count) 는 번들의 기존 날짜 묶음 함수를 그대로 받는다. */
  /* 날짜 묶음(구역)마다 배치를 따로 기억한다. 구역끼리는 서로 영향을 주지 않으므로(구역마다 격자를 새로 시작),
   * 사진이 더 들어와도 바뀐 구역(보통 맨 끝 하나)만 다시 배치하고 나머지는 그대로 이어 붙인다. 결과는 한 번에 배치한 것과 같다. */
  var secCache = new Map(), SEC_MAX = 4000;
  var gkMemo = typeof WeakMap === "function" ? new WeakMap() : null;
  function groupKeyOf(p, item) {
    if (!gkMemo) return p.groupKey(item, p.groupBy);
    var m = gkMemo.get(item), k = p.tz + "|" + p.groupBy;
    if (m && m.k === k) return m.v;
    var v = p.groupKey(item, p.groupBy);
    gkMemo.set(item, { k: k, v: v });
    return v;
  }
  var idHash = typeof WeakMap === "function" ? new WeakMap() : null;
  function photoHash(ph) {
    var it = ph.item, v = idHash && it && typeof it === "object" ? idHash.get(it) : undefined;
    if (v === undefined) {
      var s = ph.photoId; v = 0;
      for (var j = 0; j < s.length; j++) v = (v * 31 + s.charCodeAt(j)) | 0;
      v = (v * 31 + Math.round(ph.aspectRatio * 1000)) | 0;
      // 0.82.0: 같은 id 로 다시 들어온 사진(같은 이름으로 다시 올림)은 파일 버전·모션 여부·종류가 바뀔 수 있다.
      // 기억해 둔 구역 배치는 칸마다 사진 항목을 들고 있어서, 이것이 빠지면 예전 항목(예: 모션 뱃지)이 그대로 쓰였다.
      if (it && typeof it === "object") {
        var e = String(it.ver == null ? "" : it.ver) + (it.motion ? "|m|" : "|-|") + (it.type || "");
        for (var q = 0; q < e.length; q++) v = (v * 31 + e.charCodeAt(q)) | 0;
      }
      if (idHash && it && typeof it === "object") idHash.set(it, v);
    }
    return v;
  }
  function secSig(photos, a, b) {
    var h = 0;
    for (var i = a; i < b; i++) h = (h * 33 + photoHash(photos[i])) | 0;
    return h;
  }
  function layoutFor(p) {
    var dv = dataVersionOf(p.items), key = cacheKey({ dataVersion: dv, columns: p.columns, width: p.width, gap: p.gap, dpr: p.dpr, groupBy: p.groupBy, tz: p.tz, filterKey: p.filterKey, headerHeight: p.headerHeight });
    var hit = cacheGet(key);
    if (hit) return hit;
    var t0 = now();
    var ent = toPhotoEntities(p.items, dv), photos = ent.photos, sections = [];
    for (var i = 0; i < photos.length;) {
      var k = groupKeyOf(p, photos[i].item), j = i + 1;
      while (j < photos.length && groupKeyOf(p, photos[j].item) === k) j++;
      sections.push({ key: "h:" + k, start: i, end: j, header: null, gk: k });
      i = j;
    }
    var cfg = zoomLevelConfig(p.level != null ? p.level : p.columns, p.columns, { width: p.width, gap: p.gap, dpr: p.dpr, headerHeight: p.headerHeight }, { groupBy: p.groupBy });
    var cfgKey = [p.columns, Math.round(p.width * 100), p.gap, p.dpr, p.groupBy, p.tz, p.headerHeight, ALGO_VERSION].join("|");
    var blocks = [], byId = new Map(), headers = [], bands = [], ids = [], rows = [], y = 0, made = 0;
    for (var si = 0; si < sections.length; si++) {
      var sec = sections[si], n = sec.end - sec.start;
      var ck = cfgKey + "|" + sec.key + "|" + sec.start + "|" + n + "|" + y + "|" + photos[sec.start].index + "|" + secSig(photos, sec.start, sec.end);
      var part = secCache.get(ck);
      if (!part) {
        sec.header = p.header(sec.gk, p.groupBy, n);
        var sub = photos.slice(sec.start, sec.end);
        var one = generateLayout(sub, cfg, { width: p.width }, { sections: [{ key: sec.key, start: 0, end: n, header: sec.header }], layoutId: "c" + p.columns + "v" + dv, dataVersion: dv, y0: y });
        part = { blocks: one.blocks, headers: one.headers, bands: one.bands, ids: one.orderedPhotoIds, rows: toRows(one), end: one.contentBounds.height };
        secCache.set(ck, part);
        made++;
      }
      for (var b = 0; b < part.blocks.length; b++) { blocks.push(part.blocks[b]); byId.set(part.blocks[b].photoId, part.blocks[b]); }
      Array.prototype.push.apply(headers, part.headers);
      Array.prototype.push.apply(bands, part.bands);
      Array.prototype.push.apply(ids, part.ids);
      Array.prototype.push.apply(rows, part.rows);
      y = part.end;
    }
    while (secCache.size > SEC_MAX) secCache.delete(secCache.keys().next().value);
    Object.freeze(blocks); Object.freeze(ids);
    var snap = Object.freeze({
      layoutId: "c" + p.columns + "v" + dv, zoomLevel: cfg.level, layoutVersion: ALGO_VERSION, photoDataVersion: dv,
      columnCount: cfg.columnCount, cellWidth: cfg.targetCellWidth, cellHeight: cfg.targetCellHeight, gapX: cfg.gapX, gapY: cfg.gapY,
      blocks: blocks, blockByPhotoId: byId, headers: headers, bands: bands,
      contentBounds: { x: 0, y: 0, width: p.width, height: y }, orderedPhotoIds: ids, config: cfg,
    });
    var out = { snapshot: snap, rows: rows, cellWidth: snap.cellWidth, ms: now() - t0, entities: ent, sectionsMade: made };
    if (stats) stats.layoutMs.push(out.ms);
    cachePut(key, out);
    return out;
  }
  /* 기존 가상 스크롤이 쓰는 행 모양 ({kind:"header"|"items", key, height, cells:[{item,index,left,top,width,height,big}]}) */
  function toRows(snap) {
    var rows = [], lastLabel = null;
    snap.bands.forEach(function (b) {
      if (b.kind === "header") { lastLabel = b.header.label; rows.push({ kind: "header", key: b.key, height: b.height, label: b.header.label, k: b.header.k, title: b.header.title, sub: b.header.sub, count: b.header.count }); return; }
      rows.push({ kind: "items", key: "r:" + b.key, height: b.height, label: lastLabel, ge: 1,
        cells: b.cells.map(function (c) { return { item: c.item, index: c.index, left: c.rect.x, width: c.rect.width, top: c.rect.y - b.y, height: c.rect.height, big: c.rowSpan * c.columnSpan > 1 ? c.rowSpan * c.columnSpan : 0, size: c.blockSize }; }) });
    });
    return rows;
  }

  /* ===================== 3.4 / 8. 블록 매퍼 ===================== */
  /* ===================== 3.5 / 9. 전환 계획 ===================== */
  /* 각 단계의 스크롤 위치: 기준점(사진 안의 한 점)이 같은 화면 위치에 오도록 (13.3). 스크롤 범위를 벗어나면 끝에 붙인다. */
  function scrollFor(snap, anchor, vp, extraHeight) {
    var total = snap.contentBounds.height + (extraHeight || 0) + vp.offsetY + (vp.bottomPad || 0), max = Math.max(0, total - vp.height);
    var want;
    if (anchor.mode === "topLeft") {
      var b0 = anchor.photoId && snap.blockByPhotoId.get(anchor.photoId);
      want = b0 ? b0.rect.y + vp.offsetY - anchor.viewportY : anchor.scrollY;
    } else {
      var b = anchor.photoId && snap.blockByPhotoId.get(anchor.photoId);
      if (b) want = b.rect.y + anchor.v * b.rect.height + vp.offsetY - anchor.viewportY;
      else if (anchor.tailIndex != null && snap.tail) { var tr = tailRect(snap.tail, anchor.tailIndex); want = tr.y + anchor.v * tr.height + vp.offsetY - anchor.viewportY; }
      else want = anchor.scrollY;
    }
    return Math.max(0, Math.min(max, want));
  }
  /* 아직 받지 못한 먼 과거(빈 칸) 구간. 사진 정보가 없으니 사진 번호(gi)만으로 정해지는 반복 무늬(모티프)로 칸을 나눈다.
   * 모티프는 같은 정책(단계별 허용·선호 블록, 후보 비율)으로 가짜 사진 일정 수를 배치해 만들고, 끝을 "빈 칸 없이 행이 딱 끊기는 곳"에서 잘라
   * 그 길이(items 개 사진, R 행)마다 되풀이한다. 그래서 먼 과거에서도 2×2·2×3·3×2·3×3 큰 칸이 섞여 나오고,
   * 번호 → 위치·위치 → 번호 계산이 모두 반복 횟수와 모티프 안 순번만으로 끝난다. */
  var motifCache = new Map();
  var MOTIF_N = 200, MOTIF_ASPECTS = [1, 1.5, 0.67, 1.33, 0.75, 1.78];
  function tailMotif(cols) {
    var hit = motifCache.get(cols);
    if (hit) return hit;
    var m = { cols: cols, R: 1, K: cols, items: null, rowEnd: null, cuts: null };
    try {
      var photos = [];
      for (var i = 0; i < MOTIF_N; i++) photos.push({ photoId: "m" + i, captureTime: 1e9 - i, sortKey: String(i), aspectRatio: MOTIF_ASPECTS[hash100("a" + i) % MOTIF_ASPECTS.length], dataVersion: 0, index: i, item: null });
      var cfg = zoomLevelConfig(cols, cols, { width: cols * 100, gap: 0, dpr: 1, headerHeight: 0 }, {});
      cfg.featureRate = Math.max(cfg.featureRate, 0.18); cfg.minRun = Math.min(cfg.minRun, 3);   // 머리글 없는 한 줄기라 날짜 묶음마다 새로 시작하는 효과를 후보 비율로 대신한다
      var snap = generateLayout(photos, cfg, { width: cols * 100 }, { layoutId: "motif" + cols });
      var bl = snap.blocks, nRows = 0;
      bl.forEach(function (b) { if (b.row + b.rowSpan > nRows) nRows = b.row + b.rowSpan; });
      // 행 경계 r 에서 자를 수 있나: r 행 앞의 블록이 모두 r 안에서 끝나고 그 안의 칸이 전부 찬다 (뒤 몇 행은 남기고 자른다)
      for (var r = nRows - 2; r >= 3; r--) {
        var ok = true, area = 0, kk = 0;
        for (var q = 0; q < bl.length; q++) { var b = bl[q]; if (b.row < r) { if (b.row + b.rowSpan > r) { ok = false; break; } area += b.rowSpan * b.columnSpan; kk++; } }
        if (ok && area === r * cols) { m.R = r; m.K = kk; break; }
      }
      m.items = bl.slice(0, m.K).map(function (b) { return { r: b.row, c: b.column, rs: b.rowSpan, cs: b.columnSpan }; });
    } catch (e) { m.items = null; }
    if (!m.items || m.K < 1) { m.R = 1; m.K = cols; m.items = []; for (var c0 = 0; c0 < cols; c0++) m.items.push({ r: 0, c: c0, rs: 1, cs: 1 }); }
    m.rowEnd = []; var mx = 0;
    m.items.forEach(function (it, j) { mx = Math.max(mx, it.r + it.rs); m.rowEnd[j] = mx; });
    m.cuts = [0];   // 띠(행 묶음) 경계: 블록이 가로지르지 않는 행 경계
    var cross = {}; m.items.forEach(function (it) { for (var rr = it.r + 1; rr < it.r + it.rs; rr++) cross[rr] = 1; });
    for (var r2 = 1; r2 < m.R; r2++) if (!cross[r2]) m.cuts.push(r2);
    m.cuts.push(m.R);
    motifCache.set(cols, m);
    return m;
  }
  function tailItemRect(t, m, p, j) {
    var it = m.items[j], pitch = t.w + t.gap, x = Math.round(it.c * pitch), x2 = Math.round((it.c + it.cs) * pitch - t.gap);
    return { x: x, y: t.y + (p * m.R + it.r) * t.rowH, width: x2 - x, height: it.rs * t.rowH - t.gap };
  }
  function tailRect(t, gi) {
    var m = t.motif || tailMotif(t.cols), k = Math.max(0, gi - t.start), p = Math.floor(k / m.K), j = k % m.K;
    return tailItemRect(t, m, p, j);
  }
  /* y0..y1 (콘텐츠 좌표) 에 걸치는 번호 범위 [a, b] */
  function tailRange(t, y0, y1) {
    if (!t || t.count <= 0) return null;
    var m = t.motif || tailMotif(t.cols), rr0 = Math.max(0, Math.floor((y0 - t.y) / t.rowH)), rr1 = Math.floor((y1 - t.y) / t.rowH);
    if (rr1 < 0) return null;
    var p0 = Math.floor(rr0 / m.R), p1 = Math.floor(rr1 / m.R), a = -1, b = -1, j;
    for (j = 0; j < m.K; j++) if (p0 * m.R + m.items[j].r + m.items[j].rs > rr0) { a = p0 * m.K + j; break; }
    if (a < 0) a = (p0 + 1) * m.K;
    for (j = m.K - 1; j >= 0; j--) if (p1 * m.R + m.items[j].r <= rr1) { b = p1 * m.K + j; break; }
    if (b < 0) b = p1 * m.K - 1;
    a += t.start; b = Math.min(t.start + t.count - 1, b + t.start);
    return a <= b ? [a, b] : null;
  }
  /* 콘텐츠 y 가 놓인 행의 첫 번호 (핀치 기준점) */
  function tailIndexAt(t, cy) { var r = tailRange(t, cy, cy); return r ? r[0] : t.start; }
  /* 번들의 가상 목록용 띠: [{base, n, height, cells:[{k, left, top, width, height, big}]}] — k 는 base 에서의 순번 */
  function tailBands(cols, count, w, gap) {
    var m = tailMotif(cols), rowH = Math.floor(w) + gap, t = { w: w, gap: gap, rowH: rowH, y: 0, cols: cols, motif: m }, out = [];
    var full = Math.floor(count / m.K), rem = count % m.K, periods = full + (rem ? 1 : 0);
    for (var p = 0; p < periods; p++) {
      var lim = p < full ? m.K : rem;
      for (var ci = 0; ci + 1 < m.cuts.length; ci++) {
        var r0 = m.cuts[ci], r1 = m.cuts[ci + 1], cells = [], first = -1, bottom = 0;
        for (var j = 0; j < lim; j++) {
          var it = m.items[j]; if (it.r < r0 || it.r >= r1) continue;
          var rc = tailItemRect(t, m, 0, j); if (first < 0) first = j;
          cells.push({ k: j - first, left: rc.x, top: rc.y - r0 * rowH, width: rc.width, height: rc.height, big: it.rs * it.cs > 1 ? it.rs * it.cs : 0 });
          bottom = Math.max(bottom, rc.y - r0 * rowH + rc.height);
        }
        if (!cells.length) continue;
        out.push({ base: p * m.K + first, n: cells.length, height: Math.min((r1 - r0) * rowH, bottom + gap), cells: cells, key: "s:" + p + ":" + r0 });
      }
    }
    return out;
  }
  /* 블록 찾기: 블록은 시간순(대체로 y 오름차순)으로 들어 있다. y 로 이분 탐색한 뒤 범위 밖으로 나갈 때까지 훑는다 (15.2 공간 색인). */
  function blocksInRange(snap, y0, y1) {
    var bl = snap.blocks, lo = 0, hi = bl.length, maxH = snap.cellHeight * 3 + snap.gapY * 2 + 1;
    while (lo < hi) { var m = (lo + hi) >> 1; if (bl[m].rect.y + maxH < y0) lo = m + 1; else hi = m; }
    var out = [];
    for (var i = lo; i < bl.length && bl[i].rect.y <= y1; i++) if (bl[i].rect.y + bl[i].rect.height >= y0) out.push(bl[i]);
    return out;
  }
  /* 경로 정책 후보. 줄이 다시 감기는 전환에서는 사진이 시간순 사슬을 따라 앞 사진이 비운 자리로 들어가므로,
   * 기준 사진에서 가까운 순서(오므릴 때) 또는 먼 순서(벌릴 때)로 출발을 조금씩 늦추면 서로 지나치는 일이 준다. */
  /* createTransitionPlan (9.1)
   * vp: {width, height, offsetY, overscan, bottomPad}  anchor: {mode, photoId|tailIndex, v, viewportY, scrollY}
   * 결과의 s/t 는 뷰포트 좌표(스크롤까지 반영)다. 렌더 범위(뷰포트 ± 여유)를 한 번이라도 지나는 블록만 담는다(가상화 12.1). */
  /* 한쪽 배치에만 있는 사진(전환 중 데이터가 바뀐 경우): 자기 사각형 자리에서 진행도에 맞춰 나타나거나(들어옴) 사라진다(나감).
   * 다른 사진과 같은 자리라는 이유로 짝을 짓지 않는다 (8.2-6). */
  /* ---- 충돌 (9.4) */
  /* 두 블록의 경로가 겹치는 진행도 구간과 최대 겹침 넓이. 위치가 진행도에 대해 구간별 직선이므로,
   * 꺾이는 점(창의 시작·끝, 두 변이 만나는 점)과 그 사이 중점에서만 보면 연속 구간 전체를 빠짐없이 판정한다. */
  var RA = [0, 0, 0, 0], RB = [0, 0, 0, 0], RC = [0, 0, 0, 0], RD = [0, 0, 0, 0];
  var CUTS = [0, 0, 0, 0, 0, 0];
  /* 지나가는 범위(swept box)가 겹치는 블록 쌍. 범위는 창과 무관하므로 계획마다 한 번만 구해 정책 비교·블록별 조정에 같이 쓴다. */
  /* 충돌이 가장 적은 경로 정책을 고른다. 모두 충돌하면 예외 정책(작은 블록을 위에 그려 가려지지 않게)을 적용하고 기록한다. */
  /* 블록별 경로 조정: 충돌에 많이 걸린 블록부터 출발·도착 시점(창)을 바꿔 보고, 이웃과의 겹침이 줄면 그대로 둔다.
   * 지나가는 범위(swept box)는 창과 무관하므로 이웃 후보는 한 번만 구한다. */
  /* 계획 안 공간 색인: 지나가는 세로 범위로 칸(버킷)을 나눠, 매 프레임 화면과 겹칠 수 있는 것만 본다 */
  /* evaluateTransition (9.1): 진행도 p 에서 렌더 범위 안 블록의 상태. 객체는 계획에 미리 만든 것을 고쳐 쓴다 (4.6). */
  var evalSeq = 0;

  /* ===================== 3.2 / 10. 줌 단계 컨트롤러 ===================== */
  /* 줌 값 = log(칸 너비). 열 수가 적을수록 칸이 커서 줌 값이 크다. 단계 사이에서는 연속 값이다 (10.2). */
  function zoomValueOf(cellWidth) { return Math.log(cellWidth); }
  function levelZooms(levels, width, gap) { return levels.map(function (c) { return zoomValueOf((width - gap * (c - 1)) / c); }); }
  /* 10.3: 줌 값이 들어 있는 두 단계와 그 사이 진행도 */
  function segmentAt(zs, z) {
    var n = zs.length;
    if (z >= zs[0]) return { sourceLevel: 0, targetLevel: 1, progress: 0 };
    if (z <= zs[n - 1]) return { sourceLevel: n - 2, targetLevel: n - 1, progress: 1 };
    for (var i = 0; i < n - 1; i++) if (z <= zs[i] && z >= zs[i + 1]) return { sourceLevel: i, targetLevel: i + 1, progress: (zs[i] - z) / (zs[i] - zs[i + 1]) };
    return { sourceLevel: 0, targetLevel: 1, progress: 0 };
  }
  /* 10.5: 손을 뗄 때 — 속도를 반영한 위치에서 가장 가까운 단계 */
  function snapTarget(zs, z, velocity) {
    var proj = z + (velocity || 0) * 0.12, best = 0, bd = Infinity;
    zs.forEach(function (v, i) { var d = Math.abs(v - proj); if (d < bd) { bd = d; best = i; } });
    return best;
  }

  /* ===================== 성능 측정 (15.4) ===================== */
  var stats = null;
  function now() { return typeof performance !== "undefined" && performance.now ? performance.now() : Date.now(); }
  function perfBegin(t0) { stats = { t0: t0, firstFrame: null, frames: [], work: [], drops: 0, layoutMs: [], planMs: [], active: [], decodes: 0, maxDecodes: 0, plans: 0, collide: [], mem: null }; return stats; }

  /* 레이아웃 스냅샷 + 먼 과거 빈 칸 구간(tail)을 묶은 "단계 보기". 스냅샷 자체는 불변이라 복사본에 tail 을 붙인다. */
  function viewOf(out, tail) {
    var k = tail ? [tail.start, tail.count, tail.cols].join(":") : "-";
    if (out.__v && out.__v.k === k) return out.__v.v;
    var snap = Object.assign({}, out.snapshot, { tail: tail || null }), v = { snap: snap, rows: out.rows };
    out.__v = { k: k, v: v };
    return v;
  }
  function makeTail(snap, start, count, cols, cellW, gap) {
    if (!(count > 0)) return null;
    var m = tailMotif(cols), rowH = Math.floor(cellW) + gap, full = Math.floor(count / m.K), rem = count % m.K;
    var rows = full * m.R + (rem ? m.rowEnd[rem - 1] : 0);
    return { start: start, count: count, cols: cols, w: cellW, gap: gap, rowH: rowH, y: snap.contentBounds.height, height: rows * rowH, motif: m };
  }
  var GE = {
    viewOf: viewOf, makeTail: makeTail,
    ALGO_VERSION: ALGO_VERSION, SIZES: SIZES, LEVEL_POLICY: LEVEL_POLICY, WEIGHTS: WEIGHTS,
    toPhotoEntities: toPhotoEntities, dataVersionOf: dataVersionOf, zoomLevelConfig: zoomLevelConfig,
    createOccupancy: createOccupancy, canPlaceBlock: canPlaceBlock, occupyBlock: occupyBlock, scoreCandidate: scoreCandidate,
    generateLayout: generateLayout, validateLayout: validateLayout, toRows: toRows, layoutFor: layoutFor, invalidate: invalidate, cacheSize: function () { return cache.size; },
    lerp: lerp, interpolateRect: interpolateRect, intersects: intersects, overlapArea: overlapArea,
    scrollFor: scrollFor,
    tailRect: tailRect, tailRange: tailRange, tailIndexAt: tailIndexAt, tailBands: tailBands, tailMotif: tailMotif, blocksInRange: blocksInRange,
    zoomValueOf: zoomValueOf, levelZooms: levelZooms, segmentAt: segmentAt, snapTarget: snapTarget,
    contentToViewport: function (cy, offsetY, scrollY) { return cy + offsetY - scrollY; },
    viewportToContent: function (vy, offsetY, scrollY) { return vy - offsetY + scrollY; },
    perfBegin: perfBegin, perf: function () { return stats; }, LayoutError: LayoutError, hash100: hash100,
  };
  if (typeof module !== "undefined" && module.exports) module.exports = GE;
  if (typeof window !== "undefined") sh.GxGE = Object.assign(sh.GxGE || {}, GE);
})();

  (function () {
  if (typeof window === "undefined" || typeof document === "undefined") return;
  var GE = sh.GxGE, STEP = 0.03, PAN0 = 10, MAXDEC = 12;
  var css = ".ge-layer{position:fixed;overflow:hidden;pointer-events:none;z-index:15;contain:strict}" +
    ".ge-lv{position:absolute;left:0;top:0;width:100%;height:100%;transform-origin:0 0;will-change:transform,opacity;contain:layout style}" +
    ".ge-t{position:absolute;left:0;top:0;overflow:hidden}" +
    ".ge-t>.ge-in{position:absolute;inset:0;overflow:hidden;background:color-mix(in srgb,var(--bx-subtle,#e5e5e5),#000 22%);background-size:cover;background-position:center}" +
    ".ge-t img{position:absolute;inset:0;width:100%;height:100%;object-fit:cover;display:block}" +
    ".ge-t .gx-skel{position:absolute;inset:0}" +
    ".ge-h{position:absolute;left:0;top:0}" +
    ".lp-mode .ge-t::after{content:'';position:absolute;left:6px;top:6px;width:22px;height:22px;box-sizing:border-box;border-radius:50%;border:2px solid #fff;background:rgba(0,0,0,.35);z-index:2}" +
    ".lp-mode .ge-t.lp-on::after{border-color:#4b4fd9;background:#4b4fd9 url(\"data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 24 24' fill='none' stroke='%23fff' stroke-width='3.2' stroke-linecap='round' stroke-linejoin='round'%3E%3Cpath d='M5 12.5l4.5 4.5L19 7.5'/%3E%3C/svg%3E\") center/16px no-repeat}" +
    ".lp-mode .ge-t.lp-on img{opacity:.72}";
  function addCss() { if (document.getElementById("ge-css")) return; var st = document.createElement("style"); st.id = "ge-css"; st.textContent = css; document.head.appendChild(st); }
  function perfStore(rec) {
    try { var a = JSON.parse(localStorage.getItem("gx.geperf") || "[]"); a.push(rec); while (a.length > 30) a.shift(); localStorage.setItem("gx.geperf", JSON.stringify(a)); } catch (e) { }
  }
  GE.perfLog = function () { try { return JSON.parse(localStorage.getItem("gx.geperf") || "[]"); } catch (e) { return []; } };

  GE.attach = function (el, A) {
    addCss();
    var S = { ph: "idle", tid: 0, views: null, zs: null, z: 0, z0: 0, pan: 0, plans: new Map(), plan: null, layer: null, pool: new Map(), heads: new Map(), anchor: null, vp: null, vel: 0, hist: [], from: 0, sel: null, decoding: 0, queue: [], states: [], lay: {} };
    if (window.__pzDebug) window.__pzDebug.GE = S;
    var d0 = null, dLast = 0, c0 = null, cLast = null, raf = 0, anim = 0, waitT = 0, tgs = new Set(), touchT0 = 0;
    function dist(e) { return Math.hypot(e.touches[0].clientX - e.touches[1].clientX, e.touches[0].clientY - e.touches[1].clientY); }
    function mid(e) { return { x: (e.touches[0].clientX + e.touches[1].clientX) / 2, y: (e.touches[0].clientY + e.touches[1].clientY) / 2 }; }
    function reduce() { try { return matchMedia("(prefers-reduced-motion: reduce)").matches; } catch (e) { return false; } }

    /* 단계별 레이아웃(사전 계산, 캐시) */
    function prepare() {
      var lv = A.levels(), views = [];
      for (var i = 0; i < lv.length; i++) { var v = A.view(lv[i]); if (!v) return false; views.push(v); }
      S.views = views; S.levels = lv; S.zs = GE.levelZooms(lv, A.width(), views[0].snap.gapX);
      return true;
    }
    function viewport() {
      var r = el.getBoundingClientRect();
      return { left: r.left, top: r.top, width: el.clientWidth, height: el.clientHeight, offsetY: A.offsetY(), overscan: Math.round(el.clientHeight * 0.5), bottomPad: A.bottomPad ? A.bottomPad() : 0 };
    }
    /* 기준점 (13.3): 손가락 가운데 아래의 사진과 그 사진 안의 상대 위치 */
    function anchorAt(pt, mode) {
      var vp = S.vp, cur = S.views[S.from], sc = el.scrollTop, vy = pt.y - vp.top, cy = GE.viewportToContent(vy, vp.offsetY, sc), cx = pt.x - vp.left;
      var best = null, bd = Infinity;
      GE.blocksInRange(cur.snap, cy - 400, cy + 400).forEach(function (b) {
        var r = b.rect, dx = cx < r.x ? r.x - cx : cx > r.x + r.width ? cx - r.x - r.width : 0, dy = cy < r.y ? r.y - cy : cy > r.y + r.height ? cy - r.y - r.height : 0, d = dx * dx + dy * dy;
        if (d < bd) { bd = d; best = b; }
      });
      if (true) {
        var top = null;
        GE.blocksInRange(cur.snap, sc - vp.offsetY, sc - vp.offsetY + vp.height).forEach(function (b) { if (b.rect.y + vp.offsetY - sc >= vp.offsetY - 2 && (!top || b.rect.y < top.rect.y || (b.rect.y === top.rect.y && b.rect.x < top.rect.x))) top = b; });
        if (top) return { mode: "topLeft", photoId: top.photoId, viewportY: top.rect.y + vp.offsetY - sc, scrollY: sc, contentX: top.rect.x, contentY: top.rect.y };
      }
      if (best && bd < 160000) return { mode: "pinch", photoId: best.photoId, v: Math.max(0, Math.min(1, (cy - best.rect.y) / best.rect.height)), viewportY: vy, scrollY: sc, contentX: cx, contentY: cy, screenX: pt.x, screenY: pt.y };
      var t = cur.snap.tail;
      if (t && cy >= t.y) { var gi = Math.min(t.start + t.count - 1, GE.tailIndexAt(t, cy)); var tr = GE.tailRect(t, gi); return { mode: "pinch", tailIndex: gi, v: Math.max(0, Math.min(1, (cy - tr.y) / tr.height)), viewportY: vy, scrollY: sc, contentX: cx, contentY: cy }; }
      return { mode: "pinch", viewportY: vy, scrollY: sc, contentX: cx, contentY: cy };
    }
    function layer() {
      if (S.layer) return S.layer;
      var vp = S.vp, L = document.createElement("div");
      L.className = "ge-layer"; L.setAttribute("aria-hidden", "true");
      Object.assign(L.style, { left: vp.left + "px", top: vp.top + "px", width: vp.width + "px", height: vp.height + "px" });
      document.body.appendChild(L); S.layer = L;
      return L;
    }
    /* ---- 사진 전환 렌더러 (11): 같은 사진은 한 장만 그리고 크롭만 바뀐다. 다른 사진 사이(들어옴·나감)는 같은 블록 안에서 진행도로 겹친다. */
    function mkTile(e, parent) {
      var t;
      var d = document.createElement("div"), inn = document.createElement("div");
      d.className = "ge-t"; inn.className = "ge-in"; d.appendChild(inn);
      var item = e.item || (e.tail ? A.island(e.gi) : null);
      t = { el: d, inn: inn, img: null, ready: false, item: item, id: e.photoId, tid: S.tid };
      if (!item) { var sk = document.createElement("i"); sk.className = "gx-skel"; inn.appendChild(sk); }
      else {
        if (item.placeholder) inn.style.backgroundImage = "url(" + item.placeholder + ")";
        var im = document.createElement("img"); im.alt = ""; im.draggable = false; im.decoding = "async";
        var src = A.loaded(String(item.id));
        if (!src) { var in0 = A.inner(), rx = in0 && in0.querySelector('[data-gxid="' + String(item.id).replace(/"/g, '\\"') + '"] img'); if (rx && rx.complete && rx.naturalWidth) src = rx.currentSrc || rx.src; }
        if (src) { im.decoding = "sync"; im.src = src; t.ready = true; }
        else { S.decoding++; im.onload = im.onerror = function () { S.decoding = Math.max(0, S.decoding - 1); t.ready = true; pump(); }; t.want = A.thumb(String(item.id), Math.max(e.s.width, e.t.width)); if (S.decoding <= MAXDEC) im.src = t.want; else { im.__want = t.want; S.queue.push(im); } }
        if (!src) { im.style.opacity = "0"; im.addEventListener("load", function () { if (t.tid === S.tid) im.style.opacity = ""; }); }
        inn.appendChild(im); t.img = im;
        if (item.type === "video") { var bd = document.createElement("div"); bd.className = Math.max(e.s.width, e.t.width) < 56 ? "gx-badge gx-badge-s" : "gx-badge"; bd.innerHTML = '<svg viewBox="0 0 24 24" width="' + (Math.max(e.s.width, e.t.width) < 56 ? 7 : 10) + '" height="' + (Math.max(e.s.width, e.t.width) < 56 ? 7 : 10) + '" fill="currentColor" aria-hidden="true"><path d="M8 5v14l11-7z"></path></svg>'; inn.appendChild(bd); }
        if (S.sel && S.sel.has(String(item.id))) d.classList.add("lp-on");
      }
      parent.appendChild(d);
      var pf = GE.perf(); if (pf && S.decoding > pf.maxDecodes) pf.maxDecodes = S.decoding;
      return t;
    }
    function pump() { while (S.queue.length && S.decoding <= MAXDEC) { var im = S.queue.shift(); if (!im.isConnected) { S.decoding = Math.max(0, S.decoding - 1); continue; } im.src = im.__want; } }
    function mkHead(h, parent) {
      var t;
      var d = document.createElement("div"), hd = h.header || {};
      d.className = "ge-h";
      d.innerHTML = '<div class="gx-sec"><div class="gx-sec-l"><h2 class="gx-sec-t"></h2>' + (hd.sub ? '<span class="gx-sec-s"></span>' : "") + '</div><button type="button" class="gx-sec-c" aria-label="이 날짜 사진 모두 선택"></button></div>';
      d.querySelector(".gx-sec-t").textContent = hd.title || hd.label || "";
      if (hd.sub) d.querySelector(".gx-sec-s").textContent = hd.sub;
      d.firstChild.dataset.k = hd.k || "";
      parent.appendChild(d); t = { el: d };
      return t;
    }
    /* 한 프레임: 진행도 계산 → 렌더 범위 블록 선별 → 필요한 속성만 갱신 (15.1) */
    function paint() {
      var w0 = performance.now();
      paint0();
      var pf = GE.perf(); if (pf) pf.work.push(performance.now() - w0);
    }
    /* 한 단계(열 수)의 겹: 그 단계의 배치를 원래 크기로 한 번만 그리고, 프레임마다 겹 전체의 transform·opacity 만 바꾼다.
     * 겹은 기준 사진 위의 한 점(ox,oy)을 중심으로 k = exp(z - zs[L]) 배로 커지고 줄어서 어느 줌에서든 두 겹의 칸 너비가 같다. */
    function levelLayer(L) {
      var Y = S.lay[L];
      if (Y) return Y;
      var v = S.views[L], snap = v.snap, tail = snap.tail, vp = S.vp, an = S.anchor;
      var sc = GE.scrollFor(snap, an, vp, tail ? tail.height : 0), b = an.photoId && snap.blockByPhotoId.get(an.photoId), r = null;
      if (b) r = b.rect; else if (an.tailIndex != null && tail) r = GE.tailRect(tail, an.tailIndex);
      var fy = an.mode === "topLeft" ? 0 : (an.v != null ? an.v : 0.5);
      var ox = an.mode === "topLeft" ? 0 : (an.contentX != null ? an.contentX : vp.width / 2), oy = r ? r.y + fy * r.height + vp.offsetY - sc : an.viewportY;
      var d = document.createElement("div"); d.className = "ge-lv"; layer().appendChild(d);
      Y = S.lay[L] = { L: L, el: d, snap: snap, tail: tail, sc: sc, ox: ox, oy: oy, tiles: new Map(), heads: new Map(), y0: 1, y1: 0, k: 1, op: "", ratio: Math.max(1, Math.exp(S.zs[0] - S.zs[L])) };
      return Y;
    }
    /* 보이는 범위(겹 안 좌표)의 타일만 만든다. 범위를 벗어난 것은 치운다 */
    function ensureRange(Y, ly0, ly1) {
      if (Y.y0 <= ly0 && Y.y1 >= ly1) return;
      var vp = S.vp, m = vp.height * 0.6, k = Math.max(0.2, Y.k), a = ly0 - m / k, bb = ly1 + m / k;
      if (Y.y1 >= Y.y0) { a = Math.min(a, ly0 - m / k); }
      Y.y0 = a; Y.y1 = bb;
      var c0y = a + Y.sc - vp.offsetY, c1y = bb + Y.sc - vp.offsetY, want = new Set(), snap = Y.snap, off = vp.offsetY - Y.sc;
      GE.blocksInRange(snap, c0y, c1y).forEach(function (bk) {
        var id = bk.photoId; want.add(id);
        if (Y.tiles.has(id)) return;
        var w = bk.rect.width, t = mkTile({ photoId: id, item: bk.item, s: { width: w }, t: { width: w * Y.ratio } }, Y.el);
        var s = t.el.style; s.transform = "translate3d(" + bk.rect.x + "px," + (bk.rect.y + off) + "px,0)"; s.width = w + "px"; s.height = bk.rect.height + "px";
        Y.tiles.set(id, t);
      });
      if (Y.tail) {
        var rg = GE.tailRange(Y.tail, c0y, c1y);
        if (rg) for (var gi = rg[0]; gi <= rg[1] && gi - rg[0] < 4000; gi++) {
          var id2 = "gi:" + gi; want.add(id2);
          if (Y.tiles.has(id2)) continue;
          var tr = GE.tailRect(Y.tail, gi), t2 = mkTile({ photoId: id2, tail: true, gi: gi, item: null, s: { width: tr.width }, t: { width: tr.width * Y.ratio } }, Y.el), s2 = t2.el.style;
          s2.transform = "translate3d(" + tr.x + "px," + (tr.y + off) + "px,0)"; s2.width = tr.width + "px"; s2.height = tr.height + "px";
          Y.tiles.set(id2, t2);
        }
      }
      Y.tiles.forEach(function (t, id) { if (!want.has(id)) { t.el.remove(); Y.tiles.delete(id); } });
      var hw = new Set();
      snap.headers.forEach(function (h) {
        if (h.rect.y + h.rect.height < c0y || h.rect.y > c1y) return;
        hw.add(h.key);
        if (Y.heads.has(h.key)) return;
        var t = mkHead(h, Y.el), s = t.el.style; s.transform = "translate3d(" + h.rect.x + "px," + (h.rect.y + off) + "px,0)"; s.width = h.rect.width + "px"; s.height = h.rect.height + "px"; s.zIndex = "2";
        Y.heads.set(h.key, t);
      });
      Y.heads.forEach(function (t, k2) { if (!hw.has(k2)) { t.el.remove(); Y.heads.delete(k2); } });
    }
    function paint0() {
      var seg = GE.segmentAt(S.zs, S.z), p = seg.progress, vp = S.vp, a = seg.sourceLevel, b = seg.targetLevel;
      S.seg = seg;
      var A_ = levelLayer(a), B_ = levelLayer(b);
      var ease = p * p * (3 - 2 * p), used = 0;
      /* 두 겹의 기준점 위치: 시작 단계의 자연 위치에서 끝 단계의 자연 위치로 (손가락 이동분 pan 을 더한다) */
      var qx = A_.ox + (B_.ox - A_.ox) * p, qy = A_.oy + (B_.oy - A_.oy) * p + S.pan;
      [[A_, 1 - ease, 3], [B_, 1, 2]].forEach(function (x) {
        var Y = x[0], k = Math.exp(S.z - S.zs[Y.L]), tx = qx - k * Y.ox, ty = qy - k * Y.oy;
        Y.k = k;
        ensureRange(Y, (0 - ty) / k, (vp.height - ty) / k);
        var s = Y.el.style;
        s.transform = "translate3d(" + tx + "px," + ty + "px,0) scale(" + k + ")";
        var o = x[1] >= 0.999 ? "" : String(Math.max(0, x[1]));
        if (Y.op !== o) { s.opacity = o; Y.op = o; }
        var dsp = x[1] <= 0.003 ? "none" : "";
        if (Y.dsp !== dsp) { s.display = dsp; Y.dsp = dsp; }
        s.zIndex = String(x[2]);
        used += Y.tiles.size;
      });
      /* 이 구간 밖의 겹은 숨긴다 */
      for (var L in S.lay) { var Z = S.lay[L]; if (Z !== A_ && Z !== B_ && Z.dsp !== "none") { Z.el.style.display = "none"; Z.dsp = "none"; } }
      var pf = GE.perf(); if (pf) pf.active.push(used);
      S.frame = (S.frame || 0) + 1;
      /* 0.58.0: 겹의 그림이 아직 안 그려졌으면(서비스 워커를 거쳐 새 <img> 가 바로 안 뜬다) 겹을 숨기고 실제 격자를 그대로 둔다. 최대 0.22초 */
      if (!S.shown) {
        var L2 = S.layer, rdy = true;
        if (L2) { var ii = L2.querySelectorAll("img"); for (var k2 = 0; k2 < ii.length && k2 < 60; k2++) { var im2 = ii[k2]; if (im2.getAttribute("src") && !(im2.complete && im2.naturalWidth)) { rdy = false; break; } } }
        if (!S.t1) S.t1 = performance.now();
        if (!rdy && performance.now() - S.t1 < 220) { if (L2) L2.style.visibility = "hidden"; return; }
        S.shown = true; if (L2) L2.style.visibility = "";
      }
      hideReal(true);
    }
    /* 화면 밖으로 나간 블록: 렌더링만 멈춘다(논리 상태는 계획에 그대로, 16.3) — paint 에서 shouldRender=false 이면 숨김 */
    function hideReal(on) { var n = A.inner(); if (n) n.style.visibility = on ? "hidden" : ""; }
    function cleanup() {
      cancelAnimationFrame(anim); anim = 0; clearTimeout(waitT);
      if (S.layer) { S.layer.remove(); S.layer = null; }
      S.pool.clear(); S.heads.clear(); S.lay = {}; S.warm = []; S.queue.length = 0; S.decoding = 0; S.plans.clear(); S.plan = null;
      hideReal(false);
      A.pin && A.pin(false);
    }
    function finishPerf(outcome) {
      var pf = GE.perf(); if (!pf || pf.done) return; pf.done = true;
      var fr = pf.frames, n = fr.length, avg = n ? fr.reduce(function (a, b) { return a + b; }, 0) / n : 0, sorted = fr.slice().sort(function (a, b) { return a - b; });
      var rec = { at: new Date().toISOString(), outcome: outcome, from: S.levels && S.levels[S.from], to: S.levels && S.levels[S.target != null ? S.target : S.from], firstFrameMs: pf.firstFrame != null ? Math.round(pf.firstFrame) : null, workAvgMs: pf.work.length ? +(pf.work.reduce(function (a, b) { return a + b; }, 0) / pf.work.length).toFixed(1) : null, workP95Ms: pf.work.length ? +pf.work.slice().sort(function (a, b) { return a - b; })[Math.min(pf.work.length - 1, Math.floor(pf.work.length * 0.95))].toFixed(1) : null, workOver16: pf.work.filter(function (x) { return x > 16.7; }).length, paints: pf.work.length, frames: n, avgFrameMs: +avg.toFixed(1), p95FrameMs: n ? +sorted[Math.min(n - 1, Math.floor(n * 0.95))].toFixed(1) : null, dropRatio: n ? +(pf.drops / n).toFixed(3) : null, layoutMs: pf.layoutMs.map(function (x) { return +x.toFixed(1); }), planMs: pf.planMs.map(function (x) { return +x.toFixed(1); }), activeMax: pf.active.length ? Math.max.apply(null, pf.active) : 0, decodesMax: pf.maxDecodes, collisions: pf.collide, memMB: (performance.memory && performance.memory.usedJSHeapSize) ? Math.round(performance.memory.usedJSHeapSize / 1048576) : null, ua: navigator.userAgent.slice(0, 120), dpr: window.devicePixelRatio, drift: S.driftRec || null, fixes: S.fixes || 0 };
      perfStore(rec); GE.lastPerf = rec;
    }
    function frameTick() {
      var pf = GE.perf(), t = performance.now();
      if (pf) { if (pf.firstFrame == null) pf.firstFrame = t - pf.t0; else if (S.ph === "settle") { var dt = t - pf.last; pf.frames.push(dt); if (dt > 20) pf.drops++; } pf.last = t; }
    }
    function abort() { if (S.ph === "idle") return; finishPerf("aborted"); S.ph = "idle"; S.tid++; cleanup(); }
    /* 두 손가락이 닿은 순간(아직 움직이기 전)에 미리: 단계별 레이아웃·기준점·양옆 단계 전환 계획을 계산해 둔다 (첫 프레임 지연을 줄임) */
    function prePlan(pt, tid) {
      if (S.ph !== "idle" || tid !== S.preTid) return;
      var pf = GE.perf(); GE.perfBegin(touchT0);   // 미리 계산하는 시간도 이번 제스처의 측정에 넣는다
      if (!prepare()) return;
      var from = S.levels.indexOf(A.cols()); if (from < 0) return;
      S.vp = viewport(); S.from = from; S.plans = new Map(); S.anchor = anchorAt(pt);
      warmLevels(from);
      S.pre = { tid: tid, at: performance.now(), cols: A.cols(), sc: el.scrollTop, views: S.views, levels: S.levels, zs: S.zs, anchor: S.anchor, plans: S.plans, vp: S.vp };
    }
    /* 핀치가 시작되기 전(두 손가락이 닿은 순간)에 양옆 단계의 보이는 사진을 미리 받아 둔다: 처음 줌할 때 비어 있는 칸이 번쩍이지 않게 */
    function warmLevels(from) {
      S.warm = [];
      [from - 1, from + 1].forEach(function (L) {
        var v = S.views[L]; if (!v) return;
        var snap = v.snap, tail = snap.tail, vp = S.vp, sc = GE.scrollFor(snap, S.anchor, vp, tail ? tail.height : 0), ratio = Math.max(1, Math.exp(S.zs[0] - S.zs[L])), n = 0;
        GE.blocksInRange(snap, sc - vp.offsetY - vp.height * 0.3, sc - vp.offsetY + vp.height * 1.3).forEach(function (bk) {
          if (n >= 160 || !bk.item) return;
          var id = String(bk.item.id); if (A.loaded(id)) return;
          n++; var im = new Image(); im.decoding = "async"; im.src = A.thumb(id, bk.rect.width * ratio); S.warm.push(im);
        });
      });
    }
    /* 기준 사진이 실제 목록에서 보이는 위치(스크롤 요소 위쪽 기준). 없으면 null */
    function domTop(a) {
      if (!a || !a.photoId) return null;
      var n = A.inner(); if (!n) return null;
      var x = n.querySelector('[data-gxid="' + String(a.photoId).replace(/"/g, '\\"') + '"]'); if (!x) return null;
      return x.getBoundingClientRect().top - el.getBoundingClientRect().top;
    }
    /* 확정 뒤 실제 목록의 기준 사진 위치가 겹에서 보이던 위치와 얼마나 어긋났는지 (px). 알 수 없으면 null */
    function anchorDrift() {
      var a = S.anchor; if (!a || a.mode !== "topLeft" || S.bias == null) return null;
      var t = domTop(a); if (t == null) return null;
      return t - S.bias - (a.viewportY + (S.endPan || 0));
    }
    function begin(e, mode) {
      var P = S.pre; S.pre = null;
      var reuse = !mode && P && P.cols === A.cols() && Math.abs(P.sc - el.scrollTop) < 1 && performance.now() - P.at < 1500;
      if (reuse) { S.views = P.views; S.levels = P.levels; S.zs = P.zs; S.vp = P.vp; S.plans = P.plans; S.anchor = P.anchor; }
      else { if (!prepare()) return false; S.vp = viewport(); S.plans = new Map(); }
      S.tid++; S.ph = "pinch"; S.plan = null; S.pan = 0; S.lay = {}; S.shown = false; S.t1 = 0;
      S.from = S.levels.indexOf(A.cols()); if (S.from < 0) { S.ph = "idle"; return false; }
      S.sel = A.selected ? A.selected() : null;
      S.z0 = S.zs[S.from]; S.z = S.z0; S.hist = [];
      if (!reuse) S.anchor = anchorAt(mode && mode.pt ? mode.pt : c0, mode && mode.mode);
      S.endPan = 0; S.fixes = 0; S.driftRec = null; S.bias = S.anchor && S.anchor.viewportY != null && domTop(S.anchor) != null ? domTop(S.anchor) - S.anchor.viewportY : null;
      A.pin && A.pin(true); A.touch && A.touch(false);
      return true;
    }
    function frame() {
      raf = 0;
      if (S.ph !== "pinch") return;
      frameTick(); paint();
    }
    function settleTo(idx, panTarget, cb) {
      S.ph = "settle"; S.target = idx;
      var z1 = S.zs[idx], zA = S.z, pA = S.pan, t0 = performance.now(), dur = reduce() ? 0 : Math.min(320, 140 + 160 * Math.abs(z1 - zA) / 0.3) * ((sh.GxMod && sh.GxMod.cfg.anim) || 1);
      function step(n) {
        var q = dur ? Math.min(1, (n - t0) / dur) : 1, k = 1 - Math.pow(1 - q, 3);
        S.z = zA + (z1 - zA) * k; S.pan = pA + (panTarget - pA) * k;
        frameTick(); paint();
        if (q < 1) { anim = requestAnimationFrame(step); return; }
        anim = 0; cb();
      }
      anim = requestAnimationFrame(step);
    }
    /* 손을 뗀 뒤: 가장 가까운 단계로 정착 → 확정 */
    function release() {
      if (S.ph !== "pinch") return;
      var idx = GE.snapTarget(S.zs, S.z, S.vel);
      var v = S.views[idx], sc = GE.scrollFor(v.snap, S.anchor, S.vp, v.snap.tail ? v.snap.tail.height : 0);
      var total = v.snap.contentBounds.height + (v.snap.tail ? v.snap.tail.height : 0) + S.vp.offsetY + S.vp.bottomPad, max = Math.max(0, total - S.vp.height);
      var real = Math.max(0, Math.min(max, sc - S.pan)), panT = sc - real;
      S.endPan = panT;
      settleTo(idx, panT, function () { commit(idx, real); });
    }
    function commit(idx, scrollTop) {
      S.ph = "commit"; sh.gxGeAt = performance.now();
      var c = S.levels[idx];
      if (c === A.cols() && Math.abs(scrollTop - el.scrollTop) < 0.5) { done("same"); return; }
      S.pendingScroll = scrollTop;
      S.states = GE.blocksInRange(S.views[idx].snap, scrollTop - S.vp.offsetY, scrollTop - S.vp.offsetY + S.vp.height).slice(0, 8).map(function (bk) { return { shouldRender: true, entry: { tail: false }, photoId: bk.photoId }; });
      A.commit(c, scrollTop);
      waitT = setTimeout(function () { if (S.ph === "commit") done("timeout"); }, 900);
    }
    /* 실제 목록이 새 단계로 그려진 뒤 (번들의 레이아웃 효과에서 부른다): 스크롤을 맞추고, 화면 칸이 다 그려지면 겹을 걷는다 */
    function layoutDone() {
      if (S.ph !== "commit") return;
      sh.gxGeAt = performance.now();
      if (S.pendingScroll != null) { el.scrollTop = S.pendingScroll; S.pendingScroll = null; }
      var tries = 0;
      (function chk() {
        if (S.ph !== "commit") return;
        /* 마지막 프레임에 보이던 사진들이 실제 목록에도 화면 안에 그려졌는지 확인한다 (가상 스크롤이 새 위치의 행을 그린 뒤) */
        var n = A.inner(), ok = !!n;
        if (n) {
          var vr = el.getBoundingClientRect(), want = (S.states || []).filter(function (st) { return st.shouldRender && !st.entry.tail; }).slice(0, 8), hit = 0;
          want.forEach(function (st) { var x = n.querySelector('[data-gxid="' + String(st.photoId).replace(/"/g, '\\"') + '"]'); if (x) { var r = x.getBoundingClientRect(); if (r.bottom > vr.top && r.top < vr.bottom) hit++; } });
          ok = hit === want.length;
          /* 0.58.0: 실제 칸의 그림이 그려질 준비가 될 때까지 겹을 걷지 않는다 (겹을 걷는 순간 새로 만들어진 칸이 비어 보여 번쩍이던 문제). 최대 20프레임 */
          if (ok && tries <= 20) {
            var ims = n.querySelectorAll("[data-gxid] img"), pend = 0;
            for (var qi = 0; qi < ims.length && qi < 80; qi++) {
              var rr = ims[qi].getBoundingClientRect();
              if (rr.bottom > vr.top && rr.top < vr.bottom && !(ims[qi].complete && ims[qi].naturalWidth)) pend++;
            }
            if (pend) ok = false;
          }
        }
        if (ok) {   /* 실제 목록이 맞춰진 뒤 기준 사진이 겹에서 보이던 자리와 어긋나 있으면 스크롤로 맞춘다 (최대 2번) */
          var dr = anchorDrift();
          if (dr != null) {
            if (!S.driftRec) S.driftRec = [Math.round(dr * 10) / 10];
            if (Math.abs(dr) >= 1.5 && Math.abs(dr) < S.vp.height && S.fixes < 2) { S.fixes++; el.scrollTop += dr; sh.gxGeAt = performance.now(); requestAnimationFrame(chk); return; }
            S.driftRec.push(Math.round(dr * 10) / 10);
          }
        }
        if (ok || ++tries > 20) done("commit"); else requestAnimationFrame(chk);
      })();
    }
    function done(outcome) { sh.gxGeAt = performance.now(); clearTimeout(waitT); finishPerf(outcome); S.ph = "idle"; S.target = null; cleanup(); }

    /* ---- 핀치 제스처 (10) */
    function start(e) {
      if (S.ph === "commit") return;
      if (S.ph === "settle") {   // 정착 중 다시 잡음: 지금 화면 상태에서 그대로 이어간다 (10.4)
        cancelAnimationFrame(anim); anim = 0; S.ph = "pinch";
        d0 = dist(e); dLast = d0; c0 = mid(e); cLast = c0; S.zStart = S.z; S.panStart = S.pan; S.hist = [];
        bind(e); return;
      }
      if (S.ph !== "idle") return;
      d0 = dist(e); dLast = d0; c0 = mid(e); cLast = c0; S.zStart = null; touchT0 = performance.now();
      bind(e);
      if (!reduce()) { var tid = S.preTid = (S.preTid || 0) + 1, pt = c0; setTimeout(function () { prePlan(pt, tid); }, 0); }
    }
    function bind(e) {
      for (var i = 0; i < e.touches.length; i++) {
        var n = e.touches[i].target;
        if (!tgs.has(n)) { tgs.add(n); n.addEventListener("touchmove", t2, { passive: false }); n.addEventListener("touchend", t3); n.addEventListener("touchcancel", t3); }
      }
    }
    function t1(e) { if (e.touches.length === 2) start(e); else if (e.touches.length > 2) d0 = null; }
    function t2(e) {
      if (e.touches.length !== 2) return;
      if (d0 == null) { start(e); if (d0 == null) return; }
      e.preventDefault();
      dLast = dist(e); cLast = mid(e);
      var r = dLast / d0;
      if (S.ph === "idle") {
        if (reduce()) return;
        if (Math.abs(Math.log(r)) < STEP) return;
        if (!S.pre) GE.perfBegin(touchT0);
        if (!begin(e)) { d0 = null; return; }
        S.zStart = S.z; S.panStart = 0; d0 = dLast; c0 = cLast; r = 1;
      }
      if (S.ph !== "pinch") return;
      var z = S.zStart + Math.log(r) / ((sh.GxMod && sh.GxMod.cfg.pinchDist) || 1), lo = S.zs[S.zs.length - 1], hi = S.zs[0];
      S.z = Math.max(lo, Math.min(hi, z));
      S.pan = S.panStart + (cLast.y - c0.y);   // 두 손가락을 함께 움직이면 내용이 따라온다 (13.4: 줌 값과 별도 상태)
      var tn = performance.now(); S.hist.push([tn, S.z]); while (S.hist.length > 6) S.hist.shift();
      raf || (raf = requestAnimationFrame(frame));
    }
    function t3(e) {
      if (e.touches.length >= 2 || d0 == null) return;
      d0 = null;
      tgs.forEach(function (n) { n.removeEventListener("touchmove", t2); n.removeEventListener("touchend", t3); n.removeEventListener("touchcancel", t3); });
      tgs.clear(); cancelAnimationFrame(raf); raf = 0;
      A.touch && A.touch(false);
      if (S.ph !== "pinch") return;
      var h = S.hist; S.vel = h.length > 1 ? (h[h.length - 1][1] - h[0][1]) / Math.max(1, h[h.length - 1][0] - h[0][0]) * 1000 : 0;
      release();
    }
    function onResize() { if (S.ph !== "idle" && S.ph !== "commit") abort(); }   // 화면 회전·크기 변경: 진행 중 전환을 버리고 원래 상태로 (뷰포트가 바뀌면 계획이 무효)
    el.addEventListener("touchstart", t1, { passive: true });
    el.addEventListener("touchmove", t2, { passive: false });
    el.addEventListener("touchend", t3);
    el.addEventListener("touchcancel", t3);
    window.addEventListener("resize", onResize);
    return {
      layout: layoutDone,
      /* 휠·버튼 확대·축소: 같은 엔진으로 한 단계 (기준점 = 화면 왼쪽 위 사진) */
      step: function (dir, pt) {
        if (S.ph !== "idle") return false;
        var lv = A.levels(), i = lv.indexOf(A.cols()), j = i + dir;
        if (i < 0 || j < 0 || j >= lv.length) return false;
        GE.perfBegin(performance.now());
        var vr = el.getBoundingClientRect();
        c0 = pt || { x: vr.left + 20, y: vr.top + A.offsetY() + 20 };
        if (!begin(null, { pt: c0, mode: pt ? "pinch" : "topLeft" })) return false;
        S.ph = "pinch"; S.vel = 0;
        var v = S.views[j], sc = GE.scrollFor(v.snap, S.anchor, S.vp, v.snap.tail ? v.snap.tail.height : 0);
        settleTo(j, 0, function () { commit(j, sc); });
        return true;
      },
      abort: abort,
      state: function () { return S; },
      dispose: function () {
        abort();
        el.removeEventListener("touchstart", t1); el.removeEventListener("touchmove", t2); el.removeEventListener("touchend", t3); el.removeEventListener("touchcancel", t3);
        window.removeEventListener("resize", onResize);
        tgs.forEach(function (n) { n.removeEventListener("touchmove", t2); n.removeEventListener("touchend", t3); n.removeEventListener("touchcancel", t3); });
      },
    };
  };
})();
}

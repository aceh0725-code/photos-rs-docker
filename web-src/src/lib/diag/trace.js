// 상세 성능 계측 (?diag=1 또는 진단 패널로 켰을 때만 받는다).
// public/assets/diag-trace.js 를 모듈로 옮긴 것이다. 동작은 같고, 켜져 있을 때만 lib/core/addons.js 가 받아서 install() 을 부른다.
import { sh } from "../core/shared.js";
/* 0.88.11: 확인은 앱과 같은 확인창(sh.GxFt.sure). 없으면 브라우저 confirm */
const sure = (t, m, l) => new Promise((ok) => { if (sh.GxFt && sh.GxFt.sure) { sh.GxFt.sure(t, m, l, () => ok(true)); } else ok(confirm(m)); });
/* Opt-in, privacy-preserving performance trace for Photos NAS.
 * Enable with ?diag=1 or the panel. Events stay in this browser's IndexedDB until exported/cleared.
 * Never records photo paths, query values, request/response bodies, cookies, or user-entered text.
 */
export function install() {
  const DB = 'photos-nas-diagnostics-v1';
  const STORE = 'events';
  const MAX_EVENTS = 10000;
  const enabledKey = 'photos.diag.enabled.v1';
  const params = new URLSearchParams(location.search);
  if (params.get('diag') === '1') { try { localStorage.setItem(enabledKey, '1'); } catch (_) {} }
  let enabled = false;
  try { enabled = localStorage.getItem(enabledKey) === '1'; } catch (_) {}
  const sessionId = (crypto.randomUUID ? crypto.randomUUID() : `${Date.now()}-${Math.random().toString(16).slice(2)}`);
  let dbPromise;
  let eventCount = 0;
  let dropped = 0;
  let writeRunning = false;
  let scrollLast = 0;
  let frameRunning = false;
  let frameLast = 0;
  let frameSlow = 0;
  let frameTotal = 0;
  let frameMax = 0;
  const pending = [];
  const perf = { start: performance.now(), sessionId };

  function openDb() {
    if (!('indexedDB' in window)) return Promise.resolve(null);
    if (dbPromise) return dbPromise;
    dbPromise = new Promise(resolve => {
      const req = indexedDB.open(DB, 1);
      req.onupgradeneeded = () => {
        const db = req.result;
        if (!db.objectStoreNames.contains(STORE)) db.createObjectStore(STORE, { keyPath: 'id', autoIncrement: true });
      };
      req.onsuccess = () => resolve(req.result);
      req.onerror = () => resolve(null);
    });
    return dbPromise;
  }
  function safePath(url) {
    try {
      const u = new URL(url, location.href);
      if (u.origin !== location.origin) return { origin: 'external', path: '[external]' };
      // Keep route names but replace IDs and never preserve query/hash values.
      const known = new Set(['api','timeline','assets','albums','folders','map','clusters','photos','time-range','discover','favorites','tags','upload','meta','fix','geo','env','stats','cache','status','sessions','login','logout','refresh','csrf','keepalive','ready','warm','thumbnail','mid','preview','original','video','motion','stream','events','records','search','countries','cities','visited','years','settings','info','metadata','repair','timezone','gps','children','parent','count','list','items','members','shared','personal','summary','healthz','version','device','me','accept','decline','invite','invites','participants','favorite','toggle','add','remove','rename','cover','content','bulk','batch','import','export','scan','sync','progress','job','jobs','activity','recent','config','tiles','folder','album','detail','viewer','file','files','range','state','history','preferences','environment','altitude','weather','date','year','month','day','location','places','records','countries','cities','all','own','mine']);
      const path = u.pathname.split('/').map(part => {
        if (!part) return part;
        if (/^[0-9a-f]{8}-[0-9a-f-]{27,}$/i.test(part)) return ':uuid';
        if (/^\d+$/.test(part)) return ':id';
        if (known.has(part.toLowerCase())) return part.toLowerCase();
        return ':segment';
      }).join('/');
      return { origin: 'same-origin', path };
    } catch (_) { return { origin: 'unknown', path: '[invalid]' }; }
  }
  async function writeBatch() {
    if (writeRunning || !pending.length) return;
    writeRunning = true;
    try {
      const db = await openDb();
      if (!db) { dropped += pending.length; pending.length = 0; return; }
      while (pending.length) {
        const batch = pending.splice(0, 100);
        await new Promise(resolve => {
          const tx = db.transaction(STORE, 'readwrite');
          const store = tx.objectStore(STORE);
          batch.forEach(e => store.add(e));
          tx.oncomplete = resolve;
          tx.onerror = tx.onabort = resolve;
        });
        const count = await new Promise(resolve => {
          const req = db.transaction(STORE, 'readonly').objectStore(STORE).count();
          req.onsuccess = () => resolve(req.result || 0); req.onerror = () => resolve(0);
        });
        if (count > MAX_EVENTS) {
          await new Promise(resolve => {
            const tx = db.transaction(STORE, 'readwrite');
            const store = tx.objectStore(STORE);
            let removed = 0;
            const cursor = store.openCursor();
            cursor.onsuccess = () => {
              const c = cursor.result;
              if (!c || removed >= count - MAX_EVENTS) return;
              c.delete(); removed++; c.continue();
            };
            tx.oncomplete = tx.onerror = tx.onabort = resolve;
          });
        }
        eventCount = Math.min(count, MAX_EVENTS);
      }
    } finally {
      writeRunning = false;
      if (pending.length) writeBatch();
    }
  }
  function record(type, data = {}) {
    if (!enabled) return;
    const event = { ts: new Date().toISOString(), t_ms: Math.round(performance.now() * 10) / 10, session_id: sessionId, type, ...data };
    pending.push(event);
    if (pending.length >= 25) writeBatch();
    if (panelCount) panelCount.textContent = `${eventCount + pending.length} events`;
  }
  async function flush() { if (pending.length && !writeRunning) await writeBatch(); while (writeRunning || pending.length) await new Promise(resolve => setTimeout(resolve, 20)); }
  function parseServerTiming(value) {
    const result = {};
    if (!value) return result;
    for (const part of value.split(',')) {
      const m = part.trim().match(/^([a-z0-9_-]+)(?:;dur=([0-9.]+))?(?:;desc="([^"]*)")?/i);
      if (!m) continue;
      if (m[2] !== undefined) result[`${m[1].toLowerCase()}_ms`] = Number(m[2]);
      if (m[3] !== undefined) {
        const count = m[3].match(/^(\d+) queries$/);
        const cycles = m[3].match(/^(\d+) wait cycles$/);
        if (count) result.db_queries = Number(count[1]);
        else if (cycles) result.media_wait_cycles = Number(cycles[1]);
        else result[`${m[1].toLowerCase()}_detail`] = m[3];
      }
    }
    return result;
  }
  function summary() {
    return {
      schema: 'photos-nas-diagnostic-v1', exported_at: new Date().toISOString(),
      app_version: document.querySelector('script[type="module"][src*="index-"]')?.src.match(/v=([^&]+)/)?.[1] || 'unknown',
      session_id: sessionId,
      device: { ua: navigator.userAgent, language: navigator.language, screen: { w: screen.width, h: screen.height, dpr: devicePixelRatio }, viewport: { w: innerWidth, h: innerHeight }, standalone: !!(navigator.standalone || matchMedia('(display-mode: standalone)').matches), cores: navigator.hardwareConcurrency || null, device_memory_gb: navigator.deviceMemory || null, connection: navigator.connection ? { type: navigator.connection.type || null, effective_type: navigator.connection.effectiveType || null, downlink_mbps: navigator.connection.downlink || null, rtt_ms: navigator.connection.rtt || null, save_data: !!navigator.connection.saveData } : null },
      capabilities: { longtask_observer: 'PerformanceObserver' in window, memory_api: !!performance.memory, indexeddb: 'indexedDB' in window },
      frame_summary: { samples: frameTotal, over_50ms: frameSlow, max_ms: Math.round(frameMax * 10) / 10 },
      notes: ['URLs are reduced to same-origin path templates; query values, request/response bodies, cookies, photo names and photo paths are not recorded.', 'Browser fetch duration is client-observed elapsed time; server app duration is provided separately by Server-Timing when supported.', 'Memory API availability and values vary by browser.'], events: []
    };
  }
  async function getAllEvents() {
    await flush();
    const db = await openDb();
    if (!db) return [];
    return new Promise(resolve => {
      const req = db.transaction(STORE, 'readonly').objectStore(STORE).getAll();
      req.onsuccess = () => resolve(req.result || []);
      req.onerror = () => resolve([]);
    });
  }
  function download(filename, text) {
    const blob = new Blob([text], { type: 'application/json' });
    const url = URL.createObjectURL(blob);
    const a = document.createElement('a'); a.href = url; a.download = filename; a.click();
    setTimeout(() => URL.revokeObjectURL(url), 1000);
  }
  async function exportReport() {
    const report = summary(); report.events = await getAllEvents();
    report.local_event_count = report.events.length; report.dropped_events = dropped;
    download(`photos-diagnostic-${new Date().toISOString().replace(/[:.]/g, '-')}.json`, JSON.stringify(report, null, 2));
  }
  let panelCount, panelStatus, panel;
  function renderPanel() {
    if (panel || !document.body) return;
    panel = document.createElement('section');
    panel.style.cssText = 'position:fixed;z-index:2147483647;right:8px;bottom:8px;width:min(340px,calc(100vw - 16px));max-height:55vh;overflow:auto;background:#111;color:#f5f5f5;border:1px solid #777;border-radius:12px;padding:12px;font:13px/1.4 system-ui,sans-serif;box-shadow:0 4px 24px #0008';
    panel.innerHTML = '<div style="display:flex;justify-content:space-between;align-items:center;gap:8px"><strong>상세 성능 진단</strong><button data-act="hide" style="padding:5px 9px">접기</button></div><p data-role="status" style="margin:8px 0">초기화 중</p><p data-role="count" style="margin:4px 0">0 events</p><div style="display:flex;flex-wrap:wrap;gap:6px"><button data-act="toggle">수집 중지</button><button data-act="export">JSON 내보내기</button><button data-act="clear">기록 삭제</button></div><p style="opacity:.75;font-size:11px;margin:8px 0 0">기록은 이 브라우저에 저장됩니다. 사진 경로·파일명·인증정보는 수집하지 않습니다.</p>';
    document.body.appendChild(panel);
    panelCount = panel.querySelector('[data-role=count]'); panelStatus = panel.querySelector('[data-role=status]');
    panel.addEventListener('click', async e => {
      const action = e.target?.dataset?.act;
      if (action === 'hide') { panel.remove(); panel = null; panelCount = null; panelStatus = null; const b = document.createElement('button'); b.textContent = '진단 열기'; b.style.cssText = 'position:fixed;z-index:2147483647;right:8px;bottom:8px;padding:10px'; b.id = 'diag-reopen'; b.onclick = () => { b.remove(); renderPanel(); }; document.body.appendChild(b); }
      if (action === 'toggle') { enabled = !enabled; try { localStorage.setItem(enabledKey, enabled ? '1' : '0'); } catch (_) {} if (enabled) startFrameLoop(); updatePanel(); record('diagnostic_state', { enabled }); if (!enabled) flush(); }
      if (action === 'export') { await exportReport(); }
      if (action === 'clear') { if (!(await sure('진단 기록 지우기', '이 브라우저에 저장된 진단 기록을 모두 삭제할까요?', '삭제'))) return; const wasEnabled = enabled; enabled = false; await flush(); const db = await openDb(); if (db) await new Promise(resolve => { const tx = db.transaction(STORE, 'readwrite'); tx.objectStore(STORE).clear(); tx.oncomplete = tx.onerror = tx.onabort = resolve; }); eventCount = 0; pending.length = 0; enabled = wasEnabled; updatePanel(); if (panelCount) panelCount.textContent = '0 events'; }
    });
    updatePanel();
  }
  function updatePanel() { if (!panelStatus) return; panelStatus.textContent = enabled ? '수집 활성화 · 동작을 재현한 뒤 내보내기' : '수집 중지됨'; const b = panel.querySelector('[data-act=toggle]'); if (b) b.textContent = enabled ? '수집 중지' : '수집 시작'; }

  // API request trace: elapsed time, status, bytes (when exposed), and server timing; never request body/query values.
  const originalFetch = window.fetch.bind(window);
  window.fetch = async function(input, init = {}) {
    if (!enabled) return originalFetch(input, init);
    const rawUrl = typeof input === 'string' || input instanceof URL ? String(input) : input?.url || '';
    const safe = safePath(rawUrl); const traceId = crypto.randomUUID ? crypto.randomUUID() : `${Date.now()}-${Math.random()}`;
    const start = performance.now(); let reqInit = init;
    try {
      const headers = new Headers(init.headers || (input instanceof Request ? input.headers : undefined));
      headers.set('X-Diag-Trace-Id', traceId);
      reqInit = { ...init, headers };
      const response = await originalFetch(input, reqInit);
      const elapsed = performance.now() - start;
      const serverTraceMatch = response.headers.get('X-Diag-Trace-Id') === traceId;
      const serverTiming = serverTraceMatch ? response.headers.get('Server-Timing') : null;
      record('fetch', { trace_id: traceId, ...safe, method: (init.method || (input instanceof Request ? input.method : 'GET')).toUpperCase(), duration_ms: Math.round(elapsed * 10) / 10, status: response.status, ok: response.ok, content_length: Number(response.headers.get('Content-Length')) || null, server_trace_match: serverTraceMatch, server_timing: serverTiming, server_metrics: parseServerTiming(serverTiming), response_source: serverTraceMatch ? 'server_response' : 'cache_or_untraced_proxy', request_kind: safe.path.startsWith('/api/') ? 'api' : 'asset_or_other' });
      // fetch() resolves at response headers. Measure body download + JSON parsing separately without retaining/logging body contents.
      for (const bodyMethod of ['json', 'text', 'arrayBuffer', 'blob', 'formData']) {
        try {
          const originalBodyMethod = response[bodyMethod].bind(response);
          response[bodyMethod] = async (...args) => {
            const bodyStarted = performance.now();
            try {
              const value = await originalBodyMethod(...args);
              record('fetch_body', { trace_id: traceId, ...safe, body_method: bodyMethod, duration_ms: Math.round((performance.now() - bodyStarted) * 10) / 10, content_length: Number(response.headers.get('Content-Length')) || null, ok: true });
              return value;
            } catch (error) {
              record('fetch_body', { trace_id: traceId, ...safe, body_method: bodyMethod, duration_ms: Math.round((performance.now() - bodyStarted) * 10) / 10, ok: false, error_name: error?.name || 'Error' });
              throw error;
            }
          };
        } catch (_) {}
      }
      return response;
    } catch (error) {
      record('fetch_error', { trace_id: traceId, ...safe, duration_ms: Math.round((performance.now() - start) * 10) / 10, error_name: error?.name || 'Error' });
      throw error;
    }
  };

  try {
    const po = new PerformanceObserver(list => list.getEntries().forEach(e => record('longtask', { duration_ms: Math.round(e.duration * 10) / 10, start_ms: Math.round(e.startTime * 10) / 10, attribution: (e.attribution || []).slice(0, 3).map(a => ({ name: a.name || null, container_type: a.containerType || null })) })));
    po.observe({ type: 'longtask', buffered: true });
  } catch (_) { record('capability', { feature: 'longtask_observer', available: false }); }
  try {
    const po = new PerformanceObserver(list => list.getEntries().forEach(e => {
      const safe = safePath(e.name);
      record('resource', { ...safe, initiator: e.initiatorType, duration_ms: Math.round(e.duration * 10) / 10, transfer_bytes: e.transferSize || 0, encoded_bytes: e.encodedBodySize || 0, decoded_bytes: e.decodedBodySize || 0, protocol: e.nextHopProtocol || null, fetch_start_ms: Math.round(e.fetchStart * 10) / 10, response_start_ms: Math.round(e.responseStart * 10) / 10, response_end_ms: Math.round(e.responseEnd * 10) / 10 });
    })); po.observe({ type: 'resource', buffered: true });
  } catch (_) {}
  window.addEventListener('error', e => record('window_error', { error_name: e.error?.name || 'Error', source: e.filename ? safePath(e.filename) : null, line: e.lineno || null, column: e.colno || null }));
  window.addEventListener('unhandledrejection', e => record('unhandled_rejection', { reason_type: e.reason?.name || typeof e.reason }));
  window.addEventListener('load', () => record('navigation', { dom_content_loaded_ms: Math.round(performance.getEntriesByType('navigation')[0]?.domContentLoadedEventEnd || 0), load_ms: Math.round(performance.getEntriesByType('navigation')[0]?.loadEventEnd || 0) }), { once: true });
  window.addEventListener('visibilitychange', () => record('visibility', { state: document.visibilityState }));
  window.addEventListener('online', () => record('network_state', { online: true })); window.addEventListener('offline', () => record('network_state', { online: false }));
  document.addEventListener('click', e => { const el = e.target?.closest?.('button,[role=button],a'); if (el) record('interaction', { kind: 'click', tag: el.tagName, role: el.getAttribute('role') || null, class_hint: String(el.className?.baseVal || el.className || '').slice(0, 80) }); }, true);
  document.addEventListener('scroll', e => { const now = performance.now(); if (now - scrollLast < 120) return; scrollLast = now; const el = e.target; record('scroll_sample', { target: el === document ? 'document' : el === document.documentElement ? 'root' : 'element', y: Math.round(el?.scrollTop ?? window.scrollY ?? 0), viewport_h: innerHeight }); }, { capture: true, passive: true });
  window.addEventListener('popstate', () => record('history', { action: 'popstate', history_length: history.length }));
  for (const method of ['pushState', 'replaceState']) { const original = history[method]; history[method] = function(...args) { const result = original.apply(this, args); record('history', { action: method, history_length: history.length }); return result; }; }
  document.addEventListener('load', e => { const el = e.target; if (el instanceof HTMLImageElement) record('image_load', { duration_since_start_ms: Math.round(performance.now() * 10) / 10, natural_w: el.naturalWidth, natural_h: el.naturalHeight, ok: !!(el.naturalWidth && el.naturalHeight) }); }, true);
  document.addEventListener('error', e => { const el = e.target; if (el instanceof HTMLImageElement) record('image_error', { src: safePath(el.currentSrc || el.src), natural_w: el.naturalWidth, natural_h: el.naturalHeight }); }, true);
  if (HTMLImageElement.prototype.decode) { const decode = HTMLImageElement.prototype.decode; HTMLImageElement.prototype.decode = function() { if (!enabled) return decode.call(this); const start = performance.now(); return decode.call(this).then(v => { record('image_decode', { duration_ms: Math.round((performance.now() - start) * 10) / 10, natural_w: this.naturalWidth, natural_h: this.naturalHeight, ok: true }); return v; }, err => { record('image_decode', { duration_ms: Math.round((performance.now() - start) * 10) / 10, ok: false, error_name: err?.name || 'Error' }); throw err; }); }; }
  function frame(now) { if (!enabled) { frameRunning = false; frameLast = 0; return; } if (frameLast) { const delta = now - frameLast; if (delta > 50) { frameSlow++; frameMax = Math.max(frameMax, delta); record('frame_gap', { delta_ms: Math.round(delta * 10) / 10 }); } frameTotal++; } frameLast = now; requestAnimationFrame(frame); }
  function startFrameLoop() { if (!frameRunning && enabled) { frameRunning = true; frameLast = 0; requestAnimationFrame(frame); } }
  setInterval(() => { if (!enabled) return; record('memory_sample', { js_heap_used_bytes: performance.memory?.usedJSHeapSize ?? null, js_heap_total_bytes: performance.memory?.totalJSHeapSize ?? null, js_heap_limit_bytes: performance.memory?.jsHeapSizeLimit ?? null, dom_nodes: document.getElementsByTagName('*').length, images_in_dom: document.images.length, visibility: document.visibilityState }); flush(); }, 10000);
  setInterval(() => { if (enabled) flush(); }, 1500);
  window.__photosDiagnostic = { export: exportReport, start() { enabled = true; try { localStorage.setItem(enabledKey, '1'); } catch (_) {} startFrameLoop(); renderPanel(); updatePanel(); record('diagnostic_state', { enabled: true }); }, stop() { enabled = false; try { localStorage.setItem(enabledKey, '0'); } catch (_) {} updatePanel(); flush(); }, status() { return { enabled, eventCount, pending: pending.length, dropped }; } };
  openDb().then(async db => { if (!db) return; eventCount = await new Promise(resolve => { const req = db.transaction(STORE, 'readonly').objectStore(STORE).count(); req.onsuccess = () => resolve(req.result || 0); req.onerror = () => resolve(0); }); if (panelCount) panelCount.textContent = `${eventCount} events`; });
  if (enabled) { startFrameLoop(); const wait = () => document.body ? renderPanel() : requestAnimationFrame(wait); wait(); record('session_start', { url_path: safePath(location.pathname).path, visibility: document.visibilityState }); }
}

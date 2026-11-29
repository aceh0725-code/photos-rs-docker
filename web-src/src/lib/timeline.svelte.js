// Small infinite query for the timeline (replaces TanStack Query).
// Keeps one cache entry per scope, refetches all loaded pages on refetch,
// and never keeps another scope's data as a placeholder.
import { authApi } from "./core/net.js";
import { on401 } from "./session.svelte.js";

const cache = new Map(); // scope -> { pages, pageParams, t }

export function hasTimeline(sc) {
  return cache.has(sc);
}
export async function prefetchTimeline(sc) {
  if (cache.has(sc)) return;
  try {
    const p = await authApi.timeline(null, 200, false, sc);
    if (!cache.has(sc)) cache.set(sc, { pages: [p], pageParams: [null], t: Date.now() });
  } catch (e) {
    on401(e);
  }
}

export class TimelineQuery {
  data = $state.raw(undefined);
  isFetching = $state(false);
  isFetchingNextPage = $state(false);
  isError = $state(false);
  isFetchNextPageError = $state(false);
  dataUpdatedAt = $state(0);
  errorUpdatedAt = $state(0);
  scope = null;
  gen = 0;

  get isPending() {
    return this.data === undefined && !this.isError;
  }
  get hasNextPage() {
    const p = this.data?.pages;
    return !!(p && p.length && p[p.length - 1].next_cursor != null);
  }
  setData(d) {
    this.data = d;
    this.dataUpdatedAt = Date.now();
    if (d) cache.set(this.scope, { ...d, t: Date.now() });
  }
  // Switch scope: show cached data (or initial) at once, then refetch.
  use(sc, initial) {
    if (this.scope === sc) return;
    this.scope = sc;
    this.gen++;
    this.isError = false;
    this.isFetchNextPageError = false;
    this.isFetchingNextPage = false;
    const c = cache.get(sc);
    this.data = c ? { pages: c.pages, pageParams: c.pageParams } : initial || undefined;
    if (this.data) this.dataUpdatedAt = Date.now();
    this.refetch();
  }
  async refetch() {
    const g = this.gen, sc = this.scope;
    const n = Math.max(1, this.data?.pages.length || 1);
    this.isFetching = true;
    try {
      const pages = [], params = [];
      let cur = null;
      for (let k = 0; k < n; k++) {
        const p = await authApi.timeline(cur, cur ? 500 : 200, false, sc);
        if (g !== this.gen) return;
        pages.push(p);
        params.push(cur);
        cur = p.next_cursor;
        if (cur == null) break;
      }
      this.isError = false;
      this.setData({ pages, pageParams: params });
    } catch (e) {
      if (g !== this.gen) return;
      on401(e);
      this.isError = true;
      this.errorUpdatedAt = Date.now();
    } finally {
      if (g === this.gen) this.isFetching = false;
    }
  }
  async fetchNextPage() {
    if (this.isFetchingNextPage || !this.hasNextPage) return;
    const g = this.gen, sc = this.scope, d = this.data;
    const cur = d.pages[d.pages.length - 1].next_cursor;
    this.isFetchingNextPage = true;
    this.isFetching = true;
    try {
      const p = await authApi.timeline(cur, 500, false, sc);
      if (g !== this.gen || this.data !== d) return;
      this.isFetchNextPageError = false;
      this.setData({ pages: [...d.pages, p], pageParams: [...d.pageParams, cur] });
    } catch (e) {
      if (g !== this.gen) return;
      on401(e);
      this.isFetchNextPageError = true;
      this.errorUpdatedAt = Date.now();
    } finally {
      if (g === this.gen) {
        this.isFetchingNextPage = false;
        this.isFetching = false;
      }
    }
  }
}

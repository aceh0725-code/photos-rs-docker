// Image URL that retries with backoff on error.
import { THUMB_MAX_TRIES, THUMB_RETRY_STEP_MS, THUMB_RETRY_MAX_MS } from "./core/geometry.js";
export class RetrySrc {
  n = $state(0);
  failed = $state(false);
  t = 0;
  constructor(base) {
    this.base = base;
  }
  get src() {
    const i = this.base;
    return this.n === 0 ? i : `${i}${i.includes("?") ? "&" : "?"}r=${this.n}`;
  }
  onError = () => {
    if (this.n >= THUMB_MAX_TRIES) return (this.failed = true);
    this.t = setTimeout(() => this.n++, Math.min(THUMB_RETRY_STEP_MS * (this.n + 1), THUMB_RETRY_MAX_MS));
  };
  dispose() {
    clearTimeout(this.t);
  }
}

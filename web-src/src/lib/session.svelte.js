// Session state shared by the screens.
import { HttpError } from "./core/net.js";
export const session = $state({ pending: true, error: false, data: null });
export function setSession(d) {
  session.data = d;
  session.pending = false;
  session.error = false;
}
// Any 401 from a data query drops the session.
export function on401(e) {
  if (e instanceof HttpError && e.status === 401) setSession(null);
}

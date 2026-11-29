// 프로필 사진 (0.59.0): 서버에 계정마다 한 장. 없으면 글자 아바타.
import { csrfToken } from "./core/net.js";
export const av = $state({ has: true, v: Date.now() });

export const avatarUrl = () => "/api/auth/avatar?v=" + av.v;

// 가운데를 정사각으로 잘라 256px JPEG 로 줄인다
async function shrink(file) {
  const bmp = await createImageBitmap(file);
  const s = Math.min(bmp.width, bmp.height),
    c = document.createElement("canvas");
  c.width = c.height = 256;
  c.getContext("2d").drawImage(bmp, (bmp.width - s) / 2, (bmp.height - s) / 2, s, s, 0, 0, 256, 256);
  return await new Promise((ok, no) => c.toBlob((b) => (b ? ok(b) : no(new Error("blob"))), "image/jpeg", 0.86));
}

export async function avatarSet(file) {
  const blob = await shrink(file);
  const r = await fetch("/api/auth/avatar", {
    method: "PUT",
    headers: { "content-type": "image/jpeg", "X-CSRF-Token": csrfToken || "" },
    credentials: "same-origin",
    body: blob,
  });
  if (!r.ok) throw new Error("avatar " + r.status);
  av.has = true;
  av.v = Date.now();
}

export async function avatarDel() {
  const r = await fetch("/api/auth/avatar", { method: "DELETE", headers: { "X-CSRF-Token": csrfToken || "" }, credentials: "same-origin" });
  if (!r.ok) throw new Error("avatar " + r.status);
  av.has = false;
}

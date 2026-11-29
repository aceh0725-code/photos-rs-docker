// 0.82.5 (사용자 요청): 고른 사진의 위치 정보가 지워졌는지 이 기기에서만 본다 (NAS 는 읽지 않는다).
// 안드로이드는 사진 위치 권한이 없는 앱(크롬 등)에 사진을 건넬 때 EXIF 의 GPS 항목은 남기고 값만 0 으로 덮는다(크기 그대로).
// 그래서 GPS 위도·경도 항목이 있는데 그 값(분수)의 분모까지 모두 0 이면 "지워짐"으로 본다. 진짜 0도는 0/1 이라 걸리지 않는다.
// GPS 항목이 아예 없는 사진(스크린샷 등)은 지워진 것이 아니다.

const HEAD = 256 * 1024;
const MAXEXIF = 1024 * 1024;

/** TIFF(EXIF) 바이트에서 GPS 위도·경도가 0 으로 덮였는가. 모르면 false. */
export function tiffGpsRedacted(b) {
  if (!b || b.length < 8) return false;
  const le = b[0] === 0x49 && b[1] === 0x49;
  if (!le && !(b[0] === 0x4d && b[1] === 0x4d)) return false;
  const v = new DataView(b.buffer, b.byteOffset, b.byteLength);
  const ok = (o, n) => o >= 0 && o + n <= b.length;
  const u16 = (o) => (ok(o, 2) ? v.getUint16(o, le) : -1);
  const u32 = (o) => (ok(o, 4) ? v.getUint32(o, le) : -1);
  const ifd0 = u32(4);
  let gps = -1;
  for (let k = 0, n = u16(ifd0); k < n; k++) {
    const e = ifd0 + 2 + 12 * k;
    if (u16(e) === 0x8825) gps = u32(e + 8);
  }
  if (gps < 0) return false;
  let seen = 0;
  for (let k = 0, n = u16(gps); k < n; k++) {
    const e = gps + 2 + 12 * k, tag = u16(e);
    if (tag !== 2 && tag !== 4) continue; // 2 = GPSLatitude, 4 = GPSLongitude
    const cnt = u32(e + 4), off = u32(e + 8);
    if (u16(e + 2) !== 5 || cnt < 1 || cnt > 3 || !ok(off, 8 * cnt)) return false;
    for (let j = 0; j < cnt; j++) if (u32(off + 8 * j) !== 0 || u32(off + 8 * j + 4) !== 0) return false;
    seen++;
  }
  return seen > 0;
}

/** JPEG 앞부분에서 EXIF(TIFF) 바이트를 찾는다 */
function jpegTiff(b) {
  let i = 2;
  while (i + 4 <= b.length && b[i] === 0xff) {
    const m = b[i + 1], len = (b[i + 2] << 8) | b[i + 3];
    if (m === 0xda || m === 0xd9) break;
    if (m === 0xe1 && b[i + 4] === 0x45 && b[i + 5] === 0x78 && b[i + 6] === 0x69 && b[i + 7] === 0x66 && b[i + 8] === 0 && b[i + 9] === 0) return b.subarray(i + 10, i + 2 + len);
    i += 2 + len;
  }
  return null;
}

function box(b, o) {
  if (o + 8 > b.length) return null;
  const v = new DataView(b.buffer, b.byteOffset, b.byteLength);
  let size = v.getUint32(o), hdr = 8;
  if (size === 1) { if (o + 16 > b.length) return null; size = Number(v.getBigUint64(o + 8)); hdr = 16; }
  else if (size === 0) size = b.length - o;
  if (size < hdr) return null;
  return { type: String.fromCharCode(b[o + 4], b[o + 5], b[o + 6], b[o + 7]), start: o, body: o + hdr, end: o + size };
}

/** HEIF(meta 상자)에서 Exif 항목의 파일 위치 {offset, length}. 못 찾으면 null */
export function heifExifLoc(b, metaBody, metaEnd) {
  const v = new DataView(b.buffer, b.byteOffset, b.byteLength);
  let exifId = -1, iloc = null;
  for (let o = metaBody + 4; o < Math.min(metaEnd, b.length); ) { // meta 는 FullBox (version·flags 4바이트)
    const x = box(b, o); if (!x) break;
    if (x.type === "iinf") {
      const ver = b[x.body];
      let p = x.body + 4 + (ver === 0 ? 2 : 4);
      while (p < x.end) {
        const e = box(b, p); if (!e) break;
        if (e.type === "infe" && b[e.body] >= 2) {
          const iv = b[e.body], q = e.body + 4;
          const id = iv === 2 ? v.getUint16(q) : v.getUint32(q);
          const t = q + (iv === 2 ? 2 : 4) + 2;
          if (String.fromCharCode(b[t], b[t + 1], b[t + 2], b[t + 3]) === "Exif") exifId = id;
        }
        p = e.end;
      }
    } else if (x.type === "iloc") iloc = x;
    o = x.end;
  }
  if (exifId < 0 || !iloc) return null;
  const ver = b[iloc.body];
  let p = iloc.body + 4;
  const rd = (n) => { let r = 0; for (let k = 0; k < n; k++) r = r * 256 + b[p + k]; p += n; return r; };
  const os = b[p] >> 4, ls = b[p] & 15, bs = b[p + 1] >> 4, is = ver >= 1 ? b[p + 1] & 15 : 0; p += 2;
  const count = rd(ver < 2 ? 2 : 4);
  for (let k = 0; k < count && p < iloc.end; k++) {
    const id = rd(ver < 2 ? 2 : 4);
    const method = ver >= 1 ? rd(2) & 15 : 0;
    rd(2); // data_reference_index
    const base = rd(bs), ext = rd(2);
    let first = null;
    for (let j = 0; j < ext; j++) {
      if (is) rd(is);
      const off = rd(os), len = rd(ls);
      if (!first) first = { offset: base + off, length: len };
    }
    if (id === exifId) return method === 0 && first ? first : null;
  }
  return null;
}

/** read(start, end) => Promise<Uint8Array>. 위치가 지워진 사진이면 true, 아니거나 모르면 false */
export async function gpsRedactedFrom(read, size) {
  const head = await read(0, Math.min(size, HEAD));
  if (head[0] === 0xff && head[1] === 0xd8) return tiffGpsRedacted(jpegTiff(head));
  const ftyp = box(head, 0);
  if (!ftyp || ftyp.type !== "ftyp") return false;
  // 최상위 상자 머리(16바이트)만 차례로 읽어 meta 를 찾는다. 삼성 HEIC 는 meta 가 사진 데이터(mdat) 뒤, 파일 끝 쪽에 있다.
  let meta = null;
  for (let o = ftyp.end, k = 0; o + 8 <= size && k < 32; k++) {
    const h = o + 16 <= head.length ? head.subarray(o, o + 16) : await read(o, Math.min(size, o + 16));
    const x = box(h, 0); if (!x) break;
    if (h[0] === 0 && h[1] === 0 && h[2] === 0 && h[3] === 0) { if (x.type === "meta") meta = { start: o, body: o + 8, end: size }; break; } // 크기 0 = 파일 끝까지
    if (x.type === "meta") { meta = { start: o, body: o + (x.body - x.start), end: o + (x.end - x.start) }; break; }
    o += x.end - x.start;
  }
  if (!meta) return false;
  let mb = head, base = 0;
  if (meta.end > head.length) {
    if (meta.end - meta.start > MAXEXIF) return false;
    mb = await read(meta.start, meta.end); base = meta.start;
  }
  const loc = heifExifLoc(mb, meta.body - base, meta.end - base);
  if (!loc || loc.length < 10 || loc.length > MAXEXIF || loc.offset + loc.length > size) return false;
  const ex = await read(loc.offset, loc.offset + loc.length);
  // Exif 항목 = 4바이트(TIFF 머리까지 건너뛸 길이) + "Exif\0\0" + TIFF
  const skip = ((ex[0] << 24) | (ex[1] << 16) | (ex[2] << 8) | ex[3]) >>> 0;
  return tiffGpsRedacted(ex.subarray(4 + skip));
}

/** 브라우저의 File 하나. 읽기에 실패하면 false (경고를 띄우지 않는다) */
export function gpsRedacted(file) {
  if (!file || !/^image\//.test(file.type || "") && !/\.(jpe?g|heic|heif|avif)$/i.test(file.name || "")) return Promise.resolve(false);
  const read = (s, e) => file.slice(s, e).arrayBuffer().then((a) => new Uint8Array(a));
  return gpsRedactedFrom(read, file.size).catch(() => false);
}

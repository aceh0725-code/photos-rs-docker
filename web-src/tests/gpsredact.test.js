import { describe, it, expect } from "vitest";
import { tiffGpsRedacted, gpsRedactedFrom, tiffGpsMissing, gpsMissingFrom } from "../src/lib/core/gpsredact.js";

// 작은 TIFF(EXIF): IFD0 에 GPS 포인터 하나, GPS IFD 에 위도(2)·경도(4). zero 면 안드로이드처럼 값만 0 으로 덮는다.
function tiff({ zero = false, gps = true, realZero = false } = {}) {
  const b = new Uint8Array(120), v = new DataView(b.buffer);
  b.set([0x49, 0x49, 0x2a, 0], 0); v.setUint32(4, 8, true);
  v.setUint16(8, gps ? 1 : 0, true);
  if (gps) { v.setUint16(10, 0x8825, true); v.setUint16(12, 4, true); v.setUint32(14, 1, true); v.setUint32(18, 26, true); }
  v.setUint16(26, 2, true);
  [[2, 56], [4, 80]].forEach(([tag, off], k) => {
    const e = 28 + 12 * k;
    v.setUint16(e, tag, true); v.setUint16(e + 2, 5, true); v.setUint32(e + 4, 3, true); v.setUint32(e + 8, off, true);
    for (let j = 0; j < 3; j++) {
      v.setUint32(off + 8 * j, zero || realZero ? 0 : 37 + j, true);
      v.setUint32(off + 8 * j + 4, zero ? 0 : 1, true);
    }
  });
  return b;
}

function jpeg(t) {
  const len = t.length + 8;
  return new Uint8Array([0xff, 0xd8, 0xff, 0xe1, len >> 8, len & 255, 0x45, 0x78, 0x69, 0x66, 0, 0, ...t, 0xff, 0xda, 0, 2]);
}

const u32 = (n) => [(n >>> 24) & 255, (n >>> 16) & 255, (n >>> 8) & 255, n & 255];
const u16 = (n) => [(n >> 8) & 255, n & 255];
const bx = (type, body) => [...u32(8 + body.length), ...[...type].map((c) => c.charCodeAt(0)), ...body];

// 삼성처럼 meta 를 mdat 뒤에 둔 HEIC: mdat 안에 Exif 항목(4바이트 + "Exif\0\0" + TIFF), iloc 버전 1
function heic(t) {
  const ftyp = bx("ftyp", [..."heic"].map((c) => c.charCodeAt(0)).concat([0, 0, 0, 0]));
  const exif = [0, 0, 0, 6, 0x45, 0x78, 0x69, 0x66, 0, 0, ...t];
  const mdat = bx("mdat", [...new Array(300).fill(7), ...exif]);
  const exifOff = ftyp.length + 8 + 300;
  const infe = (id, type) => bx("infe", [2, 0, 0, 0, ...u16(id), 0, 0, ...[...type].map((c) => c.charCodeAt(0)), 0]);
  const iinf = bx("iinf", [0, 0, 0, 0, ...u16(2), ...infe(1, "hvc1"), ...infe(2, "Exif")]);
  const item = (id, off, len) => [...u16(id), ...u16(0), ...u16(0), ...u16(1), ...u32(off), ...u32(len)];
  const iloc = bx("iloc", [1, 0, 0, 0, 0x44, 0x00, ...u16(2), ...item(1, ftyp.length + 8, 300), ...item(2, exifOff, exif.length)]);
  const meta = bx("meta", [0, 0, 0, 0, ...bx("hdlr", new Array(24).fill(0)), ...iinf, ...iloc]);
  return new Uint8Array([...ftyp, ...mdat, ...meta]);
}

const run = (b) => gpsRedactedFrom((s, e) => Promise.resolve(b.subarray(s, Math.min(e, b.length))), b.length);

describe("위치 정보 지워짐 감지", () => {
  it("TIFF: 값이 0/0 으로 덮였을 때만 지워짐", () => {
    expect(tiffGpsRedacted(tiff({ zero: true }))).toBe(true);
    expect(tiffGpsRedacted(tiff())).toBe(false);
    expect(tiffGpsRedacted(tiff({ realZero: true })), "진짜 0도(0/1)").toBe(false);
    expect(tiffGpsRedacted(tiff({ gps: false })), "GPS 항목 없음").toBe(false);
    expect(tiffGpsRedacted(new Uint8Array(4))).toBe(false);
  });
  it("JPEG", async () => {
    expect(await run(jpeg(tiff({ zero: true })))).toBe(true);
    expect(await run(jpeg(tiff()))).toBe(false);
  });
  it("HEIC: meta 가 파일 뒤쪽에 있어도 Exif 항목을 찾는다", async () => {
    expect(await run(heic(tiff({ zero: true })))).toBe(true);
    expect(await run(heic(tiff()))).toBe(false);
  });
  it("모르는 형식·깨진 파일은 false", async () => {
    expect(await run(new Uint8Array([1, 2, 3, 4, 5, 6, 7, 8, 9]))).toBe(false);
    expect(await run(heic(tiff({ zero: true })).subarray(0, 200))).toBe(false);
  });
});

describe("위치 없음 감지", () => {
  const miss = (b) => gpsMissingFrom((s, e) => Promise.resolve(b.subarray(s, Math.min(e, b.length))), b.length);
  it("TIFF: 지워졌거나 GPS 항목이 없으면 없음, 값이 있으면 있음", () => {
    expect(tiffGpsMissing(tiff({ zero: true }))).toBe(true);
    expect(tiffGpsMissing(tiff({ gps: false }))).toBe(true);
    expect(tiffGpsMissing(tiff())).toBe(false);
    expect(tiffGpsMissing(tiff({ realZero: true }))).toBe(false);
    expect(tiffGpsMissing(new Uint8Array(4)), "읽을 수 없으면 모른다").toBe(false);
  });
  it("JPEG·HEIC", async () => {
    expect(await miss(jpeg(tiff()))).toBe(false);
    expect(await miss(jpeg(tiff({ gps: false })))).toBe(true);
    expect(await miss(jpeg(tiff({ zero: true })))).toBe(true);
    expect(await miss(new Uint8Array([0xff, 0xd8, 0xff, 0xda, 0, 2])), "EXIF 가 아예 없는 JPEG").toBe(true);
    expect(await miss(heic(tiff()))).toBe(false);
    expect(await miss(heic(tiff({ gps: false })))).toBe(true);
    expect(await miss(new Uint8Array(40)), "모르는 형식").toBe(false);
  });
});

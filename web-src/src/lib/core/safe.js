// 일부러 무시하는 오류를 다루는 도우미.
//
// 빈 catch 는 두 종류다.
//  1) 의도된 무시: 저장소·브라우저 기능이 없는 환경, 이미 정리된 지도 객체, 반응값 읽기(의존 등록) 등.
//     코드에는 `catch { /* 의도: 사유 */ }` 처럼 사유를 적는다. 분류표는 docs/silent-catch.md.
//  2) 숨기면 곤란한 오류: 네트워크·목록 불러오기 등. 화면은 그대로 두되 `noted(어디, 오류)` 로 진단 기록(sh.gxLog,
//     설정 > 진단의 복사/저장에 들어간다)에 남긴다.

import { sh } from "./shared.js";
/** 함수를 실행하고, 던지면 fallback 을 돌려준다 (의도된 무시 한 줄짜리용). */
export function safe(fn, fallback) {
  try {
    return fn();
  } catch {
    /* 의도: 호출한 쪽이 fallback 으로 충분하다고 정한 경우 */
    return fallback;
  }
}

/** 무시하되 진단 기록에는 남긴다. 기록 자체가 실패해도 아무 일도 하지 않는다. */
export function noted(where, e) {
  try {
    const L = sh.gxLog || (sh.gxLog = []);
    L.push({ k: "silent-error", t: Math.round(performance.now()), where, msg: String((e && e.message) || e).slice(0, 160) });
    if (L.length > 300) L.splice(0, L.length - 300);
  } catch {
    /* 의도: 진단 기록이 안 되어도 앱 동작에는 영향이 없다 */
  }
}

// 화면 언어 고르기 (설정 > 언어). public/assets/i18n-p35.js 의 앞부분을 옮긴 것이다. 동작은 같다.
// 한국어면 아무것도 바꾸지 않고, 다른 언어면 main.js 가 사전(web-src/data/i18n-dict.json)과 번역기(translate.js)를 받아 화면을 띄우기 전에 켠다.
import { sh } from "../core/shared.js";
/* 0.35.0: 화면 글자를 한국어 / English / 简体中文 / 日本語 로 바꿔 보여 준다 (설정 > 화면 > 언어: 시스템·한국어·English·中文·日本語).
   앱 글자는 한국어로 쓰여 있으므로, 화면에 나타난 글자(와 aria-label·title·placeholder)를 사전과 규칙으로 바꾼다.
   - 사전에 없는 글자는 그대로 둔다 (한국어로 남는다). 폴더·앨범·파일 이름 같은 사용자 글자는 바꾸지 않는다.
   - 한국어면 아무 일도 하지 않는다. */
var LS = "gx.lang";
let lang = "ko", IDX;
export function install() {
  function pick() {
    var v = "system"; try { v = localStorage.getItem(LS) || "system"; } catch (e) {}
    if (v === "system") {
      // 0.44.26: 처음 실행(저장된 선택 없음)에는 브라우저/기기 언어 목록에서 지원하는 첫 언어를 고른다. 모르는 외국어는 English, 언어를 알 수 없으면 한국어.
      var L = (navigator.languages && navigator.languages.length ? navigator.languages : [navigator.language]).filter(Boolean), r = "";
      for (var q = 0; q < L.length && !r; q++) { var n = String(L[q]).toLowerCase(); r = n.indexOf("ko") === 0 ? "ko" : n.indexOf("zh") === 0 ? "zh" : n.indexOf("ja") === 0 ? "ja" : n.indexOf("en") === 0 ? "en" : ""; }
      v = r || (L.length ? "en" : "ko");
    }
    return v;
  }
  lang = pick(); IDX = { en: 0, zh: 1, ja: 2 }[lang];
  sh.gxLang = lang;
  sh.gxLangSetting = function () { try { return localStorage.getItem(LS) || "system"; } catch (e) { return "system"; } };
  sh.gxSetLang = function (v) { try { localStorage.setItem(LS, v); } catch (e) {} location.reload(); };
  document.documentElement.lang = { ko: "ko", en: "en", zh: "zh-CN", ja: "ja" }[lang];
}
/** 사전이 필요한 언어(한국어가 아님)인가 */
export const needsDict = () => IDX != null;
/** 사전과 번역기를 받아 켠다. 받기에 실패해도 화면은 띄운다(예전처럼 한국어로 남는다). */
export function loadDict() {
  // 0.87.2: 앱 전용 문구 사전(i18n-gallery.json, 앱 저장소 assets 에서 복사)도 함께 쓴다 (앱과 같은 번역)
  return Promise.all([import("../../../data/i18n-dict.json"), import("./translate.js"), import("../../../data/i18n-gallery.json")])
    .then(([d, t, g]) => t.run(d.default, lang, IDX, g.default))
    .catch((e) => setTimeout(() => { throw e; }));
}

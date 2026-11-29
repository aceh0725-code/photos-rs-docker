// 예전 public/assets/*-pNN.js 덧붙임 스크립트를 옮긴 모듈들을 시작할 때 한 번씩 켠다 (FE-5).
// 예전에는 index.html 의 defer 스크립트로 앱보다 먼저, 아래 순서대로 실행됐다. boot.js 가 이 파일을 가장 먼저 불러와 같은 순서를 지킨다.
// 예전처럼 하나가 실패해도 다음 것이 막히지 않게 따로 감싸고, 오류는 삼키지 않고 다음 틱에 다시 던진다.
import { install as touchGuard } from "./touch-guard.js";
import { install as extras } from "./extras.js";
import { install as motion } from "./motion.js";
import { install as tools } from "../../screens/tools.js";
import { install as upload } from "../../screens/upload.js";
import { install as histogram } from "../../viewer/histogram.js";
import { install as longPress } from "../long-press.js";
import { install as pinch } from "../pinch.js";
import { install as gridEngine } from "../grid-engine.js";
import { install as navLog } from "../diag/nav-log.js";
import { install as envCard } from "../../viewer/env-card.js";
import { install as gridVideo } from "../grid-video.js";
import { install as lang } from "../i18n/lang.js";

// 상세 성능 계측은 ?diag=1 이나 진단 패널로 켠 브라우저에서만 받는다 (일반 시작 경로에는 요청이 없다). 예전 pwa.js 가 하던 일이다.
try {
  if (new URLSearchParams(location.search).get("diag") === "1" || localStorage.getItem("photos.diag.enabled.v1") === "1")
    import("../diag/trace.js").then((m) => m.install());
} catch { /* 의도: 저장소를 쓸 수 없는 환경이면 계측을 켜지 않는다 */ }

for (const f of [touchGuard, extras, motion, tools, upload, histogram, longPress, pinch, gridEngine, navLog, envCard, gridVideo, lang]) {
  try {
    f();
  } catch (e) {
    setTimeout(() => {
      throw e;
    });
  }
}

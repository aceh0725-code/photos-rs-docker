// 불러오기만 해도 동작하는 모듈들(전역 이벤트·window 연결)을 시작할 때 한꺼번에 불러온다.
// 예전 core.js 가 통째로 불려오던 때와 같은 시점에 같은 부수 효과가 일어나게 하는 자리다.
import { sh } from "./shared.js";
import "./addons.js"; // 예전 덧붙임 스크립트들 (예전에도 앱보다 먼저 실행됐다)
import "./scroll-guard.js"; // 타임라인 스크롤 위치 보호 (Storage 를 가로채므로 가장 먼저)
import "./header-fold.js"; // 아래로 내리면 제목줄 접기
import "./here.js"; // 시작할 때 현재 위치 알림
import "./media.js"; // sh.gxAb
import "./albums.js"; // 터치 중 갱신 보류 표시
import "./version.js"; // 화면으로 돌아올 때 새 버전 확인
import "./idle.js"; // 스크롤 직후 한가함 판단
import "./backstack.js"; // 뒤로가기 기준 쌓기·popstate
import "./map-heat.js"; // 저장된 열지도 단계
import "./geo.js"; // sh.gxPlaceLoad

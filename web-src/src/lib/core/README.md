# lib/core: 화면 공용 모듈 (옛 core.js 를 나눈 것)

0.60.10 에서 3,956줄짜리 `core.js` 를 도메인별 모듈로 나눴다. 모듈마다 800줄 이하이고, 순환 불러오기는 없다.
불러올 때는 항상 필요한 모듈에서 직접 가져온다 (`import { apiFetch } from "../lib/core/net.js"`).

| 모듈 | 내용 |
|---|---|
| layout | 창 너비 기준 열 수 후보 (`gridColumnSteps`, `gxDC`) |
| registry | 사진 버전표(`gxReg`/`gxVs`), 앨범 소속(`gxAlbOf`), 캐시 갱신 표(`gxEp`) — 다른 모듈이 모두 기대는 맨 아래층 |
| net | `apiFetch`, `HttpError`, `csrfToken`, `authApi`(세션·로그인·타임라인) |
| media | 사진 주소(`thumbUrl`/`previewUrl`/`gxXm`), 날짜 묶기(`groupKey`/`groupLabel`/`dateGrain`), 비율(`aspectOf`) |
| scrub | 스크롤 막대 글자(`gxScrubIndex`/`gxScrubMonth`) |
| grid | 격자 간격·머리글 높이·열 수 저장(`savedColumns`) |
| geometry | 타임라인 줄 배치(`layoutRows`), 썸네일 크기(`thumbSizeFor`), 다시 받기 상수, 시간 글자(`clockText`) |
| dates | 기간 글자(`gxYM`/`gxRange`) |
| nav | 탭 목록(`gxTabs`), 날짜 묶음 이름(`gxT`/`gxRc`) |
| backstack | 뒤로가기 기준 쌓기, 즐겨찾기 목록, 종료 안내 |
| folders / albums / discover | 폴더·앨범·발견 화면의 기억 저장소와 보조 함수 |
| info | 정보 카드 글자·아이콘 (`dateTimeText`, `BXI`, `bx*`) |
| pano | 360° 판별·아이콘 |
| geo | 국가·지역 이름 찾기 (`gxLoadGeo`/`gxRegion`) |
| idle / version | 한가할 때 실행, 새 버전 확인 |
| map-core / map-data / map-style / map-heat / map-country / map-cq / map-sheet | 지도: 설정·좌표 도우미 / 데이터 요청·기억 / 색·스타일 / 열지도·설치 / 국가 경계·이름 / 국가별 사진 목록 / 아래 시트 높이·핀 |
| session | 초기화, 범위(scope), 설정 목록, 로그아웃·계정 전환 정리, 탭 전환 |
| addons | 예전 덧붙임 스크립트를 옮긴 모듈들의 `install()` 을 예전 순서대로 부름 (touch-guard·extras·motion 은 이 폴더, 나머지는 `screens/`·`viewer/`·`lib/` 에 있음. 표는 docs/frontend-legacy.md) |
| touch-guard / extras / motion | 관성 스크롤 튐 방지·맨 위로 고정 / 속도 측정·로그인 실패 이유 / 공용 핀치 설정·날아가는 애니메이션(`GxMod`) |
| boot | 불러오기만으로 동작하는 모듈(전역 이벤트, `sh` 에 값 달기)을 시작할 때 한꺼번에 불러옴 |

주의: `export let` 값은 가져온 쪽에서 바꿀 수 없다. 바꿔야 하면 그 모듈에 `setXxx` 함수를 둔다 (`setMxHeatLv`, `setMxCqYf`).

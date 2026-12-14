# Third-party notes

이 저장소와 릴리스 묶음에 들어 있는 남의 저작물과 그 라이선스입니다.

## 화면에 함께 들어 있는 것
| 대상 | 위치 | 라이선스 |
| --- | --- | --- |
| Svelte 5, Vite (빌드 도구) | `web-src` 의존성 | MIT |
| @tanstack/virtual-core | 번들 | MIT |
| MapLibre GL JS 5.24.2 | `web-src/public/vendor/maplibre-5.24.2` | BSD-3-Clause (폴더 안 LICENSE.txt) |
| Media Chrome 4.19.3 (Mux) | 번들, `assets/vendor-media-chrome.js` | MIT |
| Noto Sans KR | `web-src/public/fonts/notosanskr` | SIL OFL 1.1 |
| Google Sans | `web-src/public/fonts/googlesans` | SIL OFL 1.1 (폴더 안 LICENSE.txt) |
| Pretendard 1.3.9 (Variable, 필요한 글자 조각만) | `web-src/public/fonts/pretendard` | SIL OFL 1.1 (폴더 안 LICENSE.txt) |
| Noto Sans 지도 글리프 | `web-src/public/maps/glyphs` | SIL OFL 1.1 |
| flag-icons 7.6.0 | `web-src/public/maps/flags` | MIT (폴더 안 LICENSE.flag-icons.txt) |
| 세계·나라 경계 (Natural Earth) | `maps/world.json`, `maps/countries.json` | Public domain |
| 한국 시·군·구 경계 (통계청 2018, southkorea-maps) | `maps/kr-sigungu.json` | 자유 이용 (출처 표시) |
| 도시 경계 (geoBoundaries gbOpen) | 관리자가 내려받는 파일 | CC BY 4.0 |
| 지도 타일 (선택, OpenFreeMap) | 실행 중 외부에서 받음 | © OpenStreetMap contributors (ODbL), OpenMapTiles (CC BY 4.0) |

지도 관련 자세한 검토는 `docs/map-license-review.md`, 표시는 `web-src/public/maps/NOTICE.txt` 에 있습니다.

## 서버 (Rust 크레이트)
`backend/Cargo.lock` 의 의존성은 MIT / Apache-2.0 / BSD / ISC / Zlib / Unicode-3.0 계열입니다. 눈여겨볼 것:
- `fernet` — MPL-2.0 (고치지 않고 그대로 씀. 고치면 그 파일만 공개하면 됨)
- `mozjpeg`, `mozjpeg-sys` — IJG / BSD-3-Clause / Zlib ("this software is based in part on the work of the Independent JPEG Group")
- GPL·AGPL 크레이트는 없습니다 (`cargo metadata` 로 0.73.0 에서 확인).

## Docker 이미지에 함께 들어가는 프로그램
- libheif (LGPL-3.0), libde265 (LGPL-3.0), dav1d (BSD-2-Clause): 동적 연결. HEIC/AVIF 를 읽는 데만 씁니다.
- ffmpeg (배포판 패키지, LGPL/GPL 구성): 별도 프로세스로 실행합니다. 이미지를 다시 배포하면 해당 배포판의 소스 제공 조건을 따릅니다.
- PostgreSQL (PostgreSQL License).
- HEVC(H.265)·HEIC 는 특허 풀이 있는 형식입니다. 이 프로젝트는 디코더를 직접 담지 않고 배포판 패키지를 씁니다.

## 설계만 참고한 것 (코드 없음)
- 사진 편집기(0.44.11, 0.55.10 에서 삭제): Filerobot Image Editor, TOAST UI Image Editor, Cropper.js 의 UX 만 참고. 코드 포함 없음.
- 화면 모양 일부는 Google Material 3 가이드라인을 참고했습니다 (코드·자산 포함 없음).

## 직접 만든 그림
- `web-src/public/assets/login-bg-2.jpg` (로그인 배경): 이 프로젝트에서 코드로 직접 그린 그림입니다(아침 하늘과 능선). 프로젝트와 같은 라이선스로 배포합니다.

## 상표
"Synology", "DSM" 은 Synology Inc. 의 상표입니다. 이 프로젝트는 Synology 와 관계가 없으며, DSM 의 공개 Web API 로 로그인·권한 확인만 합니다.

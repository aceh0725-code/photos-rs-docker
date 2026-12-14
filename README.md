# nPhoto

사진·동영상 폴더를 보여 주는 자가 호스팅 사진 앱입니다. 사진 원본의 내용은 고치지 않고, 지우는 것은 사용자가 고른 사진·폴더만 권한과 읽기 전용 연결을 확인한 뒤에 합니다(시놀로지 폴더는 DSM 휴지통 규칙, 앱 폴더는 `#recycle` 로 이동).
로그인은 앱에서 만든 계정이 기본이고, Synology NAS 에서는 "Synology 계정으로 로그인"도 쓸 수 있습니다.

- **앱 계정**: 앱 폴더 안의 `library` 만 봅니다. 올린 사진도 `library` 에 들어갑니다.
- **Synology 계정**: `library` 에 더해 시놀로지 `photo`·`homes` 폴더를 DSM 권한 그대로 봅니다.
- **단독 실행(Docker)**: 시놀로지 없이 앱 계정과 `library` 폴더만으로 씁니다 (`docker-compose.local.yml`).

A self-hosted photo app for your photo folders. It never modifies originals; it deletes only the photos or folders you select, after permission and read-only-mount checks. Sign in with app-managed accounts (their photos live in the app's own `library` folder) or, on a Synology NAS, with a Synology account that additionally sees the NAS photo folders under DSM permissions. Also runs standalone on any Docker host.

> 이 프로젝트는 Synology Inc. 와 관계가 없습니다. "Synology", "DSM" 은 Synology Inc. 의 상표입니다.

## 특징
- 타임라인 · 폴더 · 앨범 · 지도 · 발견(N년 전 오늘 등) · 검색
- 보이는 폴더 고르기(설정), 계정별 권한 (DSM 폴더 권한 또는 자체 계정)
- 업로드, 새 폴더 만들기·폴더 삭제, 사진 삭제, 저장공간 절약(중복 의심·큰 파일·RAW 찾기)
- 공유 링크(만료일·비밀번호·다운로드 여부), 업로드 요청 링크
- HEIC/AVIF·라이브 포토·동영상 미리보기, EXIF 정보
- 저사양 NAS(DS918+ 급, 4GB) 기준으로 맞춘 메모리·디스크 사용: 주기적 폴링 없음(디스크 절전 유지), 썸네일은 필요할 때만 생성
- PWA: 홈 화면에 설치, 썸네일 기기 캐시

## 구성
| 폴더 | 내용 |
| --- | --- |
| `backend/` | Rust (axum, tokio-postgres) API · 워커 |
| `web-src/` | Svelte 5 + Vite 화면 소스 |
| `web/dist/` | 화면 빌드 결과 (저장소에는 없음, Actions 가 만든다) |
| `docs/` | 사용한 외부 자료의 라이선스 |
| `tools/` | DB 시작·예전 설치 가져오기 스크립트 |

## 설치 (Docker, NAS 에서 빌드하지 않음)
이미지는 GitHub Actions 가 만들어 `ghcr.io/aceh0725-code/photos-rs-docker` 에 올립니다 (x86_64 전용).

1. `docker-compose.yml` 과 `tools/db-entrypoint.sh` 를 같은 구조로 NAS 의 `/volume1/docker/photos-rs` 에 둡니다.
2. 접속 방법을 정합니다. 기본 설정은 NAS 자신(127.0.0.1:8091)에서만 열리고 HTTPS 전용 쿠키를 쓰므로 `http://<NAS 주소>:8091` 로는 접속되지 않습니다.
   - 권장: Tailscale HTTPS. 설정은 그대로 두고, 실행 뒤 NAS 에서 `sudo tailscale serve --bg --https=15001 http://127.0.0.1:8091` 을 한 번 합니다.
   - 집 안 네트워크에서만 http: `.env` 에 `API_BIND=0.0.0.0`, `APP_COOKIE_SECURE=false` 를 적습니다.
3. Synology 계정으로 로그인하려면 DSM 포트를 맞춥니다. 기본값은 14001 이고, DSM 기본 포트(5000)를 쓰면 `.env` 에 `DSM_BASE_URL=http://host.docker.internal:5000` 을 적습니다.
4. 실행: `sudo docker compose up -d`
5. **외부에서 접속할 수 있게 열기 전에 첫 계정을 먼저 만듭니다.**

처음 설치하면 [`INSTALL.txt`](INSTALL.txt) 를 위에서부터 따라 하세요 (단독 실행, 계정, 앱 폴더 설명 포함).

- 업데이트: `sudo docker compose pull` 다음 `sudo docker compose up -d --remove-orphans`
- 되돌리기: `.env` 에 `PHOTOS_RS_TAG=v<버전>` 을 적고 업데이트를 다시 합니다 (DB 마이그레이션은 되돌려지지 않습니다).
- 기존 설치의 `.env` 와 데이터 폴더(`pgdata`, `library`, `secrets`, `derivatives`)는 그대로 둡니다. 비밀값(`.env`, `secrets/`)은 저장소에 없으며 처음 실행할 때 만들어집니다.

## 외부로 나가는 정보
사진 파일은 밖으로 보내지 않습니다. 아래 경우에만 외부 서버에 접속합니다.

| 언제 | 어디로 | 보내는 것 | 끄기 |
| --- | --- | --- | --- |
| 촬영 당시 날씨·지형 고도 (worker, 기본 켜짐) | Open-Meteo | 사진의 좌표를 줄인 값(날씨 0.1°, 고도 0.001°≈100m)과 날짜 | `.env` 에 `ENV_ENABLED=0` |
| 지도 화면 (브라우저, 기본 켜짐) | `tiles.openfreemap.org` | 보고 있는 지도 위치의 타일 요청 (접속 IP 포함) | `.env` 에 `MAP_TILES_URL=` (비우면 앱에 든 간단한 세계 지도) |
| 지도에서 장소를 검색할 때 | OpenStreetMap Nominatim | 입력한 검색어 (쿠키 없이) | 장소 검색을 쓰지 않으면 나가지 않음 |
| 관리자가 도시 경계를 받을 때 | geoBoundaries | 고른 나라 | 받기를 누르지 않으면 나가지 않음 |
| 사진 정보·검색을 쓸 때, 기기 이름 표가 7일 넘게 오래된 경우 | Google (`storage.googleapis.com`) | 없음 (공개 파일을 받기만 함) | 끄는 설정 없음 |

## 안드로이드 앱
[nPhoto 안드로이드 앱](https://github.com/aceh0725-code/photos-rs-android)에서 APK를 받을 수 있습니다 (Android 8.0 이상, arm64). 서버 사진과 폰 사진을 함께 보고, 폰 사진을 서버로 백업합니다.

## 개발
```sh
cd web-src && npm ci && npm run build      # 화면
cd backend && cargo build --release         # 서버 (libheif-dev, nasm 필요)
```

## 라이선스
GNU AGPL-3.0 (`LICENSE`). 고쳐서 남에게 서비스로 제공하면 고친 소스도 같은 라이선스로 공개해야 합니다. 함께 들어 있는 글꼴·지도 데이터·라이브러리의 라이선스는 `docs/THIRD_PARTY.md` 에 있습니다.

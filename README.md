# photos-rs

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

1. `docker-compose.yml` 과 `tools/db-entrypoint.sh` 를 같은 구조로 NAS 의 `/volume1/docker/photos-rs` 에 둡니다. 설정을 바꾸려면 `.env.example` 을 참고해 `.env` 를 만듭니다. 기존 설치의 `.env` 와 데이터 폴더(`pgdata`, `library`, `secrets`, `derivatives`)는 그대로 둡니다.
2. 처음 실행: `sudo docker compose up -d`
3. 업데이트: `sudo docker compose pull` 다음 `sudo docker compose up -d --remove-orphans`
4. 되돌리기: `.env` 에 `PHOTOS_RS_TAG=v<버전>` 을 적고 3번을 다시 합니다 (DB 마이그레이션은 되돌려지지 않습니다).

계정·앱 폴더·단독 실행 설명은 `INSTALL.txt` 를 보세요 (거기의 빌드 명령 `--build` 는 이 저장소에서는 필요 없습니다).
비밀값(`.env`, `secrets/`)은 저장소에 없으며 처음 실행할 때 만들어집니다.

## 개발
```sh
cd web-src && npm ci && npm run build      # 화면
cd backend && cargo build --release         # 서버 (libheif-dev, nasm 필요)
```

## 라이선스
GNU AGPL-3.0 (`LICENSE`). 고쳐서 남에게 서비스로 제공하면 고친 소스도 같은 라이선스로 공개해야 합니다. 함께 들어 있는 글꼴·지도 데이터·라이브러리의 라이선스는 `docs/THIRD_PARTY.md` 에 있습니다.

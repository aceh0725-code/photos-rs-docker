# 빌드 컨텍스트는 저장소 루트다 (docker-compose.yml 의 build.context: .).
# 백엔드는 Rust 실행 파일 하나(`photos`)다. api 와 worker 가 같은 이미지를 쓰고, 실행할 때 하위 명령으로 나뉜다.
#   photos api     — 웹 API + 화면 (8080)
#   photos worker  — 색인·썸네일·동영상 작업, 폴더 감시, 주기 작업, 원본 전달(media, 8081)
#
# 대상(target)은 두 가지다.
#   prebuilt (기본): backend/bin/photos 에 미리 빌드해 넣은 실행 파일을 쓴다. NAS 에서 컴파일하지 않으므로 빌드가 1~2분이면 끝난다.
#   source         : 이미지 안에서 소스로 직접 빌드한다 (DS918+ 에서는 30분 이상 걸리고 메모리를 많이 쓴다. PC 에서 쓰는 것을 권한다).
#
# 단계 순서가 중요하다: BuildKit 이 아닌 예전 빌더(일부 NAS 의 Docker)는 대상 단계 "앞의 모든 단계"를 순서대로 빌드한다.
# 그래서 NAS 에서 쓰는 prebuilt 를 앞에 두고, Rust 컴파일 단계(build, source)는 맨 뒤에 둔다.
ARG BASE_IMAGE=ubuntu:26.04
ARG FFMPEG_IMAGE=mwader/static-ffmpeg:7.1

# ffmpeg: apt 로 설치하면 라이브러리 110여 개를 받아 NAS 에서 오래 걸린다. 정적 빌드(실행 파일 2개)를 복사한다.
FROM ${FFMPEG_IMAGE} AS ffmpeg-static

# 실행 환경: HEIC/AVIF 디코더(libheif + 플러그인)와 ffmpeg 만 있으면 된다 (파이썬 없음).
FROM ${BASE_IMAGE} AS runtime
RUN apt-get update \
 && apt-get install -y --no-install-recommends libheif1 libheif-plugin-libde265 libheif-plugin-dav1d \
 && rm -rf /var/lib/apt/lists/*
COPY --from=ffmpeg-static /ffmpeg /ffprobe /usr/local/bin/
WORKDIR /srv
# 미리보기 볼륨 자리. Docker 는 새 볼륨을 처음 연결할 때 이 폴더의 소유자를 가져온다.
ARG NAS_UID=0
ARG NAS_GID=0
RUN mkdir -p /app-data/derivatives && chown "${NAS_UID}:${NAS_GID}" /app-data/derivatives
COPY backend/migrations /srv/migrations
# 화면: web/dist (web-src 의 Svelte 5 빌드본 + 예전부터 쓰던 덧붙임 스크립트). js·css 등은 gzip 으로도 만들어 두고, 받는 쪽이 gzip 을 받으면 .gz 를 그대로 보낸다.
COPY web/dist /srv/web
RUN find /srv/web -type f \( -name "*.js" -o -name "*.css" -o -name "*.json" -o -name "*.html" -o -name "*.svg" -o -name "*.webmanifest" \) -size +1k -exec gzip -k -9 {} +
ENV WEB_DIST=/srv/web MIGRATIONS_DIR=/srv/migrations RUST_BACKTRACE=0
# 실행 uid 는 compose 의 `user:` 로 지정한다 (NAS 사진 읽기 / api 전용 계정).

# 기본: 미리 빌드한 실행 파일 (x86_64, Ubuntu 26.04 용)
FROM runtime AS prebuilt
# photos.sha256 은 tools/release.sh 가 만든다. 실행 파일이 바뀌었거나 짝이 안 맞으면 여기서 빌드가 멈춘다.
COPY backend/bin/photos backend/bin/photos.sha256 /tmp/bin/
RUN cd /tmp/bin && sha256sum -c photos.sha256 \
 && install -m 755 photos /usr/local/bin/photos && rm -rf /tmp/bin \
 && /usr/local/bin/photos version

# 소스에서 빌드 (선택)
FROM ${BASE_IMAGE} AS build
RUN apt-get update \
 && apt-get install -y --no-install-recommends ca-certificates curl build-essential nasm pkg-config libheif-dev zlib1g-dev \
 && rm -rf /var/lib/apt/lists/*
ENV RUSTUP_HOME=/opt/rustup CARGO_HOME=/opt/cargo PATH=/opt/cargo/bin:$PATH
RUN curl -sSfo /tmp/rustup-init https://static.rust-lang.org/rustup/dist/x86_64-unknown-linux-gnu/rustup-init \
 && chmod +x /tmp/rustup-init && /tmp/rustup-init -y --no-modify-path --profile minimal --default-toolchain stable && rm /tmp/rustup-init
WORKDIR /build
COPY backend/Cargo.toml backend/Cargo.lock ./
# 의존성만 먼저 빌드해 둔다 (소스만 바뀌면 이 층을 다시 쓴다)
RUN mkdir src && echo 'fn main() {}' > src/main.rs && cargo build --release --locked && rm -rf src
COPY backend/src ./src
RUN touch src/main.rs && cargo build --release --locked && cp target/release/photos /photos

FROM runtime AS source
COPY --from=build /photos /usr/local/bin/photos
RUN /usr/local/bin/photos version

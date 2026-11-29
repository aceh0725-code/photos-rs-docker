#!/bin/sh
# 예전 설치 폴더의 설정·키·데이터를 이 폴더로 가져온다 (1회).
#   사용: cd /volume1/docker/photos-rs && sudo sh tools/import-from.sh /volume1/docker/photos
#   먼저 예전 설치를 멈춘다: (예전 폴더에서) sudo docker compose down
# 가져오는 것
#   .env                 그대로 복사 (이 폴더의 .env 는 .env.bak-<시각> 으로 남긴다)
#   secrets/             session_secret, postgres_password 를 그대로 (로그인 서명 키·DB 비밀번호가 같아진다)
#   pgdata/, derivatives/  이 폴더 쪽이 비어 있을 때만 복사 (cp -a: 소유자·권한 유지). 이미 옮겨 두었으면 건너뛴다
# 맞춰 주는 것
#   접속 포트(API_PORT), 쿠키 이름(APP_COOKIE_NAME): .env 에 없으면 예전 설치의 기본값을 적어 둔다
#     → 같은 주소(tailscale serve 설정)로 접속하고, 이미 로그인한 기기도 다시 로그인하지 않는다
#   주기 폴더 훑기(INDEX_*_INTERVAL_*): 예전 .env 에 있으면 주석으로 막는다 (이제 폴더 감시 + 새로고침만 쓴다)
set -eu
OLD="${1:-}"
NEW="$(pwd)"
if [ -z "$OLD" ] || [ ! -d "$OLD" ]; then
  echo "사용: sudo sh tools/import-from.sh <예전 설치 폴더>"; exit 2
fi
OLD="$(cd "$OLD" && pwd)"
if [ "$OLD" = "$NEW" ]; then echo "예전 폴더와 이 폴더가 같습니다"; exit 2; fi
if [ ! -f "$NEW/docker-compose.yml" ] || ! grep -q "photos-rs" "$NEW/docker-compose.yml"; then
  echo "새 photos-rs 폴더 안에서 실행하세요"; exit 2
fi
if [ -f "$OLD/pgdata/postmaster.pid" ]; then
  echo "예전 DB 가 아직 켜져 있는 것 같습니다 ($OLD/pgdata/postmaster.pid)."
  echo "예전 폴더에서 'sudo docker compose down' 으로 멈춘 뒤 다시 실행하세요."
  exit 1
fi
stamp="$(date +%Y%m%d-%H%M%S)"

# 1) .env
if [ -f "$OLD/.env" ]; then
  [ -f "$NEW/.env" ] && cp -p "$NEW/.env" "$NEW/.env.bak-$stamp"
  cp -p "$OLD/.env" "$NEW/.env"
  echo ".env 복사"
else
  touch "$NEW/.env"
  echo "예전 .env 없음 (기본값 사용)"
fi
has() { grep -Eq "^[[:space:]]*$1=" "$NEW/.env"; }
# 예전 설치의 기본 포트·쿠키 이름 (compose 기본값에서 읽는다)
old_port="$(grep -Eo 'API_PORT:-[0-9]+' "$OLD/docker-compose.yml" 2>/dev/null | head -1 | cut -d- -f2 || true)"
old_cookie="$(grep -Eo 'APP_COOKIE_NAME:-[A-Za-z0-9_.-]+' "$OLD/docker-compose.yml" 2>/dev/null | head -1 | cut -d- -f2- || true)"
[ -n "$old_cookie" ] || old_cookie="gallery"   # 예전 FastAPI 판은 쿠키 이름 설정이 없고 gallery 였다
{
  echo ""
  echo "# --- import-from.sh ($stamp): 예전 설치($OLD)와 같게 맞춤"
  if ! has API_PORT && [ -n "$old_port" ]; then echo "API_PORT=$old_port"; fi
  if ! has APP_COOKIE_NAME; then echo "APP_COOKIE_NAME=$old_cookie"; fi
} >> "$NEW/.env"
# 주기 폴더 훑기 설정은 막는다
sed -i 's/^\([[:space:]]*INDEX_INCREMENTAL_INTERVAL_MINUTES=\)/# (0.50.1 부터 쓰지 않음) \1/; s/^\([[:space:]]*INDEX_FULL_RECONCILIATION_INTERVAL_HOURS=\)/# (0.50.1 부터 쓰지 않음) \1/' "$NEW/.env"
# 예전 이미지 태그 지정은 새 compose 가 읽지 않는다 (PHOTOS_RS_TAG 만 읽음)

# 2) secrets
if [ -d "$OLD/secrets" ]; then
  mkdir -p "$NEW/secrets"
  for f in session_secret postgres_password; do
    if [ -f "$OLD/secrets/$f" ]; then
      [ -f "$NEW/secrets/$f" ] && cp -p "$NEW/secrets/$f" "$NEW/secrets/$f.bak-$stamp"
      cp -p "$OLD/secrets/$f" "$NEW/secrets/$f"
      echo "secrets/$f 복사"
    fi
  done
  chmod 700 "$NEW/secrets" || true
fi

# 3) 데이터 (비어 있을 때만)
empty() { [ ! -d "$1" ] || [ -z "$(ls -A "$1" 2>/dev/null)" ]; }
for d in pgdata derivatives geo; do
  if [ -d "$OLD/$d" ] && empty "$NEW/$d"; then
    echo "$d 복사 중… (크면 오래 걸립니다)"
    mkdir -p "$NEW/$d"
    cp -a "$OLD/$d/." "$NEW/$d/"
  elif [ -d "$OLD/$d" ]; then
    echo "$d: 이 폴더에 이미 있어 건너뜀"
  fi
done

echo ""
echo "끝. 이제: sudo docker compose up -d --build --remove-orphans"
echo "접속 포트: $(grep -E '^API_PORT=' "$NEW/.env" | tail -1 || echo '기본 8091')  쿠키 이름: $(grep -E '^APP_COOKIE_NAME=' "$NEW/.env" | tail -1)"

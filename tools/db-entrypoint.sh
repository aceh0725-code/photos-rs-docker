#!/bin/sh
# db 컨테이너 시작 전에 실행된다. DB 비밀번호를 배포 파일에 적어 두지 않고, NAS 마다 무작위 값을 만들어 파일로 둔다.
#  - ./secrets/postgres_password 가 없으면 새로 만든다.
#  - 이미 데이터(pgdata)가 있는 예전 설치라면, 임시로 DB 를 (네트워크 없이) 띄워 비밀번호를 새 값으로 바꾼 뒤 정상 시작한다.
#  - 파일이 이미 있으면 그 값을 쓴다 (DB 에 저장된 값과 같아야 한다).
set -eu
F=/app-secrets/postgres_password
PGDATA="${PGDATA:-/var/lib/postgresql/data}"
as_pg() { if command -v gosu >/dev/null 2>&1; then gosu postgres "$@"; else su-exec postgres "$@"; fi; }

# DB 에 저장된 photos 계정 비밀번호를 파일 값으로 맞춘다 (네트워크 없이 잠깐 띄워서).
# 다른 설치에서 pgdata 를 옮겨 오면 DB 안의 비밀번호와 secrets/postgres_password 가 달라 로그인이 막히므로, 시작할 때마다 맞춘다.
set_db_password() {
  as_pg pg_ctl -D "$PGDATA" -o "-c listen_addresses='' -c unix_socket_directories=/tmp" -w -t 600 start >/dev/null || return 1
  if ! printf "ALTER USER photos PASSWORD :'pw';\n" | as_pg psql -h /tmp -X -q -v ON_ERROR_STOP=1 -v pw="$1" -U photos -d postgres >/dev/null; then
    as_pg pg_ctl -D "$PGDATA" -m fast -w stop >/dev/null || true
    return 1
  fi
  as_pg pg_ctl -D "$PGDATA" -m fast -w stop >/dev/null
}

# F.new: 비밀번호를 바꾸는 도중 끊겼을 때 이어서 하기 위한 임시 파일 (바꾸기는 여러 번 해도 같은 결과다)
if [ ! -s "$F" ] || [ -s "$F.new" ]; then
  mkdir -p "$(dirname "$F")"
  umask 077   # 파일은 0600 으로 만들고, 아래에서 api 그룹이 읽을 수 있게 0640 으로 바꾼다. 폴더(./secrets)는 NAS 관리자 계정만 접근하게 두는 것을 권장한다.
  if [ ! -s "$F.new" ]; then
    pw="$(head -c 96 /dev/urandom | base64 | tr -dc 'A-Za-z0-9' | head -c 32)"
    [ "${#pw}" -ge 24 ] || { echo "db-entrypoint: could not generate a password" >&2; exit 1; }
    printf '%s' "$pw" > "$F.new"
  fi
  if [ -s "$PGDATA/PG_VERSION" ]; then
    echo "db-entrypoint: existing database found; changing its password to the new random value"
    if ! set_db_password "$(cat "$F.new")"; then
      rm -f "$F.new"
      echo "db-entrypoint: could not change the password; leaving the database as it was" >&2
      exit 1
    fi
  fi
  mv "$F.new" "$F"
elif [ -s "$PGDATA/PG_VERSION" ]; then
  # 파일과 DB 가 이미 있다: 옮겨 온 pgdata 일 수 있으니 DB 쪽 비밀번호를 파일 값으로 맞춘다 (같으면 바뀌는 것이 없다).
  if set_db_password "$(cat "$F")"; then
    echo "db-entrypoint: database password matches secrets/postgres_password"
  else
    echo "db-entrypoint: could not sync the database password; api/worker may fail to log in (see INSTALL.txt)" >&2
  fi
fi

# 다른 로컬 사용자가 읽지 못하게 0640 + 그룹 SECRET_FILE_GID(api 의 gid). 그룹을 바꿀 수 없으면 api 가 읽도록 0644.
# (이전 설치에서 0644 로 만든 파일도 시작할 때마다 다시 조인다)
if [ -n "${SECRET_FILE_GID:-}" ] && chgrp "$SECRET_FILE_GID" "$F" 2>/dev/null; then chmod 640 "$F"; else chmod 644 "$F"; fi

POSTGRES_PASSWORD="$(cat "$F")"
export POSTGRES_PASSWORD
exec docker-entrypoint.sh "$@"

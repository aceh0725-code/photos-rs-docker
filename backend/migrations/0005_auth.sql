-- 앱 사용자와 세션. 비밀번호는 어디에도 저장하지 않는다.
CREATE TABLE users (
    id            bigserial PRIMARY KEY,
    dsm_account   text NOT NULL UNIQUE,         -- 소문자로 정규화한 DSM 계정
    is_admin      boolean NOT NULL DEFAULT false,  -- 마지막 로그인 시점의 DSM 판정
    created_at    timestamptz NOT NULL DEFAULT now(),
    last_login_at timestamptz
);

-- 브라우저에는 무작위 토큰만 준다. DB에는 그 해시와, 암호화한 DSM 자격(sid/SynoToken)만 둔다.
CREATE TABLE sessions (
    token_hash      bytea PRIMARY KEY,           -- sha256(token)
    user_id         bigint NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    dsm_credentials bytea NOT NULL,              -- 암호화됨 (app/sessions.py Vault)
    created_at      timestamptz NOT NULL DEFAULT now(),
    last_seen_at    timestamptz NOT NULL DEFAULT now(),
    expires_at      timestamptz NOT NULL,        -- 절대 만료
    revoked_at      timestamptz
);
CREATE INDEX sessions_user_idx ON sessions (user_id);

-- 폴더 단위 DSM 권한 판정 캐시. TTL이 곧 권한 철회가 반영되는 최대 지연이다.
CREATE TABLE user_folder_access (
    user_id    bigint NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    folder_id  bigint NOT NULL REFERENCES folders (id) ON DELETE CASCADE,
    allowed    boolean NOT NULL,
    checked_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (user_id, folder_id)
);

-- 로그인 실패 기록 (시도 제한). bucket 은 'ai:<계정>|<ip>' 또는 'ip:<ip>'.
CREATE TABLE login_failures (
    id     bigserial PRIMARY KEY,
    bucket text NOT NULL,
    at     timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX login_failures_bucket_idx ON login_failures (bucket, at);
CREATE INDEX login_failures_at_idx ON login_failures (at);

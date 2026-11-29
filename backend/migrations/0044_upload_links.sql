-- 업로드 요청 링크 (0.62.4): 로그인 없는 외부인이 `/u/<토큰>` 으로 지정한 앨범에 사진·동영상을 올리게 한다.
-- 토큰은 해시(sha256)만 저장한다. 폐기(revoked_at)와 만료(expires_at)는 다음 요청부터 바로 막는다. 폐기해도 이미 올라온 파일은 지우지 않는다.
CREATE TABLE IF NOT EXISTS upload_links (
    id              bigserial PRIMARY KEY,
    token_hash      text NOT NULL UNIQUE,
    token_hint      text NOT NULL DEFAULT '',            -- 관리 화면에서 링크를 구분하는 앞 4글자 (주소 복원 불가)
    owner_id        bigint NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    album_id        bigint NOT NULL REFERENCES albums (id) ON DELETE CASCADE,
    title           text NOT NULL DEFAULT '' CHECK (char_length(title) <= 80),
    expires_at      timestamptz NOT NULL,
    revoked_at      timestamptz,
    pw_hash         text,
    max_file_bytes  bigint NOT NULL CHECK (max_file_bytes > 0),
    max_total_bytes bigint NOT NULL CHECK (max_total_bytes > 0),
    max_files       integer CHECK (max_files IS NULL OR max_files > 0),
    created_at      timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX IF NOT EXISTS upload_links_owner ON upload_links (owner_id, created_at DESC);
CREATE INDEX IF NOT EXISTS upload_links_album ON upload_links (album_id);

-- 링크별 업로드 이력: 업로더가 아닌 링크 기준으로만 집계한다 (업로더 신원은 저장하지 않는다).
CREATE TABLE IF NOT EXISTS upload_link_files (
    id         bigserial PRIMARY KEY,
    link_id    bigint NOT NULL REFERENCES upload_links (id) ON DELETE CASCADE,
    name       text NOT NULL,
    size       bigint NOT NULL,
    sha256     text,
    status     text NOT NULL CHECK (status IN ('ok', 'fail')),
    reason     text,
    created_at timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX IF NOT EXISTS upload_link_files_link ON upload_link_files (link_id, created_at DESC);

-- 링크 공유: 로그인 없이 토큰 주소만으로 읽기 전용으로 보는 공유. 사진 몇 장(asset_ids) 또는 앨범 하나(album_id)를 가리킨다.
-- 폐기(revoked_at)와 만료(expires_at)는 다음 요청부터 바로 막는다. 원본 파일은 건드리지 않는다.
CREATE TABLE IF NOT EXISTS share_links (
    id             bigserial PRIMARY KEY,
    token          text NOT NULL UNIQUE CHECK (token ~ '^[0-9A-Za-z]{6,16}$'),
    owner_id       bigint NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    kind           text NOT NULL CHECK (kind IN ('assets', 'album')),
    album_id       bigint REFERENCES albums (id) ON DELETE CASCADE,
    asset_ids      uuid[],
    title          text NOT NULL DEFAULT '' CHECK (char_length(title) <= 80),
    allow_download boolean NOT NULL DEFAULT true,
    expires_at     timestamptz,
    revoked_at     timestamptz,
    views          integer NOT NULL DEFAULT 0,
    last_viewed_at timestamptz,
    created_at     timestamptz NOT NULL DEFAULT now(),
    CHECK ((kind = 'album' AND album_id IS NOT NULL AND asset_ids IS NULL) OR (kind = 'assets' AND album_id IS NULL AND asset_ids IS NOT NULL))
);
CREATE INDEX IF NOT EXISTS share_links_owner ON share_links (owner_id, created_at DESC);
CREATE INDEX IF NOT EXISTS share_links_album ON share_links (album_id) WHERE album_id IS NOT NULL;

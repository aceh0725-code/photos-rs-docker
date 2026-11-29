-- 태그: 사용자별 사진 꼬리표. 사진을 볼 수 있는지는 매번 기존 폴더 권한으로 확인한다 (즐겨찾기와 같다). 원본 파일은 건드리지 않는다.
CREATE TABLE IF NOT EXISTS tags (
    id         bigserial PRIMARY KEY,
    user_id    bigint NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    name       text NOT NULL CHECK (char_length(name) BETWEEN 1 AND 30),
    created_at timestamptz NOT NULL DEFAULT now()
);
CREATE UNIQUE INDEX IF NOT EXISTS tags_user_name ON tags (user_id, lower(name));
CREATE TABLE IF NOT EXISTS asset_tags (
    tag_id     bigint NOT NULL REFERENCES tags (id) ON DELETE CASCADE,
    asset_id   uuid   NOT NULL REFERENCES assets (id) ON DELETE CASCADE,
    created_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (tag_id, asset_id)
);
CREATE INDEX IF NOT EXISTS asset_tags_asset ON asset_tags (asset_id);

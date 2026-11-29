-- 즐겨찾기: 사용자별 사진 표시. 사진을 볼 수 있는지는 매번 기존 폴더 권한으로 확인한다 (권한이 없어지면 목록에서 사라질 뿐 표시는 남는다).
CREATE TABLE IF NOT EXISTS favorites (
    user_id    bigint NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    asset_id   uuid    NOT NULL REFERENCES assets (id) ON DELETE CASCADE,
    created_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (user_id, asset_id)
);
CREATE INDEX IF NOT EXISTS favorites_user_time ON favorites (user_id, created_at DESC);

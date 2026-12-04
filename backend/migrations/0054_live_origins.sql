-- 0.85.3: 라이브 포토로 바꾼 사진의 "원본 이름·크기 → 바꾼 사진 크기·촬영 시각". 기기 공간 확보(/api/folders/match)가 쓴다.
-- 경로는 적지 않는다: 서버에서 옮기거나 이름을 바꿔도 크기·촬영 시각으로 찾는다.
CREATE TABLE IF NOT EXISTS live_origins (
    id           bigserial PRIMARY KEY,
    orig_name    text NOT NULL,
    orig_size    int8 NOT NULL,
    conv_size    int8 NOT NULL,
    capture_time timestamptz,
    created_at   timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX IF NOT EXISTS live_origins_orig_idx ON live_origins (orig_name, orig_size);

-- 기기가 서버 대신 썸네일을 만드는 기능(기본 꺼짐)의 임대 기록.
-- 임대 하나 = 사진 하나에 대해 이 기기가 만들기로 한 파생(thumb 160/480)들. 파생 행(derivatives)은 임대 동안 processing 으로 묶여
-- 서버 워커가 같은 것을 만들지 않는다. 임대가 끝나거나 만료되면 만들지 못한 파생은 queued 로 돌아가 서버가 만든다.
-- 새 컬럼·인덱스는 이 표에만 있다 (기존 표는 건드리지 않는다).
CREATE TABLE IF NOT EXISTS client_thumb_leases (
    id           uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    asset_id     uuid        NOT NULL REFERENCES assets(id) ON DELETE CASCADE,
    user_id      bigint      NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    device_id    text        NOT NULL,                 -- 기기가 정한 무작위 이름 (식별 정보 아님, 통계용)
    cache_keys   text[]      NOT NULL,                 -- 이 임대가 만들기로 한 derivatives.cache_key
    done_keys    text[]      NOT NULL DEFAULT '{}',    -- 이미 받아 저장한 것
    file_size    bigint      NOT NULL,                 -- 임대 당시 원본 표식 (바뀌면 결과를 받지 않는다)
    mtime_ns     bigint      NOT NULL,
    state        text        NOT NULL DEFAULT 'leased'
                 CHECK (state IN ('leased', 'done', 'released', 'expired', 'failed')),
    reason       text,
    extensions   smallint    NOT NULL DEFAULT 0,
    rejects      smallint    NOT NULL DEFAULT 0,       -- 검증에서 거절한 횟수
    result_bytes bigint      NOT NULL DEFAULT 0,
    expires_at   timestamptz NOT NULL,
    created_at   timestamptz NOT NULL DEFAULT now(),
    finished_at  timestamptz
);
CREATE INDEX IF NOT EXISTS client_thumb_leases_open_idx  ON client_thumb_leases (expires_at) WHERE state = 'leased';
CREATE INDEX IF NOT EXISTS client_thumb_leases_user_idx  ON client_thumb_leases (user_id, created_at DESC);
CREATE INDEX IF NOT EXISTS client_thumb_leases_asset_idx ON client_thumb_leases (asset_id, state, finished_at);

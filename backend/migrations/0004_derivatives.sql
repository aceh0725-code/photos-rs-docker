-- 파생 이미지는 내용 기준(cache_key)으로 저장한다. 사용자 ID를 포함하지 않으며,
-- 같은 파일(하드링크 등)은 여러 자산이 하나의 파생 이미지를 공유한다.
-- 자산 -> 파생 이미지는 자산 행에서 cache_key를 계산해서 찾는다 (app/derivatives.py).
CREATE TABLE derivatives (
    id                bigserial PRIMARY KEY,
    cache_key         text    NOT NULL UNIQUE,
    derivative_type   text    NOT NULL CHECK (derivative_type IN ('thumb', 'preview', 'poster')),
    target_width      integer NOT NULL,     -- 긴 변 기준 박스. 비율은 유지하고 확대하지 않는다
    target_height     integer NOT NULL,
    transform_version integer NOT NULL,
    storage_path      text    NOT NULL,     -- DERIVATIVE_ROOT 기준 상대 경로
    status            text    NOT NULL DEFAULT 'queued'
                      CHECK (status IN ('queued', 'processing', 'ready', 'failed')),
    file_size         bigint,
    error_code        text,
    created_at        timestamptz NOT NULL DEFAULT now(),
    updated_at        timestamptz NOT NULL DEFAULT now(),  -- processing 의 claim 시각이기도 하다
    last_accessed_at  timestamptz
);
CREATE INDEX derivatives_status_idx ON derivatives (status, updated_at);
CREATE INDEX derivatives_accessed_idx ON derivatives (last_accessed_at) WHERE status = 'ready';

-- 발견 > 기록 (0.35.0): 기록을 미리 계산해 두는 표. 화면은 언제나 이 표의 값을 읽는다 (읽을 때 사진 표를 훑지 않는다).
-- 계산은 사용자(권한)·보기 범위(전체/개인/공유)마다 따로 한다. 사진이 바뀌면 worker 가 아래 stale 만 켜고, api 가 뒤에서 다시 계산한다.
--  - 사진이 늘 때: 새 사진이 기록 경계값(bounds)을 넘을 때만 stale (넘지 못하면 아무것도 하지 않는다)
--  - 사진이 사라질 때: 사라진 사진이 기록을 만든 사진(leader_ids)일 때만 stale (순위에 없던 사진은 기록에 영향이 없다)
--  - 안전망: 하루가 지난 값은 다시 계산한다
CREATE TABLE IF NOT EXISTS discover_cache (
    user_id     bigint      NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    scope       text        NOT NULL,                       -- all | personal | shared
    version     smallint    NOT NULL,                       -- 기록 목록·계산 규칙 버전 (달라지면 다시 계산)
    payload     jsonb       NOT NULL,
    leader_ids  uuid[]      NOT NULL DEFAULT '{}',          -- 기록 카드를 만든 사진들
    bounds      jsonb       NOT NULL DEFAULT '{}'::jsonb,   -- 기록별 현재 경계값
    stale       boolean     NOT NULL DEFAULT false,
    computed_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (user_id, scope)
);
CREATE INDEX IF NOT EXISTS discover_cache_stale_idx ON discover_cache (computed_at) WHERE stale;
CREATE INDEX IF NOT EXISTS discover_cache_leaders_idx ON discover_cache USING gin (leader_ids);

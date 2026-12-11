-- 0.88.19: 휴대폰 모델 코드 → 판매 이름 표 (Google Play 지원 기기 목록을 줄인 것, "모델\t이름" 줄들). 한 줄만 둔다.
-- api 가 쓸 때 7일보다 오래됐으면 다시 받는다 (src/devnames.rs). 지워도 다시 받는다.
CREATE TABLE IF NOT EXISTS device_names (
    id         int PRIMARY KEY CHECK (id = 1),
    fetched_at timestamptz NOT NULL,
    data       text NOT NULL
);

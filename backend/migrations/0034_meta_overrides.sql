-- 보정 메타데이터: 원본 파일은 건드리지 않고, 앱의 DB(EXIF 캐시)에만 위치·시각 보정값을 둔다.
-- 제안(suggested)은 화면에 "보정 제안"으로만 보인다. 사용자가 반영(applied)을 눌러야 asset_metadata / assets 에 들어간다.
-- 반영하기 전의 값은 orig_* 에 남겨 두고 되돌릴 수 있다. 파일을 다시 읽어도(sync) 반영된 값은 유지된다.
CREATE TABLE IF NOT EXISTS meta_overrides (
    asset_id          uuid PRIMARY KEY REFERENCES assets (id) ON DELETE CASCADE,
    status            text NOT NULL DEFAULT 'suggested' CHECK (status IN ('suggested', 'applied', 'dismissed')),
    lat               double precision,
    lon               double precision,
    capture_time      timestamptz,
    capture_tz_min    integer,
    source            text NOT NULL DEFAULT 'nasphotos',
    reason            text,
    replaces_gps      boolean NOT NULL DEFAULT false,   -- 파일에 틀린 GPS 가 있어 바꾸자는 제안
    plan_ref          text,                             -- 가져온 계획 파일 이름(만든 시각)
    orig_lat          double precision,
    orig_lon          double precision,
    orig_alt_m        real,
    orig_alt_ref      smallint,
    orig_capture_time timestamptz,
    orig_effective_time timestamptz,
    orig_tz           text,
    orig_tz_min       integer,
    created_at        timestamptz NOT NULL DEFAULT now(),
    applied_at        timestamptz,
    applied_by        text,
    CHECK ((lat IS NULL) = (lon IS NULL))
);
CREATE INDEX IF NOT EXISTS meta_overrides_status_idx ON meta_overrides (status);

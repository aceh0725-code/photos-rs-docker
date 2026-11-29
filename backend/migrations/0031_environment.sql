-- 촬영 당시 날씨·고도 (환경 데이터). 원본 사진은 건드리지 않고, 외부 값은 worker 만 받아 이 표들에 둔다.
-- 1) 사진 파일에 기록된 값(EXIF)은 asset_metadata 에, 외부에서 받은 값은 공통 표(env_weather_day, env_elevation)에 따로 둔다 (서로 덮어쓰지 않는다).
-- 2) 사진과 공통 값의 연결·상태는 asset_env 에 둔다 (GPS 가 없다는 이유로 외부 조회 오류를 남기지 않는다: 그런 사진은 행이 없다).

ALTER TABLE asset_metadata
    ADD COLUMN IF NOT EXISTS gps_altitude_m   real,      -- EXIF GPS 고도 (m, 해수면 아래면 음수). NULL = 기록 없음
    ADD COLUMN IF NOT EXISTS gps_altitude_ref smallint,  -- EXIF GPSAltitudeRef 원값 (0 해수면 위, 1 아래). NULL = 기록 없음
    ADD COLUMN IF NOT EXISTS capture_tz       text,      -- 촬영 시각의 시간대 근거: offset(EXIF OffsetTime) | assumed(없어서 기기 설정 시간대로 읽음) | utc(동영상) | NULL(모름)
    ADD COLUMN IF NOT EXISTS capture_tz_min   smallint,  -- capture_tz = offset 일 때의 UTC 와의 차이 (분)
    ADD COLUMN IF NOT EXISTS env_exif_v       smallint;  -- 위 네 칸을 추출한 버전. NULL = 아직 읽지 않음 (worker 가 한 번 채운다)

-- 날씨: 위치 칸(0.1°) × 현지 날짜 하나가 한 행. 시간별 값과 일별 값은 따로 둔다.
CREATE TABLE IF NOT EXISTS env_weather_day (
    id                 bigserial PRIMARY KEY,
    provider           text        NOT NULL,
    dataset            text        NOT NULL,   -- 요청한 모델 선택 (best_match 등). 공급자가 실제로 쓴 모델은 응답에 없으면 알 수 없다
    location_key       text        NOT NULL,   -- 위치 칸 (위도,경도 소수 1자리)
    date_key           date        NOT NULL,   -- 그 위치의 현지 날짜
    latitude           double precision NOT NULL,   -- 조회한 좌표 (칸 중심)
    longitude          double precision NOT NULL,
    timezone           text,                   -- 공급자가 알려 준 시간대 이름
    utc_offset_seconds integer,
    status             text        NOT NULL,   -- available | no_data
    hourly             jsonb       NOT NULL DEFAULT '{}'::jsonb,   -- {변수: [24개]} (없는 값은 null, 0 으로 바꾸지 않는다)
    daily              jsonb       NOT NULL DEFAULT '{}'::jsonb,
    schema_version     smallint    NOT NULL DEFAULT 1,
    fetched_at         timestamptz NOT NULL DEFAULT now(),
    UNIQUE (provider, dataset, location_key, date_key)
);

-- 지형 고도: 위치 칸(0.001°, 약 100 m) 하나가 한 행.
CREATE TABLE IF NOT EXISTS env_elevation (
    id             bigserial PRIMARY KEY,
    provider       text        NOT NULL,
    dataset        text        NOT NULL,
    location_key   text        NOT NULL,
    latitude       double precision NOT NULL,
    longitude      double precision NOT NULL,
    elevation_m    real,                        -- NULL = 값 없음 (고도 0 m 와 다르다)
    vertical_datum text,                        -- 공급자가 밝히지 않으면 NULL
    status         text        NOT NULL,        -- available | no_data
    schema_version smallint    NOT NULL DEFAULT 1,
    fetched_at     timestamptz NOT NULL DEFAULT now(),
    UNIQUE (provider, dataset, location_key)
);

-- 사진별 연결과 상태. GPS 와 촬영 시각이 있는 사진(고도는 GPS 만)마다 행이 하나다.
CREATE TABLE IF NOT EXISTS asset_env (
    asset_id         uuid PRIMARY KEY REFERENCES assets (id) ON DELETE CASCADE,
    weather_id       bigint REFERENCES env_weather_day (id) ON DELETE SET NULL,
    weather_status   text NOT NULL DEFAULT 'pending',  -- pending | linked | no_datetime | no_data | unsupported_date | error
    wx_tries         smallint NOT NULL DEFAULT 0,
    wx_next          timestamptz NOT NULL DEFAULT now(),
    tz_status        text,                              -- exif_offset | utc | assumed_wallclock (현지 시각을 어떻게 정했나)
    local_time       timestamp,                         -- 시간별 값을 고른 현지 시각 (시간대 없음)
    hour_idx         smallint,
    -- 연결한 시점의 시간별 값 (필터·통계용 사본. 공급자 값 그대로, 없으면 NULL)
    temperature_c    real,
    precipitation_mm real,
    weather_cat      text,                              -- clear | partly_cloudy | cloudy | fog | rain | showers | snow | thunderstorm | other | unknown
    elevation_id     bigint REFERENCES env_elevation (id) ON DELETE SET NULL,
    elevation_status text NOT NULL DEFAULT 'pending',   -- pending | linked | no_data | error
    el_tries         smallint NOT NULL DEFAULT 0,
    el_next          timestamptz NOT NULL DEFAULT now(),
    src_lat          double precision NOT NULL,         -- 연결을 만든 때의 위치·촬영 시각 (사진이 바뀌면 다시 받기 위해 비교한다)
    src_lon          double precision NOT NULL,
    src_time         timestamptz,
    prio             smallint NOT NULL DEFAULT 0,       -- 사용자가 열어 본 사진은 먼저
    linked_at        timestamptz,
    updated_at       timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX IF NOT EXISTS asset_env_wx_pending_idx ON asset_env (prio DESC, wx_next) WHERE weather_status IN ('pending', 'error', 'unsupported_date');
CREATE INDEX IF NOT EXISTS asset_env_el_pending_idx ON asset_env (prio DESC, el_next) WHERE elevation_status IN ('pending', 'error');
CREATE INDEX IF NOT EXISTS asset_env_cat_idx ON asset_env (weather_cat) WHERE weather_status = 'linked';
CREATE INDEX IF NOT EXISTS asset_env_temp_idx ON asset_env (temperature_c) WHERE temperature_c IS NOT NULL;
CREATE INDEX IF NOT EXISTS asset_metadata_exifenv_idx ON asset_metadata (asset_id) WHERE env_exif_v IS NULL AND gps_latitude IS NOT NULL;

-- 외부 조회 횟수 기록: 하루 상한과 캐시 적중률을 보기 위한 숫자만 둔다 (좌표·날짜는 남기지 않는다).
CREATE TABLE IF NOT EXISTS env_call_stat (
    day        date    NOT NULL,
    kind       text    NOT NULL,   -- weather | elevation
    calls      integer NOT NULL DEFAULT 0,   -- 공급자에게 보낸 요청 수
    errors     integer NOT NULL DEFAULT 0,
    rate_limited integer NOT NULL DEFAULT 0,
    cache_hits integer NOT NULL DEFAULT 0,   -- 이미 받아 둔 값으로 해결된 사진 수
    linked     integer NOT NULL DEFAULT 0,   -- 이 날 연결을 마친 사진 수
    PRIMARY KEY (day, kind)
);

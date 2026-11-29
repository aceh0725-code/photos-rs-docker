-- EXIF/동영상 메타데이터. GPS 등 민감 값은 권한 검사를 통과한 API에서만 노출한다.
CREATE TABLE asset_metadata (
    asset_id         uuid PRIMARY KEY REFERENCES assets (id) ON DELETE CASCADE,
    camera_make      text,
    camera_model     text,
    lens_model       text,
    iso              integer,
    aperture         real,              -- f-number
    shutter_speed    real,              -- 초
    focal_length     real,              -- mm
    gps_latitude     double precision,
    gps_longitude    double precision,
    duration_seconds real               -- 동영상
);

COMMENT ON COLUMN assets.width  IS '표시 기준 폭 (EXIF orientation 5~8 / 동영상 회전 반영 후)';
COMMENT ON COLUMN assets.height IS '표시 기준 높이 (EXIF orientation 5~8 / 동영상 회전 반영 후)';
COMMENT ON COLUMN assets.orientation IS '원본 EXIF orientation 값 (1~8). 파생 이미지는 회전을 적용해서 만든다.';
COMMENT ON COLUMN assets.status IS 'processing = 인덱싱됨, 파생 이미지(썸네일) 대기. 파생이 준비되면 active (타임라인 노출).';

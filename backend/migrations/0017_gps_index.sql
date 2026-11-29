-- 지도 탭: 위치가 있는 사진을 영역으로 빠르게 찾는다.
CREATE INDEX IF NOT EXISTS asset_metadata_gps_idx ON asset_metadata (gps_latitude, gps_longitude) WHERE gps_latitude IS NOT NULL;

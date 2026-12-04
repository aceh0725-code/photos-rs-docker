-- 0.85.3: /api/folders/match 가 이름이 달라도 크기·촬영 시각이 같은 사진을 찾는다.
CREATE INDEX IF NOT EXISTS assets_size_time_idx ON assets (file_size, capture_time);

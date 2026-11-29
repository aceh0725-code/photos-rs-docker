-- 타임라인이 "이 폴더의 가장 최근 사진 시각"을 빠르게 구해, 첫 화면에 필요한 폴더의 권한 확인을 먼저 하게 한다.
CREATE INDEX IF NOT EXISTS assets_folder_time_idx ON assets (folder_id, effective_time DESC) WHERE status IN ('active', 'processing');

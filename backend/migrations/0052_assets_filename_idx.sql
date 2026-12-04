-- 0.85.2: 기기 공간 확보에서 이름·크기가 똑같은 파일을 한꺼번에 찾는다 (/api/folders/match). 파일 이름 그대로 색인한다.
CREATE INDEX IF NOT EXISTS assets_filename_size_idx ON assets (filename, file_size);

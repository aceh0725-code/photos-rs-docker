-- 0.83.0: 자동 앨범 조건에 카메라(기기 이름)와 태그를 더한다.
-- 태그를 지우면 그 태그를 쓰던 조건도 함께 지운다. 칸만 비우면 조건이 폴더 전체로 넓어져 더 많은 사진이 공유된다.
ALTER TABLE album_scopes ADD COLUMN IF NOT EXISTS camera text;
ALTER TABLE album_scopes ADD COLUMN IF NOT EXISTS tag_id bigint REFERENCES tags (id) ON DELETE CASCADE;

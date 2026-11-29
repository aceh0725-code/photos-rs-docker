-- 지도 셀의 대표 사진이 같은 이름의 새 파일로 바뀌어도 앱이 썸네일을 다시 받도록, 대표 사진의 내용 표식(크기+수정시각 해시)을 함께 둔다.
ALTER TABLE geo_cells ADD COLUMN IF NOT EXISTS cover_v text;
DELETE FROM geo_meta WHERE k = 'sig';

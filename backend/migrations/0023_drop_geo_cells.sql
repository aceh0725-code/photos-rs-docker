-- 0.9.0 지도 재설계: 폴더×단계별 위치 셀 표(geo_cells)는 쓰지 않는다.
-- (사진 수만큼 행이 늘어 수십 MB 가 되고, 사진이 바뀔 때마다 통째로 다시 만들었다.)
-- 지도 밀도는 사용자별 기본 격자를 api 메모리에 한 번 집계해 쓰고, 확대한 화면은 좌표 인덱스로 범위만 읽는다 (app/api/map.py).
DROP TABLE IF EXISTS geo_cells;
DROP TABLE IF EXISTS geo_meta;

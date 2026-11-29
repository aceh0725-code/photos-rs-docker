-- 타임라인은 색인이 끝난 사진(active, processing)을 모두 보여준다 (미리보기는 화면에 보이는 것부터 만든다).
-- 정렬 순서대로 읽을 수 있는 부분 인덱스로 바꾼다.
DROP INDEX IF EXISTS assets_timeline_idx;
CREATE INDEX assets_timeline_idx ON assets (effective_time DESC, id DESC) WHERE status IN ('active', 'processing');

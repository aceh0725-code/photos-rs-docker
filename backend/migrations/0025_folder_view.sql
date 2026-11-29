-- 폴더 보기: 하위 폴더 목록과 하위 전체 집계가 parent_id 로 내려가므로 색인을 둔다.
CREATE INDEX IF NOT EXISTS folders_parent_idx ON folders (parent_id) WHERE missing_at IS NULL;

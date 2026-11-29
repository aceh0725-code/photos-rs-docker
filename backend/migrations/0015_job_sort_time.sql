-- 배경 썸네일 생성을 "촬영 시각이 최근인 사진부터" 하기 위한 정렬 키. (지금까지는 같은 우선순위 안에서 순서가 임의였다)
ALTER TABLE jobs ADD COLUMN sort_time timestamptz;
UPDATE jobs j SET sort_time = a.effective_time
FROM assets a WHERE j.status = 'queued' AND j.job_type = 'derive' AND j.dedupe_key = 'derive:' || a.id::text;
CREATE INDEX jobs_bg_idx ON jobs (priority DESC, sort_time DESC NULLS LAST, id) WHERE status = 'queued';

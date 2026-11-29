-- 그리드 미리보기를 '불투명 유리' 질감 이미지(32px, 미리 흐리고 흰 막 입힘)로 다시 만든다.
-- 예전 것(24px, 살짝만 흐림)은 늘려 보이면 모자이크처럼 보였다. 새로 만들 때까지는 칸이 회색으로 보인다.
UPDATE assets SET placeholder = NULL WHERE placeholder IS NOT NULL;

INSERT INTO jobs (job_type, dedupe_key, payload, priority)
SELECT 'placeholder', 'placeholder:' || id, jsonb_build_object('asset_id', id::text), -11
FROM assets WHERE status IN ('active', 'processing')
ON CONFLICT (dedupe_key) DO UPDATE SET
    status = CASE WHEN jobs.status = 'running' THEN 'running' ELSE 'queued' END,
    attempt_count = 0, next_attempt_at = now(), finished_at = NULL, error_code = NULL, error_summary = NULL,
    priority = GREATEST(jobs.priority, EXCLUDED.priority);

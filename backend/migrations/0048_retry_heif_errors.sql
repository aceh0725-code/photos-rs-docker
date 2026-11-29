-- libheif 를 올린 배포용: 예전 libheif 가 못 읽어 'error' 가 된 HEIC/AVIF 사진(아이폰 심도 정보 사진 등)을 한 번만 다시 읽는다.
-- 'error' 는 "바뀌지 않은 파일"로 쳐서 건너뛰므로 mtime_ns 를 0 으로 돌려 다시 읽게 한다. 정말 못 읽는 파일은 다시 'error' 로 끝난다.
INSERT INTO jobs (job_type, dedupe_key, payload, priority)
SELECT 'sync_path', 'sync_path:' || source_key || ':' || relative_path,
       jsonb_build_object('source_key', source_key, 'relative_path', relative_path), -10
FROM assets WHERE status = 'error' AND lower(relative_path) ~ '\.(heic|heif|hif|avif)$'
ON CONFLICT (dedupe_key) DO UPDATE SET
    status = 'queued', attempt_count = 0, next_attempt_at = now(), requeue = false,
    lease_until = NULL, finished_at = NULL, error_code = NULL, error_summary = NULL;

UPDATE assets SET mtime_ns = 0 WHERE status = 'error' AND lower(relative_path) ~ '\.(heic|heif|hif|avif)$';

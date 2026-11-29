-- 2026-10-19 수정 배포용: 사진 메타데이터(EXIF) 문자열 안의 NUL 문자 때문에 DataError 로 실패한 색인/미리보기 작업을
-- 한 번 다시 실행한다. 이 사진들은 폴더 mtime 이 이미 기록되어 30분 보정으로는 다시 잡히지 않는다.
-- 정말 고칠 수 없는 파일은 다시 실패로 끝나며, 이제는 error_code/error_summary 에 이유가 남는다.
UPDATE jobs SET
    status = 'queued', attempt_count = 0, next_attempt_at = now(), requeue = false,
    lease_until = NULL, finished_at = NULL, error_code = NULL, error_summary = NULL
WHERE status = 'failed' AND job_type IN ('sync_path', 'derive');

-- 그리드용 흐린 미리보기 (24px JPEG, 수백 바이트). app/worker/placeholder.py 가 만든다.
ALTER TABLE assets ADD COLUMN placeholder bytea;

-- 이미 색인된 사진도 만든다 (썸네일이 있으면 그 파일에서, 없으면 원본에서 빠르게). 우선순위: 색인(-10) 다음, 배경 썸네일(-12~-15) 앞.
INSERT INTO jobs (job_type, dedupe_key, payload, priority)
SELECT 'placeholder', 'placeholder:' || id, jsonb_build_object('asset_id', id::text), -11
FROM assets WHERE status IN ('active', 'processing')
ON CONFLICT (dedupe_key) DO NOTHING;

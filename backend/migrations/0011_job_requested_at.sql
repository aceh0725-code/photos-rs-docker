-- 화면에서 요청한 미리보기 작업(우선순위 10 이상)은 "가장 최근에 요청된 것부터" 처리한다.
-- 예전에는 먼저 요청된 순서(FIFO)라서, 스크롤해서 이미 지나간 사진들이 지금 화면에 보이는 사진보다 먼저 처리되었다.
-- 같은 작업이 다시 요청되면(화면이 재시도할 때마다) requested_at 이 갱신되므로 지금 보이는 사진이 항상 앞에 선다.
ALTER TABLE jobs ADD COLUMN requested_at timestamptz NOT NULL DEFAULT now();
CREATE INDEX jobs_interactive_idx ON jobs (requested_at DESC) WHERE status = 'queued' AND priority >= 10;

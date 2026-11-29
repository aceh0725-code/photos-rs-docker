-- fencing token: claim할 때마다 증가한다. defer처럼 attempt_count를 되돌리는 경로가 있어도
-- 이전 워커의 늦은 완료/실패 보고가 새 claim을 덮어쓰지 못하게 한다.
ALTER TABLE jobs ADD COLUMN claim_seq bigint NOT NULL DEFAULT 0;

-- 링크 공유 비밀번호 (선택). scrypt 해시만 저장한다.
ALTER TABLE share_links ADD COLUMN IF NOT EXISTS pw_hash text;

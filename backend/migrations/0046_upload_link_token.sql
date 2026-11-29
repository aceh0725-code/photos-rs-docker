-- 업로드 요청 링크 주소를 나중에도 복사·공유할 수 있게 토큰을 함께 보관한다 (이전에 만든 링크는 비어 있다).
ALTER TABLE upload_links ADD COLUMN IF NOT EXISTS token text;

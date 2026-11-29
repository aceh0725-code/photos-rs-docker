-- 업로드 요청 링크 (0.62.5): 올릴 폴더 지정, 앨범은 선택, 속도 상한.
ALTER TABLE upload_links ALTER COLUMN album_id DROP NOT NULL;
ALTER TABLE upload_links ADD COLUMN IF NOT EXISTS folder_id bigint REFERENCES folders (id) ON DELETE CASCADE;
ALTER TABLE upload_links ADD COLUMN IF NOT EXISTS max_rate_kbps integer CHECK (max_rate_kbps IS NULL OR max_rate_kbps > 0);
CREATE INDEX IF NOT EXISTS upload_links_folder ON upload_links (folder_id) WHERE folder_id IS NOT NULL;

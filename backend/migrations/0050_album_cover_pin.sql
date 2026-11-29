-- 0.83.0: 앨범 대표 사진(주인·편집자가 고름)과 목록 위 고정(계정마다)
ALTER TABLE albums ADD COLUMN IF NOT EXISTS cover_asset_id uuid REFERENCES assets (id) ON DELETE SET NULL;
ALTER TABLE album_members ADD COLUMN IF NOT EXISTS pinned boolean NOT NULL DEFAULT false;

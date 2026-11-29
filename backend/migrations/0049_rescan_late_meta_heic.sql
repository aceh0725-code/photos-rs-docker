-- 정보(meta) 상자가 파일 끝에 있는 HEIC(앱이 만든 라이브 포토 등)는 2MB 보다 크면 짝 식별자를 못 읽었다.
-- 짝 없는 동영상이 같은 폴더에 있는 그런 사진만 다시 분석한다 (motion_scan 이 그 파일만 읽는다).
UPDATE assets i SET motion_version = NULL
WHERE i.media_type = 'image' AND lower(i.relative_path) ~ '\.(heic|heif|hif)$' AND i.file_size > 2097152
  AND i.motion_cid IS NULL AND i.motion_source IS NULL
  AND EXISTS (SELECT 1 FROM assets v WHERE v.source_key = i.source_key AND v.folder_id = i.folder_id
              AND v.media_type = 'video' AND v.motion_cid IS NOT NULL
              AND NOT EXISTS (SELECT 1 FROM assets x WHERE x.motion_asset_id = v.id));

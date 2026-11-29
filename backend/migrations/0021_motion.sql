-- 라이브 포토(별도 MOV) / 모션 포토(사진 파일 안의 동영상) 분석 결과. 원본 파일은 읽기만 하고, 결과는 DB 에만 둔다.
-- motion_version 이 NULL 이면 아직 분석하지 않은 것 (워커가 차례로 분석한다). 파일이 바뀌면 다시 분석한다.
ALTER TABLE assets
    ADD COLUMN IF NOT EXISTS motion_version    smallint,
    ADD COLUMN IF NOT EXISTS motion_status     text,      -- supported | unsupported | error | NULL(모션 없음)
    ADD COLUMN IF NOT EXISTS motion_source     text,      -- sidecar_file | embedded_range
    ADD COLUMN IF NOT EXISTS motion_offset     bigint,    -- 내장 동영상 시작 바이트 (사진 파일 기준)
    ADD COLUMN IF NOT EXISTS motion_length     bigint,
    ADD COLUMN IF NOT EXISTS motion_mime       text,
    ADD COLUMN IF NOT EXISTS motion_cid        text,      -- 실제로 읽은 Live Photo Content Identifier
    ADD COLUMN IF NOT EXISTS motion_pairing    text,      -- high | medium | low | none
    ADD COLUMN IF NOT EXISTS motion_still_us   bigint,    -- 대표 프레임 시각 (마이크로초), 읽을 수 있을 때만
    ADD COLUMN IF NOT EXISTS motion_error      text,      -- 오류 코드 (경로·개인정보 없음)
    ADD COLUMN IF NOT EXISTS motion_asset_id   uuid REFERENCES assets(id) ON DELETE SET NULL,  -- 라이브 포토의 짝 MOV
    ADD COLUMN IF NOT EXISTS motion_hidden     boolean NOT NULL DEFAULT false;               -- 짝이 확정된 MOV 는 목록에서 숨긴다
CREATE INDEX IF NOT EXISTS assets_motion_todo_idx ON assets (id) WHERE motion_version IS NULL;
CREATE INDEX IF NOT EXISTS assets_motion_cid_idx ON assets (source_key, motion_cid) WHERE motion_cid IS NOT NULL;
CREATE INDEX IF NOT EXISTS assets_motion_pair_idx ON assets (motion_asset_id) WHERE motion_asset_id IS NOT NULL;

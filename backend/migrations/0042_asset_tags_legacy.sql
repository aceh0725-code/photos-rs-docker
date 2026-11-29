-- 0.57.2: 옛 앱에서 옮겨 온 DB 에는 asset_tags 가 다른 모양(tag 칸, tag_id 없음)으로 이미 있어서 0036 의 CREATE TABLE IF NOT EXISTS 가 건너뛰어졌다.
-- 그래서 사진 정보의 태그 읽기와 태그 기능이 매번 "column at.tag_id does not exist" 로 실패했다.
-- 옛 표는 지우지 않고 asset_tags_legacy 로 이름만 바꾸고, 새 모양의 표를 만든다. 옛 tag 칸이 숫자(tags.id)이면 그 연결은 옮긴다.
DO $$
DECLARE
    tag_type text;
BEGIN
    IF EXISTS (SELECT 1 FROM information_schema.columns WHERE table_schema = current_schema() AND table_name = 'asset_tags' AND column_name = 'tag')
       AND NOT EXISTS (SELECT 1 FROM information_schema.columns WHERE table_schema = current_schema() AND table_name = 'asset_tags' AND column_name = 'tag_id') THEN
        SELECT data_type INTO tag_type FROM information_schema.columns
         WHERE table_schema = current_schema() AND table_name = 'asset_tags' AND column_name = 'tag';
        IF to_regclass('asset_tags_legacy') IS NULL THEN
            ALTER TABLE asset_tags RENAME TO asset_tags_legacy;
        ELSE
            ALTER TABLE asset_tags RENAME TO asset_tags_legacy2;
        END IF;
        -- 옛 표의 색인 이름이 새 색인 이름과 겹치지 않게
        IF to_regclass('asset_tags_asset') IS NOT NULL THEN
            ALTER INDEX asset_tags_asset RENAME TO asset_tags_legacy_asset;
        END IF;
        IF to_regclass('asset_tags_pkey') IS NOT NULL THEN
            ALTER INDEX asset_tags_pkey RENAME TO asset_tags_legacy_pkey;
        END IF;
        CREATE TABLE asset_tags (
            tag_id     bigint NOT NULL REFERENCES tags (id) ON DELETE CASCADE,
            asset_id   uuid   NOT NULL REFERENCES assets (id) ON DELETE CASCADE,
            created_at timestamptz NOT NULL DEFAULT now(),
            PRIMARY KEY (tag_id, asset_id)
        );
        CREATE INDEX asset_tags_asset ON asset_tags (asset_id);
        IF tag_type IN ('bigint', 'integer', 'smallint')
           AND EXISTS (SELECT 1 FROM information_schema.columns WHERE table_schema = current_schema() AND table_name = 'tags' AND column_name = 'user_id') THEN
            EXECUTE 'INSERT INTO asset_tags (tag_id, asset_id)
                     SELECT DISTINCT l.tag::bigint, l.asset_id FROM '
                     || (CASE WHEN to_regclass('asset_tags_legacy2') IS NOT NULL THEN 'asset_tags_legacy2' ELSE 'asset_tags_legacy' END)
                     || ' l JOIN tags t ON t.id = l.tag::bigint JOIN assets a ON a.id = l.asset_id ON CONFLICT DO NOTHING';
        END IF;
    END IF;
END $$;

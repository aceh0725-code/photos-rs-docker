-- 폴더별 "바로 아래" 사진·동영상 수와 용량을 미리 세어 둔다 (asset_vis 의 변경을 트리거가 바로 따라간다).
-- 폴더 보기 집계는 예전에 하위 폴더의 사진 줄을 전부 훑어 세어서 사진이 많은 폴더 하나에 수 초가 걸렸다.
-- 이제 하위 폴더 목록(작은 표)만 따라 내려가며 이 표의 미리 센 값을 더하므로, 사진 수와 상관없이 빠르다.
CREATE TABLE IF NOT EXISTS folder_direct (
    folder_id bigint PRIMARY KEY,
    photos    integer NOT NULL DEFAULT 0,
    videos    integer NOT NULL DEFAULT 0,
    bytes     bigint  NOT NULL DEFAULT 0
);

CREATE OR REPLACE FUNCTION folder_direct_add(fid bigint, mt text, sz bigint, sign integer) RETURNS void LANGUAGE plpgsql AS $$
BEGIN
    INSERT INTO folder_direct (folder_id, photos, videos, bytes)
    VALUES (fid, CASE WHEN mt = 'image' THEN sign ELSE 0 END, CASE WHEN mt = 'video' THEN sign ELSE 0 END, sign * COALESCE(sz, 0))
    ON CONFLICT (folder_id) DO UPDATE SET
        photos = folder_direct.photos + EXCLUDED.photos,
        videos = folder_direct.videos + EXCLUDED.videos,
        bytes  = folder_direct.bytes  + EXCLUDED.bytes;
END $$;

CREATE OR REPLACE FUNCTION folder_direct_ins() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN PERFORM folder_direct_add(NEW.folder_id, NEW.media_type, NEW.file_size, 1); RETURN NULL; END $$;
CREATE OR REPLACE FUNCTION folder_direct_del() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN PERFORM folder_direct_add(OLD.folder_id, OLD.media_type, OLD.file_size, -1); RETURN NULL; END $$;
CREATE OR REPLACE FUNCTION folder_direct_upd() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    PERFORM folder_direct_add(OLD.folder_id, OLD.media_type, OLD.file_size, -1);
    PERFORM folder_direct_add(NEW.folder_id, NEW.media_type, NEW.file_size, 1);
    RETURN NULL;
END $$;

DROP TRIGGER IF EXISTS folder_direct_ins_t ON asset_vis;
CREATE TRIGGER folder_direct_ins_t AFTER INSERT ON asset_vis FOR EACH ROW EXECUTE FUNCTION folder_direct_ins();
DROP TRIGGER IF EXISTS folder_direct_del_t ON asset_vis;
CREATE TRIGGER folder_direct_del_t AFTER DELETE ON asset_vis FOR EACH ROW EXECUTE FUNCTION folder_direct_del();
DROP TRIGGER IF EXISTS folder_direct_upd_t ON asset_vis;
CREATE TRIGGER folder_direct_upd_t AFTER UPDATE ON asset_vis FOR EACH ROW
    WHEN (OLD.folder_id IS DISTINCT FROM NEW.folder_id OR OLD.media_type IS DISTINCT FROM NEW.media_type OR OLD.file_size IS DISTINCT FROM NEW.file_size)
    EXECUTE FUNCTION folder_direct_upd();

-- 기존 사진 채우기 (한 번)
TRUNCATE folder_direct;
INSERT INTO folder_direct (folder_id, photos, videos, bytes)
SELECT folder_id, count(*) FILTER (WHERE media_type = 'image'), count(*) FILTER (WHERE media_type = 'video'), COALESCE(sum(file_size), 0)
FROM asset_vis GROUP BY folder_id;

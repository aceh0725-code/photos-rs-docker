-- 지도·폴더·월별 집계용 좁은 표 (map_points: 위치가 있는 보이는 사진 / asset_vis: 보이는 사진 전체).
-- 예전에는 assets(+ asset_metadata)를 매번 훑어, 사진이 많고 디스크가 느린 NAS 에서 지도·폴더 쿼리가 4~12초씩 걸려 제한 시간에 걸렸다.
-- 이 표들은 한 줄이 수십 바이트라 메모리에 올라가 있고, 아래 트리거가 assets / asset_metadata 의 변경을 바로 따라간다.
CREATE TABLE IF NOT EXISTS map_points (
    asset_id  uuid PRIMARY KEY REFERENCES assets(id) ON DELETE CASCADE,
    folder_id bigint NOT NULL,
    source_key text NOT NULL,
    lat double precision NOT NULL,
    lon double precision NOT NULL,
    t timestamptz NOT NULL
);

CREATE OR REPLACE FUNCTION map_points_sync(aid uuid) RETURNS void LANGUAGE plpgsql AS $$
BEGIN
    INSERT INTO map_points (asset_id, folder_id, source_key, lat, lon, t)
    SELECT a.id, a.folder_id, a.source_key, m.gps_latitude, m.gps_longitude, COALESCE(a.effective_time, a.capture_time, a.created_at)
    FROM assets a JOIN asset_metadata m ON m.asset_id = a.id
    WHERE a.id = aid AND a.status IN ('active', 'processing') AND NOT a.motion_hidden
      AND m.gps_latitude IS NOT NULL AND m.gps_longitude IS NOT NULL
    ON CONFLICT (asset_id) DO UPDATE SET folder_id = EXCLUDED.folder_id, source_key = EXCLUDED.source_key,
        lat = EXCLUDED.lat, lon = EXCLUDED.lon, t = EXCLUDED.t;
    IF NOT FOUND THEN
        DELETE FROM map_points WHERE asset_id = aid;
    END IF;
END $$;

-- 보이는 사진(위치 유무와 상관없이) 한 줄씩: 폴더 개수·표지, 월별 장수가 사진 표 전체를 훑지 않게 한다.
CREATE TABLE IF NOT EXISTS asset_vis (
    asset_id  uuid PRIMARY KEY REFERENCES assets(id) ON DELETE CASCADE,
    folder_id bigint NOT NULL,
    source_key text NOT NULL,
    t timestamptz NOT NULL,
    media_type text NOT NULL,
    file_size bigint
);

CREATE OR REPLACE FUNCTION asset_vis_sync(aid uuid) RETURNS void LANGUAGE plpgsql AS $$
BEGIN
    INSERT INTO asset_vis (asset_id, folder_id, source_key, t, media_type, file_size)
    SELECT a.id, a.folder_id, a.source_key, COALESCE(a.effective_time, a.capture_time, a.created_at), a.media_type, a.file_size
    FROM assets a WHERE a.id = aid AND a.status IN ('active', 'processing') AND NOT a.motion_hidden
    ON CONFLICT (asset_id) DO UPDATE SET folder_id = EXCLUDED.folder_id, source_key = EXCLUDED.source_key, t = EXCLUDED.t,
        media_type = EXCLUDED.media_type, file_size = EXCLUDED.file_size;
    IF NOT FOUND THEN
        DELETE FROM asset_vis WHERE asset_id = aid;
    END IF;
END $$;

CREATE OR REPLACE FUNCTION map_points_from_asset() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    PERFORM asset_vis_sync(NEW.id);
    PERFORM map_points_sync(NEW.id);
    RETURN NULL;
END $$;

CREATE OR REPLACE FUNCTION map_points_from_meta() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    PERFORM map_points_sync(NEW.asset_id);
    RETURN NULL;
END $$;

DROP TRIGGER IF EXISTS map_points_asset_ins ON assets;
CREATE TRIGGER map_points_asset_ins AFTER INSERT ON assets FOR EACH ROW EXECUTE FUNCTION map_points_from_asset();
DROP TRIGGER IF EXISTS map_points_asset_upd ON assets;
CREATE TRIGGER map_points_asset_upd AFTER UPDATE ON assets FOR EACH ROW
    WHEN (OLD.status IS DISTINCT FROM NEW.status OR OLD.motion_hidden IS DISTINCT FROM NEW.motion_hidden OR OLD.folder_id IS DISTINCT FROM NEW.folder_id
          OR OLD.source_key IS DISTINCT FROM NEW.source_key OR OLD.effective_time IS DISTINCT FROM NEW.effective_time
          OR OLD.capture_time IS DISTINCT FROM NEW.capture_time
          OR OLD.media_type IS DISTINCT FROM NEW.media_type OR OLD.file_size IS DISTINCT FROM NEW.file_size)
    EXECUTE FUNCTION map_points_from_asset();
DROP TRIGGER IF EXISTS map_points_meta_ins ON asset_metadata;
CREATE TRIGGER map_points_meta_ins AFTER INSERT ON asset_metadata FOR EACH ROW EXECUTE FUNCTION map_points_from_meta();
DROP TRIGGER IF EXISTS map_points_meta_upd ON asset_metadata;
CREATE TRIGGER map_points_meta_upd AFTER UPDATE ON asset_metadata FOR EACH ROW
    WHEN (OLD.gps_latitude IS DISTINCT FROM NEW.gps_latitude OR OLD.gps_longitude IS DISTINCT FROM NEW.gps_longitude)
    EXECUTE FUNCTION map_points_from_meta();

-- 기존 사진 채우기 (한 번)
INSERT INTO map_points (asset_id, folder_id, source_key, lat, lon, t)
SELECT a.id, a.folder_id, a.source_key, m.gps_latitude, m.gps_longitude, COALESCE(a.effective_time, a.capture_time, a.created_at)
FROM assets a JOIN asset_metadata m ON m.asset_id = a.id
WHERE a.status IN ('active', 'processing') AND NOT a.motion_hidden AND m.gps_latitude IS NOT NULL AND m.gps_longitude IS NOT NULL
ON CONFLICT (asset_id) DO NOTHING;

INSERT INTO asset_vis (asset_id, folder_id, source_key, t, media_type, file_size)
SELECT a.id, a.folder_id, a.source_key, COALESCE(a.effective_time, a.capture_time, a.created_at), a.media_type, a.file_size
FROM assets a WHERE a.status IN ('active', 'processing') AND NOT a.motion_hidden
ON CONFLICT (asset_id) DO NOTHING;
CREATE INDEX IF NOT EXISTS asset_vis_folder_idx ON asset_vis (folder_id, t DESC, asset_id DESC) INCLUDE (media_type, file_size);
CREATE INDEX IF NOT EXISTS asset_vis_time_idx ON asset_vis (t DESC, asset_id DESC);
ANALYZE asset_vis;

CREATE INDEX IF NOT EXISTS map_points_time_idx ON map_points (t DESC, asset_id DESC);
CREATE INDEX IF NOT EXISTS map_points_geo_idx ON map_points (lat, lon);
CREATE INDEX IF NOT EXISTS map_points_folder_idx ON map_points (folder_id);
ANALYZE map_points;

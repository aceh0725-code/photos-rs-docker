-- 지도: 폴더별로 미리 묶어 둔 위치 셀(여러 확대 단계). 요청마다 사진 전체를 훑어 묶지 않고 이 작은 표만 읽는다.
CREATE TABLE IF NOT EXISTS geo_cells (
    folder_id bigint NOT NULL,
    lvl       smallint NOT NULL,
    gy        integer NOT NULL,
    gx        integer NOT NULL,
    n         integer NOT NULL,
    lat       double precision NOT NULL,
    lon       double precision NOT NULL,
    cover     uuid NOT NULL,
    latest    timestamptz,
    PRIMARY KEY (lvl, gy, gx, folder_id)
);
CREATE INDEX IF NOT EXISTS geo_cells_folder_idx ON geo_cells (folder_id);
CREATE TABLE IF NOT EXISTS geo_meta (k text PRIMARY KEY, v text NOT NULL);

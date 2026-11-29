-- GPX tracks are indexed by the read-only worker. The API reads only authorized folder rows
-- from this table and does not receive a mount of the user's original photo directories.
CREATE TABLE IF NOT EXISTS gpx_tracks (
    id             bigserial PRIMARY KEY,
    folder_id      bigint NOT NULL REFERENCES folders(id) ON DELETE CASCADE,
    source_key     text NOT NULL,
    relative_path  text NOT NULL,
    file_size      bigint NOT NULL,
    mtime_ns       bigint NOT NULL,
    points         jsonb NOT NULL DEFAULT '[]'::jsonb, -- [[UTC epoch, latitude, longitude], ...]
    point_count    integer NOT NULL DEFAULT 0,
    updated_at     timestamptz NOT NULL DEFAULT now(),
    UNIQUE (source_key, relative_path)
);
CREATE INDEX IF NOT EXISTS gpx_tracks_folder_idx ON gpx_tracks(folder_id);
CREATE INDEX IF NOT EXISTS gpx_tracks_updated_idx ON gpx_tracks(updated_at);

-- Round-robin cursor so installations with many folders do not scan the first batch forever.
CREATE TABLE IF NOT EXISTS gpx_scan_state (
    id             boolean PRIMARY KEY DEFAULT true CHECK (id),
    last_folder_id bigint NOT NULL DEFAULT 0,
    updated_at     timestamptz NOT NULL DEFAULT now()
);
INSERT INTO gpx_scan_state (id, last_folder_id) VALUES (true, 0) ON CONFLICT (id) DO NOTHING;

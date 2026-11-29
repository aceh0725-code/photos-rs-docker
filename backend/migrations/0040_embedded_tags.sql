-- 사진 파일에 들어 있는 키워드(XMP dc:subject, IPTC Keywords, Windows XPKeywords). 워커가 읽어 두고, EXIF 카드가 #태그로 보여 준다. 원본은 쓰지 않는다.
CREATE TABLE IF NOT EXISTS asset_embedded_tags (
    asset_id   uuid PRIMARY KEY REFERENCES assets(id) ON DELETE CASCADE,
    tags       text[] NOT NULL DEFAULT '{}',
    file_size  bigint,
    mtime_ns   bigint,
    version    integer NOT NULL DEFAULT 1,
    updated_at timestamptz NOT NULL DEFAULT now()
);

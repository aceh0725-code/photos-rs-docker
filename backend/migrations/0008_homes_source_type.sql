-- /homes 전체를 연결하는 소스(사용자마다 <계정>/Photos 만 읽는다).
ALTER TABLE assets DROP CONSTRAINT assets_source_type_check;
ALTER TABLE assets ADD CONSTRAINT assets_source_type_check CHECK (source_type IN ('home', 'shared', 'homes'));

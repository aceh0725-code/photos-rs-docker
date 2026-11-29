-- 동영상 상세 메타데이터 (ffprobe 결과를 정리한 값 + 원본 태그). 상세 화면은 이 표만 읽고, 영상 파일은 열지 않는다.
-- 행이 없으면 아직 추출하지 않은 것(pending). 파일 크기·수정 시각이 바뀌거나 extractor_version 이 올라가면 워커가 다시 추출하고,
-- 새 결과가 만들어진 뒤에 행을 교체한다 (그동안 옛 값을 계속 보여준다).
CREATE TABLE IF NOT EXISTS video_metadata (
    asset_id          uuid PRIMARY KEY REFERENCES assets(id) ON DELETE CASCADE,
    status            text        NOT NULL,   -- completed | partial | failed | unsupported
    extractor_version smallint    NOT NULL,
    file_size         bigint,                 -- 추출 당시 파일 표식 (변경 감지용)
    mtime_ns          bigint,
    data              jsonb       NOT NULL DEFAULT '{}'::jsonb,   -- 정리한 값
    raw_tags          jsonb       NOT NULL DEFAULT '{}'::jsonb,   -- 원본 태그 그대로 (포맷/스트림별)
    error             text,                   -- 오류 코드만 (경로·개인정보 없음)
    updated_at        timestamptz NOT NULL DEFAULT now()
);

-- 폴더: 신규 사진 보정(mtime 비교)과 권한 판정(user_folder_access)의 단위.
CREATE TABLE folders (
    id            bigserial PRIMARY KEY,
    source_key    text   NOT NULL,
    relative_path text   NOT NULL,            -- '' = 소스 루트
    parent_id     bigint REFERENCES folders (id) ON DELETE CASCADE,
    mtime_ns      bigint,
    dirty         boolean NOT NULL DEFAULT false,
    created_at    timestamptz NOT NULL DEFAULT now(),
    UNIQUE (source_key, relative_path)
);

-- 자산: relative_path는 내부용이며 공개 API에 노출하지 않는다.
CREATE TABLE assets (
    id               uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    source_type      text NOT NULL CHECK (source_type IN ('home', 'shared')),
    source_key       text NOT NULL,
    folder_id        bigint NOT NULL REFERENCES folders (id),
    relative_path    text NOT NULL,
    filename         text NOT NULL,
    media_type       text NOT NULL DEFAULT 'unsupported'
                     CHECK (media_type IN ('image', 'video', 'unsupported')),
    mime_type        text,
    file_size        bigint,
    mtime_ns         bigint,
    capture_time     timestamptz,
    effective_time   timestamptz,             -- 촬영 시각, 없으면 mtime
    width            integer,
    height           integer,
    orientation      smallint,
    file_dev         bigint,                  -- file_identity: 이동 감지 보조용, 유일 키로 쓰지 않는다
    file_ino         bigint,
    status           text NOT NULL DEFAULT 'processing'
                     CHECK (status IN ('active', 'missing', 'inaccessible', 'processing', 'error')),
    created_at       timestamptz NOT NULL DEFAULT now(),
    updated_at       timestamptz NOT NULL DEFAULT now(),
    last_verified_at timestamptz,
    UNIQUE (source_key, relative_path)
);
CREATE INDEX assets_timeline_idx ON assets (effective_time DESC, id DESC) WHERE status = 'active';
CREATE INDEX assets_status_idx   ON assets (status, updated_at);
CREATE INDEX assets_folder_idx   ON assets (folder_id);
CREATE INDEX assets_identity_idx ON assets (file_dev, file_ino);

-- 작업 큐: dedupe_key가 같은 작업은 하나만 존재한다.
-- requeue: 실행 중에 같은 키가 다시 등록되면 true. 완료 시 다시 queued로 돌린다.
CREATE TABLE jobs (
    id              bigserial PRIMARY KEY,
    job_type        text NOT NULL,
    dedupe_key      text NOT NULL UNIQUE,
    payload         jsonb NOT NULL DEFAULT '{}'::jsonb,
    status          text NOT NULL DEFAULT 'queued'
                    CHECK (status IN ('queued', 'running', 'done', 'failed')),
    priority        integer NOT NULL DEFAULT 0,   -- 클수록 먼저
    attempt_count   integer NOT NULL DEFAULT 0,
    max_attempts    integer NOT NULL DEFAULT 5,
    next_attempt_at timestamptz NOT NULL DEFAULT now(),
    lease_until     timestamptz,
    requeue         boolean NOT NULL DEFAULT false,
    started_at      timestamptz,
    finished_at     timestamptz,
    error_code      text,
    error_summary   text,
    created_at      timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX jobs_claim_idx ON jobs (priority DESC, next_attempt_at, id) WHERE status = 'queued';
CREATE INDEX jobs_lease_idx ON jobs (lease_until) WHERE status = 'running';

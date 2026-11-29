-- 앨범: 원본 파일은 복사·이동·삭제하지 않는다. 앨범은 "어떤 자산이 들어 있는가"에 대한 기록일 뿐이다.
-- 같은 자산이 여러 앨범에 들어갈 수 있고, 앨범에서 빼도 파일은 그대로다 (이 테이블들에서 assets 를 지우는 경로가 없다).
CREATE TABLE albums (
    id          bigserial PRIMARY KEY,
    owner_id    bigint NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    name        text   NOT NULL CHECK (length(name) BETWEEN 1 AND 80),
    description text   NOT NULL DEFAULT '' CHECK (length(description) <= 500),
    created_at  timestamptz NOT NULL DEFAULT now(),
    updated_at  timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX albums_owner_idx ON albums (owner_id);

-- 역할: owner(앨범 주인, 앨범당 한 명), editor(항목·조건 편집), viewer(보기만).
CREATE TABLE album_members (
    album_id   bigint NOT NULL REFERENCES albums (id) ON DELETE CASCADE,
    user_id    bigint NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    role       text   NOT NULL CHECK (role IN ('owner', 'editor', 'viewer')),
    added_by   bigint REFERENCES users (id) ON DELETE SET NULL,
    created_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (album_id, user_id)
);
CREATE INDEX album_members_user_idx ON album_members (user_id);
CREATE UNIQUE INDEX album_members_one_owner ON album_members (album_id) WHERE role = 'owner';

-- 직접 고른 항목(manual)과, 조건으로 들어오지만 사용자가 뺀 항목(excluded). 조건으로 들어오는 항목은 저장하지 않고 조회할 때 계산한다.
CREATE TABLE album_assets (
    album_id bigint NOT NULL REFERENCES albums (id) ON DELETE CASCADE,
    asset_id uuid   NOT NULL REFERENCES assets (id) ON DELETE CASCADE,   -- 자산 행이 사라지면 기록만 사라진다 (그 반대는 없다)
    reason   text   NOT NULL CHECK (reason IN ('manual', 'excluded')),
    added_by bigint REFERENCES users (id) ON DELETE SET NULL,
    added_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (album_id, asset_id)
);
CREATE INDEX album_assets_asset_idx ON album_assets (asset_id);

-- 공유 범위(조건): 폴더 + 하위 포함 여부 + 미디어 종류 + 기간 + 모션 재생 허용 + 위치 정보 공유.
-- pending 은 아무에게도 보이지 않는다. 주인이 미리보기를 보고 승인(approved)해야 효력이 생기고, revoked 는 즉시 효력이 없어진다.
CREATE TABLE album_scopes (
    id               bigserial PRIMARY KEY,
    album_id         bigint NOT NULL REFERENCES albums (id) ON DELETE CASCADE,
    folder_id        bigint NOT NULL REFERENCES folders (id) ON DELETE CASCADE,
    include_subfolders boolean NOT NULL DEFAULT false,
    media_types      text[] NOT NULL DEFAULT ARRAY['image', 'video'] CHECK (media_types <@ ARRAY['image', 'video'] AND cardinality(media_types) > 0),
    date_from        timestamptz,
    date_to          timestamptz,
    allow_motion     boolean NOT NULL DEFAULT false,
    share_gps        boolean NOT NULL DEFAULT false,
    status           text NOT NULL DEFAULT 'pending' CHECK (status IN ('pending', 'approved', 'revoked')),
    created_by       bigint REFERENCES users (id) ON DELETE SET NULL,
    approved_by      bigint REFERENCES users (id) ON DELETE SET NULL,
    approved_at      timestamptz,
    approved_count   integer,
    revoked_at       timestamptz,
    created_at       timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX album_scopes_album_idx ON album_scopes (album_id, status);

-- 초대: 계정 이름으로 보내고, 받은 사람이 로그인한 계정이 같을 때만 수락할 수 있다.
CREATE TABLE album_invitations (
    id              bigserial PRIMARY KEY,
    album_id        bigint NOT NULL REFERENCES albums (id) ON DELETE CASCADE,
    invitee_account text   NOT NULL,
    role            text   NOT NULL CHECK (role IN ('editor', 'viewer')),
    invited_by      bigint REFERENCES users (id) ON DELETE SET NULL,
    status          text   NOT NULL DEFAULT 'pending' CHECK (status IN ('pending', 'accepted', 'declined', 'revoked')),
    created_at      timestamptz NOT NULL DEFAULT now(),
    resolved_at     timestamptz
);
CREATE UNIQUE INDEX album_invitations_pending ON album_invitations (album_id, invitee_account) WHERE status = 'pending';
CREATE INDEX album_invitations_account_idx ON album_invitations (invitee_account) WHERE status = 'pending';

-- 감사 기록: 앨범을 지워도 남는다 (album_id 만 비운다). 파일 경로·이름은 넣지 않는다.
CREATE TABLE album_audit_logs (
    id         bigserial PRIMARY KEY,
    album_id   bigint REFERENCES albums (id) ON DELETE SET NULL,
    album_name text,
    actor_id   bigint REFERENCES users (id) ON DELETE SET NULL,
    action     text NOT NULL,
    detail     jsonb NOT NULL DEFAULT '{}',
    created_at timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX album_audit_album_idx ON album_audit_logs (album_id, id DESC);

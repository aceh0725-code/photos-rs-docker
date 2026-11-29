-- 자체 계정 방식(AUTH_MODE=local)의 계정. 시놀로지(DSM) 방식에서는 쓰지 않는다.
-- uid 는 계정을 지웠다가 같은 이름으로 다시 만들었을 때 예전 사람의 앨범·즐겨찾기가 넘어가지 않게 구분하는 번호다.
CREATE TABLE IF NOT EXISTS local_users (
    account    text PRIMARY KEY,
    uid        bigserial NOT NULL UNIQUE,
    pw_hash    text NOT NULL,
    is_admin   boolean NOT NULL DEFAULT false,
    created_at timestamptz NOT NULL DEFAULT now()
);

-- 프로필 사진 (0.59.0): 계정마다 한 장. 앱이 256px 정사각 JPEG 로 줄여서 올린다.
CREATE TABLE IF NOT EXISTS user_avatars (
    user_id    bigint PRIMARY KEY REFERENCES users(id) ON DELETE CASCADE,
    mime       text NOT NULL,
    data       bytea NOT NULL,
    updated_at timestamptz NOT NULL DEFAULT now()
);

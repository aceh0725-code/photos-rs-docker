-- 0.88.0: 계정별 용량 한도 (사용자 결정 2026-12-08: 폴더별이 아니라 계정마다 하나). 없으면 무제한.
-- 계정 이름(소문자)으로 둔다: 앱 계정은 로그인 전에도, 시놀로지 계정은 로그인한 뒤 관리자가 정한다.
-- 사용량은 따로 적지 않고 색인(assets)에서 개인 폴더의 파일 크기를 더해 그때그때 센다.
CREATE TABLE IF NOT EXISTS user_quotas (
    account     text PRIMARY KEY,
    quota_bytes int8 NOT NULL CHECK (quota_bytes > 0),
    updated_at  timestamptz NOT NULL DEFAULT now()
);

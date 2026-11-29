-- 로그인된 기기 목록용: 세션을 만든 기기(브라우저 이름)와 주소
ALTER TABLE sessions ADD COLUMN IF NOT EXISTS client_ip text;
ALTER TABLE sessions ADD COLUMN IF NOT EXISTS user_agent text;

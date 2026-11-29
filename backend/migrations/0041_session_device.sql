-- 로그인된 기기 목록에 보일 기기 이름. device_model: 브라우저가 알려 준 모델 코드(예: SM-S948N, 안드로이드 크롬만). device_name: 사용자가 붙인 이름.
ALTER TABLE sessions ADD COLUMN IF NOT EXISTS device_model text;
ALTER TABLE sessions ADD COLUMN IF NOT EXISTS device_name text;

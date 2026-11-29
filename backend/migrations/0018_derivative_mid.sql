-- 크게보기를 열 때 먼저 보이는 중간 크기(1080) 파생 이미지 종류 추가
ALTER TABLE derivatives DROP CONSTRAINT IF EXISTS derivatives_derivative_type_check;
ALTER TABLE derivatives ADD CONSTRAINT derivatives_derivative_type_check CHECK (derivative_type IN ('thumb', 'mid', 'preview', 'poster'));

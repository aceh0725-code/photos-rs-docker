-- DSM 사용자의 고유 번호(uid). 같은 이름으로 새 계정이 만들어졌을 때(uid 가 다름) 예전 사람의 앨범 멤버십 등이 이어지지 않게 한다.
ALTER TABLE users ADD COLUMN IF NOT EXISTS dsm_uid bigint;

-- 사라진 것으로 확인된 폴더. 주기 보정이 계속 stat 하지 않도록 표시하고, 다시 보이면 해제한다.
ALTER TABLE folders ADD COLUMN missing_at timestamptz;

-- 주기 작업의 마지막 실행 기록 (보정, 전체 보정, 캐시 정리). 여러 프로세스가 같은 작업을 동시에 시작하지 않게 하고
-- 관리 화면에 마지막 실행 시각을 보여주는 데 쓴다.
CREATE TABLE maintenance_runs (
    task             text PRIMARY KEY,
    last_started_at  timestamptz NOT NULL,
    last_finished_at timestamptz,
    last_result      jsonb
);

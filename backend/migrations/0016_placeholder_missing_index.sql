-- 흐린 미리보기가 아직 없는 사진을 최근 순으로 빠르게 찾는다 (worker/warm.py 의 일괄 보충).
CREATE INDEX IF NOT EXISTS assets_no_placeholder_idx ON assets (effective_time DESC)
    WHERE placeholder IS NULL AND status IN ('active', 'processing');

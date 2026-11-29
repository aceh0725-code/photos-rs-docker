-- 기기 썸네일 도우미 제거(0.12.1): 아직 맡겨 둔 임대가 남아 있으면 닫고, 묶여 있던 파생은 서버 워커가 만들도록 되돌린다.
-- 기록 표(client_thumb_leases)는 지우지 않고 남긴다 (더는 쓰지 않는다).
UPDATE derivatives SET status = 'queued', updated_at = now()
 WHERE status = 'processing' AND cache_key IN (SELECT unnest(cache_keys) FROM client_thumb_leases WHERE state = 'leased');
UPDATE client_thumb_leases SET state = 'expired', finished_at = now() WHERE state = 'leased';

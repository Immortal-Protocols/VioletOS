-- One reservation covers 25 dispatches. Both pool sizes are multiples of 25.
INSERT INTO monthly_usage (utc_month, pool, reserved) VALUES (?1, ?2, 25)
ON CONFLICT (utc_month, pool) DO UPDATE SET reserved = reserved + 25
WHERE reserved + 25 <= CASE pool WHEN 'shared' THEN 9500 ELSE 500 END
RETURNING reserved;

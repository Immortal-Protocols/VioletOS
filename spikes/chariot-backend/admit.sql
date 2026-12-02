-- Execute in the workspace transaction that reads the active release.
INSERT INTO monthly_usage (utc_month, admitted_requests) VALUES (?1, 1)
ON CONFLICT (utc_month) DO UPDATE SET admitted_requests = admitted_requests + 1
WHERE admitted_requests < 10000
RETURNING admitted_requests;

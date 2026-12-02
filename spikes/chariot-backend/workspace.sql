-- Apply once inside each workspace's SQLite-backed Durable Object.
-- Authenticated platform code supplies app_id and owner_subject.
CREATE TABLE records (
    app_id TEXT NOT NULL,
    collection TEXT NOT NULL,
    record_id TEXT NOT NULL,
    owner_subject TEXT NOT NULL,
    payload TEXT NOT NULL CHECK (json_valid(payload)),
    PRIMARY KEY (app_id, collection, record_id)
) WITHOUT ROWID;

CREATE INDEX records_by_owner
    ON records (app_id, collection, owner_subject, record_id);

-- Shared by all apps in this workspace. Only the owner may use the owner pool.
CREATE TABLE monthly_usage (
    utc_month TEXT NOT NULL,
    pool TEXT NOT NULL CHECK (pool IN ('shared', 'owner')),
    reserved INTEGER NOT NULL CHECK (reserved BETWEEN 25 AND
        CASE pool WHEN 'shared' THEN 9500 ELSE 500 END),
    PRIMARY KEY (utc_month, pool)
) WITHOUT ROWID;

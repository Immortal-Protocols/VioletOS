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

-- The gateway uses a trusted UTC month. No row returned means quota exhausted.
CREATE TABLE monthly_usage (
    utc_month TEXT PRIMARY KEY,
    admitted_requests INTEGER NOT NULL CHECK (admitted_requests BETWEEN 1 AND 10000)
) WITHOUT ROWID;

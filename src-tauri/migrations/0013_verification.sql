CREATE TABLE verification_reports (
    id INTEGER PRIMARY KEY,
    attempt_id TEXT NOT NULL REFERENCES review_attempts(id),
    phase TEXT NOT NULL,
    checks_json TEXT NOT NULL,
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now'))
);
CREATE INDEX verification_attempt ON verification_reports(attempt_id);
ALTER TABLE agent_runs ADD COLUMN planner_inputs_json TEXT;

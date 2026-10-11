-- Choppa token tracking database schema
-- Table: compression_sessions
-- Records each compression operation (each command + filter + timing)

CREATE TABLE IF NOT EXISTS compression_sessions (
    id SERIAL PRIMARY KEY,
    command TEXT NOT NULL,
    filter TEXT NOT NULL,
    original_size INTEGER NOT NULL,
    compressed_size INTEGER NOT NULL,
    stripped_bytes INTEGER NOT NULL,
    timestamp_utc TIMESTAMPTZ NOT NULL,
    cwd TEXT,
    exit_code INTEGER,
    CONSTRAINT uq_command_filter_timestamp UNIQUE (command, filter, timestamp_utc)
);

-- Table: compression_results
-- Fine-grained metrics per compression operation

CREATE TABLE IF NOT EXISTS compression_results (
    id SERIAL PRIMARY KEY,
    session_id INTEGER NOT NULL,
    original_size INTEGER NOT NULL,
    compressed_size INTEGER NOT NULL,
    compression_ratio REAL NOT NULL,
    filter_used TEXT NOT NULL,
    duration_ms INTEGER NOT NULL,
    redactions INTEGER NOT NULL,
    redaction_success BOOLEAN NOT NULL,
    created_at TIMESTAMPTZ DEFAULT CURRENT_TIMESTAMP
);

-- Indexes for common queries
CREATE INDEX IF NOT EXISTS idx_compression_sessions_timestamp ON compression_sessions(timestamp_utc);
CREATE INDEX IF NOT EXISTS idx_compression_sessions_command ON compression_sessions(command);
CREATE INDEX IF NOT EXISTS idx_compression_results_session ON compression_results(session_id);
CREATE INDEX IF NOT EXISTS idx_compression_results_filter ON compression_results(filter_used);
CREATE INDEX IF NOT EXISTS idx_compression_results_timestamp ON compression_results(created_at);

-- Sample data (for testing)
INSERT INTO compression_sessions (command, filter, original_size, compressed_size, stripped_bytes, timestamp_utc, cwd, exit_code)
VALUES
    ('git status', 'git_status', 1500, 800, 700, '2026-10-06T10:00:00+00:00', '/home/kade/src/r', 0),
    ('shellcheck cleanup.sh', 'shellcheck', 400, 200, 350, '2026-10-06T10:00:01+00:00', '/home/kade/src/r/packages/coding-agent/src/core/tools/bash-compress.ts', 1);

-- Migration: create tables if they don't exist (for older installations)
-- This can be run manually or via a migration script

-- Health check query
SELECT COUNT(*) AS total_sessions FROM compression_sessions;
SELECT COUNT(*) AS total_results FROM compression_results;

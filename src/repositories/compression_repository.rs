use serde::{Deserialize, Serialize};
use sqlx::postgres::PgPool;
use std::sync::Arc;

/// Represents a compression session recorded in the database.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CompressionSession {
    pub id: i64,
    pub command: String,
    pub filter: String,
    pub original_size: i64,
    pub compressed_size: i64,
    pub stripped_bytes: i64,
    pub timestamp_utc: chrono::DateTime<Utc>,
    pub cwd: String,
    pub exit_code: i32,
}

/// Represents a fine-grained compression result stored in the database.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CompressionResult {
    pub id: i64,
    pub session_id: i64,
    pub original_size: i64,
    pub compressed_size: i64,
    pub compression_ratio: f64,
    pub filter_used: String,
    pub duration_ms: i64,
    pub redactions: i64,
    pub redaction_success: bool,
    pub created_at: chrono::DateTime<Utc>,
}

/// Repository for persisting compression data to the database.
/// Uses a PostgreSQL backend (SQLite can be added similarly).
pub mod db;

/// The main repository trait for compression data persistence.
pub trait CompressionRepository: Send + Sync {
    /// Record a compression session (command + filter + timing + metrics)
    fn record_session(
        pool: &PgPool,
        command: &str,
        filter: &str,
        original_size: i64,
        compressed_size: i64,
        stripped_bytes: i64,
        timestamp_utc: chrono::DateTime<Utc>,
        cwd: &str,
        exit_code: i32,
    ) -> Result<CompressionSession, String>;

    /// Get all sessions for a given filter
    fn get_sessions_by_filter(pool: &PgPool, filter: &str) -> Result<PandasDataFrame, String>;

    /// Get all compression results for a session ID
    fn get_result_by_id(pool: &PgPool, id: i64) -> Result<CompressionResult, String>;

    /// Get aggregate statistics (total sessions, total tokens saved, etc.)
    fn get_stats(pool: &PgPool) -> Result<CompressionStats, String>;
}

impl CompressionRepository for CompressionRepository {
    fn record_session(&self, pool: &PgPool, command: &str, filter: &str, original_size: i64, compressed_size: i64, stripped_bytes: i64, timestamp_utc: chrono::DateTime<Utc>, cwd: &str, exit_code: i32> -> Result<CompressionSession, String> {
        let session = CompressionSession {
            id: 0, // Will be assigned by DB
            command: command.to_string(),
            filter: filter.to_string(),
            original_size: original_size,
            compressed_size: compressed_size,
            stripped_bytes: stripped_bytes,
            timestamp_utc: timestamp_utc,
            cwd: cwd.to_string(),
            exit_code: exit_code,
        };

        // Insert into compression_sessions table
        sqlx::query("""
            INSERT INTO compression_sessions (command, filter, original_size, compressed_size, stripped_bytes, timestamp_utc, cwd, exit_code)
            VALUES ($1, $2, $3, $4, $5, $6, $7, $8)
        """, &[&command, &filter, &original_size, &compressed_size, &stripped_bytes, &timestamp_utc, &cwd, &exit_code])
        .execute(pool)
        .map_err(|e| format!("Failed to record session: {}", e))?;

        Ok(session)
    }

    fn get_sessions_by_filter(&self, pool: &PgPool, filter: &str) -> Result<PandasDataFrame, String> {
        sqlx::query("""
            SELECT * FROM compression_sessions WHERE filter = $1 ORDER BY timestamp_utc DESC
        """, filter)
        .fetch_all(pool)
        .map(|rows| rows.into_iter().collect::<Vec<_>>())
        .map_err(|e| format!("Failed to fetch sessions: {}", e))?
    }

    fn get_result_by_id(&self, pool: &PgPool, id: i64) -> Result<CompressionResult, String> {
        sqlx::query("""
            SELECT * FROM compression_results WHERE id = $1
        """, id)
        .fetch_one(pool)
        .map_err(|e| format!("Failed to get result: {}", e))?
    }

    fn get_stats(&self, pool: &PgPool) -> Result<CompressionStats, String> {
        // Aggregate totals: total sessions, total tokens saved, avg compression ratio, etc.
        let total_sessions = sqlx::query("""
            SELECT COUNT(*) FROM compression_sessions
        """, pool)
            .fetch_one(pool)
            .get_or_else(|| return CompressionStats {})
            .ok_or("Failed to compute stats")
        .join(
            sqlx::query("""
                SELECT AVG(compression_ratio) FROM compression_results
            """, pool)
            .fetch_one(pool)
            .map_err(|e| format!("Failed to get compression ratio: {}", e))
        )?
    }
}

// Statistics struct for aggregation
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CompressionStats {
    pub total_sessions: i64,
    pub total_original_tokens: i64,
    pub total_compressed_tokens: i64,
    pub total_tokens_saved: i64,
    pub avg_compression_ratio: f64,
    pub total_duration_ms: i64,
}

use crate::config::Config;
use crate::filters::{self, redact};
use std::time::Instant;

#[derive(Debug, Clone)]
pub struct CompressionResult {
    pub compressed: String,
    pub original_size: usize,
    pub compressed_size: usize,
    pub compression_ratio: f64,
    pub duration_ms: u64,
    pub filter_used: String,
    pub redactions: usize,
}

#[derive(Debug, Clone)]
pub struct Compressor {
    config: Config,
}

impl Compressor {
    #[must_use]
    pub const fn new(config: Config) -> Self {
        Self { config }
    }

    /// Sanitize output without attempting command-specific compression.
    ///
    /// This is useful for streaming and for callers that need a safe result
    /// even when compression is disabled for a command.
    #[must_use]
    pub fn sanitize(&self, output: &str) -> redact::SanitizeResult {
        redact::sanitize_text(output)
    }

    fn result(
        &self,
        command: &str,
        output: &str,
        sanitized: &redact::SanitizeResult,
        filter_result: Option<(String, String)>,
        duration_ms: u64,
    ) -> Option<CompressionResult> {
        let (compressed, filter_used) = match filter_result {
            Some(result) => result,
            None if sanitized.report.count > 0 => (sanitized.text.clone(), "redact".to_string()),
            None => return None,
        };

        let original_size = output.len();
        let compressed_size = compressed.len();
        let compression_ratio = if original_size > 0 {
            compressed_size as f64 / original_size as f64
        } else {
            1.0
        };

        let _ = command;
        Some(CompressionResult {
            compressed,
            original_size,
            compressed_size,
            compression_ratio,
            duration_ms,
            filter_used,
            redactions: sanitized.report.count,
        })
    }

    #[must_use]
    pub fn compress(
        &self,
        command: &str,
        output: &str,
        is_stderr: bool,
    ) -> Option<CompressionResult> {
        let start = Instant::now();
        let sanitized = self.sanitize(output);
        let command_config = self.config.get_command_config(command);
        let filter_result = if self.config.is_command_enabled(command) && command_config.enabled {
            filters::compress(command, &sanitized.text, is_stderr, &command_config)
        } else {
            None
        };
        let duration = start.elapsed();
        let duration_ms = u64::try_from(duration.as_millis()).unwrap_or(u64::MAX);
        self.result(command, output, &sanitized, filter_result, duration_ms)
    }
}

impl Default for Compressor {
    fn default() -> Self {
        Self::new(Config::default())
    }
}

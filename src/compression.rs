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
    /// even when compression is disabled for a command. The safe-waste strip is
    /// applied here too, so a `raw: true` caller gets the same guarantees as a
    /// compressed one: no credentials, no escapes, no trailing space.
    #[must_use]
    pub fn sanitize(&self, output: &str) -> redact::SanitizeResult {
        let result = redact::sanitize_text(output);
        redact::SanitizeResult {
            text: crate::waste::strip_safe(&result.text),
            report: result.report,
        }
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
            // A filter may decline because the output is too small to be worth
            // compressing — and the decline used to discard the sanitized text
            // along with it, handing the caller the original payload with its
            // escape sequences still attached. Measured on the audit corpus,
            // `ls --color=always` returned all 33 of its ANSI bytes intact
            // because it was nine lines long.
            //
            // Returning the stripped text under a named filter is the same move
            // the `redact` branch already makes: no compression badge is owed
            // for a payload that was not compressed, but the bytes that *are*
            // redundant still should not reach the model.
            None if sanitized.text != output => (sanitized.text.clone(), "sanitize".to_string()),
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
        // Sanitize first: a filter must never see a credential, and a filter
        // that has already re-emitted the text cannot un-leak it.
        //
        // `sanitize` also applies the safe-waste strip, so the filter sees text
        // with no trailing whitespace, no CR, no ANSI escapes and no stray
        // control bytes. It is format-blind — those carry no information in a
        // non-TTY capture, and every filter that then does `line.trim()` was
        // paying to skip over them anyway. Running it once here rather than in
        // each filter is what keeps the guarantee total: a filter added
        // tomorrow inherits it.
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

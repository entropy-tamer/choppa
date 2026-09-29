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
    /// even when compression is disabled for a command. The safe-waste strip and
    /// the glyph normalisation are applied here too, so a `raw: true` caller
    /// gets the same guarantees as a compressed one: no credentials, no
    /// escapes, no trailing space, no marker glyphs.
    #[must_use]
    pub fn sanitize(&self, output: &str) -> redact::SanitizeResult {
        let result = redact::sanitize_text(output);
        // Glyph normalisation is here, not in a filter, so that it cannot be
        // skipped by a command that no filter claims or a payload below the
        // size floor. The agent's homoglyph detector scans tool output; a
        // three-line summary from an unknown tool used to arrive with its
        // check marks and information bullets intact and trip it.
        let text = crate::waste::strip_status_glyphs(&crate::waste::strip_safe(&result.text));
        redact::SanitizeResult {
            text,
            report: result.report,
        }
    }

    /// The text filters are allowed to see.
    ///
    /// Deliberately *not* glyph-normalised. Several filters identify their
    /// format by the characters it is drawn with -- npm_list matches the tree
    /// prefixes, flux looks for pass and fail markers, yarn and poetry key off
    /// their own symbols. Normalising before dispatch silently broke npm_list:
    /// the dep list collapsed to nothing and the filter fell back to errors
    /// only, which is exactly the class of loss the auditor exists to catch.
    ///
    /// Filters that need clean input to match on still get it, because a
    /// filter that wants to see through colour or glyphs calls the stripper
    /// itself; vitest and node_test both do.
    fn filter_input(&self, output: &str) -> String {
        crate::waste::strip_safe(&redact::sanitize_text(output).text)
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
            Some(result) => {
                // A filter that produced text still owes the model clean
                // glyphs: it may have copied a marker out of the input, or
                // synthesised one from a pattern.
                (crate::waste::strip_status_glyphs(&result.0), result.1)
            }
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
        // `filter_input` is the safe-waste strip without the glyph
        // normalisation, for the reason documented there. `sanitize` is the
        // fully normalised form and is what reaches the model on any path a
        // filter does not claim.
        let sanitized = self.sanitize(output);
        let command_config = self.config.get_command_config(command);
        let filter_input = self.filter_input(output);
        let mut filter_result = if self.config.is_command_enabled(command) && command_config.enabled
        {
            filters::compress(command, &filter_input, is_stderr, &command_config)
        } else {
            None
        };

        // Per-filter kill switch, applied where the filter's name is finally
        // known -- inside `filters::compress` the name is only a return value,
        // and the global `Config` does not reach that layer.
        //
        // Disabling a filter falls the payload through to `auto_detect` rather
        // than to raw output. "Turn the ansible filter off" should mean "give
        // me generic compaction of my ansible output", not "stop compressing
        // this command entirely" -- the latter is what `disabled_commands`
        // already does, and having one control silently mean the other is the
        // kind of surprise a toggle exists to avoid.
        if let Some((_, name)) = &filter_result {
            if !self.config.is_filter_enabled(name) {
                filter_result = crate::filters::auto_detect::compress(&filter_input, is_stderr)
                    .filter(|c| !c.is_empty())
                    .map(|c| (c, "auto_detect".to_string()));
            }
        }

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

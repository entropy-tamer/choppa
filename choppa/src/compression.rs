use crate::config::Config;
use crate::filters;
use std::time::Instant;

#[derive(Debug, Clone)]
pub struct CompressionResult {
    pub compressed: String,
    pub original_size: usize,
    pub compressed_size: usize,
    pub compression_ratio: f32,
    pub duration_ms: u64,
    pub filter_used: String,
}

#[derive(Debug, Clone)]
pub struct Compressor {
    config: Config,
}

impl Compressor {
    pub fn new(config: Config) -> Self {
        Self { config }
    }

    pub fn compress(&self, command: &str, output: &str, is_stderr: bool) -> Option<CompressionResult> {
        if !self.config.is_command_enabled(command) {
            return None;
        }

        let command_config = self.config.get_command_config(command);
        if !command_config.enabled {
            return None;
        }

        let start = Instant::now();
        
        let filter_result = filters::compress(command, output, is_stderr, &command_config);
        
        let duration = start.elapsed();
        let duration_ms = duration.as_millis() as u64;

        match filter_result {
            Some((compressed, filter_name)) => {
                let original_size = output.len();
                let compressed_size = compressed.len();
                let compression_ratio = if original_size > 0 {
                    compressed_size as f32 / original_size as f32
                } else {
                    1.0
                };

                Some(CompressionResult {
                    compressed,
                    original_size,
                    compressed_size,
                    compression_ratio,
                    duration_ms,
                    filter_used: filter_name,
                })
            }
            None => None,
        }
    }
}

impl Default for Compressor {
    fn default() -> Self {
        Self::new(Config::default())
    }
}
